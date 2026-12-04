//! The two loops of WatchMe: one waits for watched processes to end, the other
//! keeps the visible list fresh. Each has a thread of its own, so nothing the
//! list does can delay a notification.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::filter::Prefilter;
use super::labels;
use super::prefs::Preferences;
use super::process::{ProcessId, ProcessInfo, ProcessSource};
use super::view::{self, Request, View};
use super::watcher::{Watched, Watcher};

const LIST_INTERVAL: Duration = Duration::from_secs(2);
/// An expression that backtracks this long is set aside.
const EXPRESSION_LIMIT: Duration = Duration::from_secs(1);
const MAX_ABANDONED: usize = 2;

/// What the engine needs from the application around it. Called from the
/// engine's threads, never with its lock held.
pub trait Host: Send + Sync + 'static {
    fn publish(&self, view: &View);
    /// The count is shared rather than passed: read late, it is never stale.
    fn watching_changed(&self, count: Arc<AtomicUsize>);
    fn ended(&self, watched: &Watched, preferences: &Preferences);
}

#[derive(Clone)]
pub struct Engine(Arc<Shared>);

struct Shared {
    matching: Arc<AtomicUsize>,
    state: Mutex<State>,
    wake: Condvar,
    count: Arc<AtomicUsize>,
    source: Box<dyn ProcessSource>,
    host: Box<dyn Host>,
}

#[derive(Default)]
struct State {
    watcher: Watcher,
    preferences: Preferences,
    query: String,
    list_open: bool,
    panel_visible: bool,
    refresh: bool,
    republish: bool,
    next_list: Option<Instant>,
    slow_expressions: HashSet<String>,
    startup_notice: Option<&'static str>,
    notification_failed: bool,
    stopped: bool,
}

impl Engine {
    pub fn start(source: Box<dyn ProcessSource>, host: Box<dyn Host>) -> std::io::Result<Self> {
        let engine = Self(Arc::new(Shared {
            state: Mutex::new(State {
                list_open: true,
                ..State::default()
            }),
            wake: Condvar::new(),
            count: Arc::new(AtomicUsize::new(0)),
            source,
            host,
            matching: Arc::new(AtomicUsize::new(0)),
        }));
        for (name, run) in [
            ("watch", Shared::watch as fn(&Arc<Shared>)),
            ("list", Shared::list),
        ] {
            let shared = engine.0.clone();
            thread::Builder::new()
                .name(name.to_string())
                .spawn(move || run(&shared))?;
        }
        Ok(engine)
    }

    /// The page says what it is looking at, and gets a view back whatever
    /// happens: it may just have been loaded.
    pub fn set_view(&self, query: String, list_open: bool) {
        self.change(|state| {
            state.query = query;
            state.list_open = list_open;
            state.refresh |= list_open;
            state.republish = true;
        });
    }

    pub fn set_panel_visible(&self, visible: bool) {
        self.change(|state| {
            state.panel_visible = visible;
            state.refresh |= visible && state.list_open;
        });
    }

    pub fn set_watched(&self, id: ProcessId, name: &str, watched: bool) {
        let changed = self.change(|state| {
            state.refresh = true;
            let changed = if watched {
                state.watcher.add(id, name, Instant::now())
            } else {
                state.watcher.remove(id)
            };
            self.0.count.store(state.watcher.len(), Ordering::Relaxed);
            changed
        });
        if changed {
            self.0.host.watching_changed(self.0.count.clone());
        }
    }

    pub fn preferences(&self) -> Preferences {
        self.0.lock().preferences.clone()
    }

    pub fn set_preferences(&self, preferences: Preferences) {
        self.change(|state| {
            state.preferences = preferences;
            // Saving again is asking to try again.
            state.slow_expressions.clear();
            state.refresh = true;
        });
    }

    pub fn set_startup_notice(&self, notice: Option<&'static str>) {
        self.change(|state| {
            state.startup_notice = notice;
            state.refresh = true;
        });
    }

    pub fn set_notification_failed(&self, failed: bool) {
        self.change(|state| {
            state.refresh |= state.notification_failed != failed;
            state.notification_failed = failed;
        });
    }

    pub fn stop(&self) {
        self.change(|state| state.stopped = true);
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let result = change(&mut self.0.lock());
        self.0.wake.notify_all();
        result
    }
}

/// Counts a matching thread for as long as it lives, a panic included.
struct Running(Arc<AtomicUsize>);

impl Running {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::Relaxed);
        Self(count.clone())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A panic would end the thread, and with it every notification to come.
fn surviving<T>(what: &str, run: impl FnOnce() -> T) -> Option<T> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    if result.is_err() {
        eprintln!("WatchMe: {what} panicked");
    }
    result.ok()
}

impl Shared {
    /// A panic elsewhere must not silence the notifications.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(
        &self,
        state: MutexGuard<'a, State>,
        until: Option<Instant>,
    ) -> MutexGuard<'a, State> {
        match until {
            None => self
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner),
            Some(until) => {
                let timeout = until.saturating_duration_since(Instant::now());
                self.wake
                    .wait_timeout(state, timeout)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
        }
    }

    fn watch(self: &Arc<Self>) {
        loop {
            let mut state = self.lock();
            loop {
                if state.stopped {
                    return;
                }
                match state.watcher.next_poll() {
                    Some(due) if due <= Instant::now() => break,
                    due => state = self.wait(state, due),
                }
            }
            let candidates = state.watcher.ids();
            drop(state);

            // Both outside the lock, and together: without a second opinion on
            // what is missing, the list is no use.
            let read = surviving("reading the processes", || {
                let processes = self.source.read().ok()?;
                let is_gone = |id| self.source.is_gone(id);
                let settled = Watcher::settled(candidates, &processes, is_gone);
                Some((settled, processes))
            });
            let (candidates, processes) = match read.flatten() {
                Some((settled, processes)) => (settled, Some(processes)),
                None => (Vec::new(), None),
            };

            let mut state = self.lock();
            let ended = state
                .watcher
                .poll(&candidates, processes.as_deref(), Instant::now());
            if ended.is_empty() {
                continue;
            }
            self.count.store(state.watcher.len(), Ordering::Relaxed);
            state.refresh |= state.panel_visible && state.list_open;
            let preferences = state.preferences.clone();
            drop(state);

            self.wake.notify_all();
            for watched in &ended {
                surviving("announcing an end", || {
                    self.host.ended(watched, &preferences)
                });
            }
            self.host.watching_changed(self.count.clone());
        }
    }

    fn list(self: &Arc<Self>) {
        let mut last: Option<View> = None;
        loop {
            let mut state = self.lock();
            loop {
                if state.stopped {
                    return;
                }
                // Nobody is looking while the panel is hidden, so only an
                // explicit request reads the list then.
                let due = (state.panel_visible && state.list_open)
                    .then(|| state.next_list.unwrap_or_else(Instant::now));
                if state.refresh || due.is_some_and(|due| due <= Instant::now()) {
                    break;
                }
                state = self.wait(state, due);
            }
            state.refresh = false;
            drop(state);

            let view = self.next_view(last.as_ref());

            let mut state = self.lock();
            state.next_list = Some(Instant::now() + LIST_INTERVAL);
            let republish = std::mem::take(&mut state.republish);
            drop(state);
            if republish || last.as_ref() != Some(&view) {
                self.host.publish(&view);
                last = Some(view);
            }
        }
    }

    fn next_view(&self, last: Option<&View>) -> View {
        let read = surviving("reading the processes", || self.source.read());
        let Some(Ok(processes)) = read else {
            // The last rows stay on screen, and the status bar says why they
            // are no longer moving.
            let mut view = last.cloned().unwrap_or_else(|| {
                let mut view = view::build(Vec::new(), None, &Request::default());
                view.empty = None;
                view.status = String::new();
                view
            });
            view.notice = Some(labels::LIST_FAILED);
            return view;
        };

        let processes = Arc::new(processes);
        let source = self.lock().preferences.prefilter_regex.clone();
        let allowed = self.allowed(&processes, &source);

        // Read again, after the slow part: what the page just asked for wins.
        let state = self.lock();
        let (query, watched) = (state.query.clone(), state.watcher.ids());
        let request = Request {
            query: &query,
            watched: &watched,
            notice: if state.startup_notice.is_some() {
                state.startup_notice
            } else if state.notification_failed {
                Some(labels::NOTIFICATION_FAILED)
            } else if state.slow_expressions.contains(&source) {
                Some(labels::EXPRESSION_TOO_SLOW)
            } else {
                None
            },
        };
        drop(state);
        let processes = Arc::try_unwrap(processes).unwrap_or_else(|shared| (*shared).clone());
        view::build(processes, allowed.as_ref(), &request)
    }

    /// The engine behind expressions has no time limit, so the matching runs
    /// aside and is abandoned when it exceeds ours. An abandoned thread ends
    /// with the match it is stuck in, which may be never: few are allowed, and
    /// the expression is not tried again until the preferences are saved.
    fn allowed(&self, processes: &Arc<Vec<ProcessInfo>>, source: &str) -> Option<HashSet<u32>> {
        if self.lock().slow_expressions.contains(source) {
            return None;
        }
        let expression = Prefilter::compile(source).ok()??;
        if self.matching.load(Ordering::Relaxed) >= MAX_ABANDONED {
            self.lock().slow_expressions.insert(source.to_string());
            return None;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let (send, receive) = mpsc::channel();
        let worker = {
            let (processes, cancelled) = (processes.clone(), cancelled.clone());
            let running = Running::new(&self.matching);
            move || {
                let allowed = view::prefilter(&processes, &expression, &cancelled);
                // Before the answer, so that the next list does not see it.
                drop(running);
                let _ = send.send(allowed);
            }
        };
        thread::Builder::new()
            .name("expression".to_string())
            .spawn(worker)
            .ok()?;
        match receive.recv_timeout(EXPRESSION_LIMIT) {
            Ok(allowed) => allowed,
            Err(_) => {
                cancelled.store(true, Ordering::Relaxed);
                self.lock().slow_expressions.insert(source.to_string());
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::watcher::POLL_INTERVAL;
    use std::process::{Child, Command};

    use crate::core::process::SystemProcesses;

    /// Records what the engine tells the application.
    #[derive(Clone, Default)]
    struct Recorder(Arc<Mutex<Vec<String>>>, Arc<Mutex<Option<View>>>);

    impl Host for Recorder {
        fn publish(&self, view: &View) {
            *self.1.lock().unwrap() = Some(view.clone());
            self.0.lock().unwrap().push("publish".into());
        }

        fn watching_changed(&self, count: Arc<AtomicUsize>) {
            let count = count.load(Ordering::Relaxed);
            self.0.lock().unwrap().push(format!("watching {count}"));
        }

        fn ended(&self, watched: &Watched, _: &Preferences) {
            self.0
                .lock()
                .unwrap()
                .push(format!("ended {} {}", watched.name, watched.id.pid));
        }
    }

    impl Recorder {
        fn wait_for(&self, limit: Duration, done: impl Fn(&Self) -> bool) -> bool {
            let deadline = Instant::now() + limit;
            while Instant::now() < deadline {
                if done(self) {
                    return true;
                }
                thread::sleep(Duration::from_millis(20));
            }
            false
        }

        fn has(&self, event: &str) -> bool {
            self.0.lock().unwrap().iter().any(|e| e == event)
        }

        fn published(&self) -> usize {
            let events = self.0.lock().unwrap();
            events.iter().filter(|event| *event == "publish").count()
        }

        fn view(&self) -> Option<View> {
            self.1.lock().unwrap().clone()
        }
    }

    /// A list the test rewrites; `None` fails the read.
    #[derive(Clone, Default)]
    struct FakeSource(
        Arc<Mutex<Option<Vec<ProcessInfo>>>>,
        Arc<AtomicUsize>,
        Arc<AtomicBool>,
    );

    impl ProcessSource for FakeSource {
        fn read(&self) -> Result<Vec<ProcessInfo>, String> {
            self.1.fetch_add(1, Ordering::Relaxed);
            self.0.lock().unwrap().clone().ok_or("no list".to_string())
        }

        fn is_gone(&self, _: ProcessId) -> bool {
            !self.2.load(Ordering::Relaxed)
        }
    }

    fn fake(names: &[&str]) -> FakeSource {
        let source = FakeSource::default();
        source.set(names);
        source
    }

    impl FakeSource {
        fn set(&self, names: &[&str]) {
            let list = names.iter().enumerate().map(|(index, name)| ProcessInfo {
                id: ProcessId {
                    pid: index as u32 + 1,
                    started: 1,
                },
                name: name.to_string(),
                cmd: String::new(),
            });
            *self.0.lock().unwrap() = Some(list.collect());
        }
    }

    const SOON: Duration = Duration::from_secs(5);

    fn start(source: &FakeSource) -> (Engine, Recorder) {
        let recorder = Recorder::default();
        let engine = Engine::start(Box::new(source.clone()), Box::new(recorder.clone())).unwrap();
        (engine, recorder)
    }

    fn sleeper(seconds: &str) -> Child {
        Command::new("/bin/sleep").arg(seconds).spawn().unwrap()
    }

    #[test]
    fn a_real_process_is_announced_with_the_panel_hidden() {
        let recorder = Recorder::default();
        let engine = Engine::start(Box::new(SystemProcesses), Box::new(recorder.clone())).unwrap();
        let mut child = sleeper("1");
        let id = SystemProcesses
            .read()
            .unwrap()
            .into_iter()
            .find(|process| process.id.pid == child.id())
            .unwrap()
            .id;
        engine.set_watched(id, "sleep", true);
        engine.set_watched(id, "sleep", true);
        child.wait().unwrap();

        let announced = format!("ended sleep {}", id.pid);
        assert!(recorder.wait_for(Duration::from_secs(15), |r| r.has("watching 0")));
        let events = recorder.0.lock().unwrap().clone();
        let events: Vec<_> = events.iter().filter(|event| *event != "publish").collect();
        assert_eq!(events, ["watching 1", &announced, "watching 0"]);
        engine.stop();
    }

    #[test]
    fn unwatching_before_the_end_says_nothing() {
        let source = fake(&["node", "cargo"]);
        let (engine, recorder) = start(&source);
        let id = ProcessId { pid: 2, started: 1 };
        engine.set_watched(id, "cargo", true);
        engine.set_watched(id, "cargo", false);
        engine.set_watched(id, "cargo", false);
        source.set(&["node"]);
        assert!(!recorder.wait_for(Duration::from_secs(6), |r| r.has("ended cargo 2")));
        assert!(recorder.has("watching 0"));
        engine.stop();
    }

    #[test]
    fn nothing_is_read_while_hidden_and_idle() {
        let source = fake(&["node"]);
        let (engine, recorder) = start(&source);
        engine.set_view(String::new(), true);
        assert!(recorder.wait_for(SOON, |r| r.published() == 1));
        thread::sleep(LIST_INTERVAL + Duration::from_millis(500));
        assert_eq!(source.1.load(Ordering::Relaxed), 1);

        engine.set_panel_visible(true);
        assert!(recorder.wait_for(SOON, |_| source.1.load(Ordering::Relaxed) >= 3));
        assert_eq!(recorder.published(), 1, "an unchanged view is not resent");

        engine.set_view(String::new(), false);
        thread::sleep(Duration::from_millis(200));
        let reads = source.1.load(Ordering::Relaxed);
        thread::sleep(LIST_INTERVAL + Duration::from_millis(500));
        assert_eq!(source.1.load(Ordering::Relaxed), reads, "Preferences tab");
        engine.stop();
    }

    #[test]
    fn a_failed_read_keeps_the_rows_and_says_so() {
        let source = fake(&["node"]);
        let (engine, recorder) = start(&source);
        engine.set_view(String::new(), true);
        assert!(recorder.wait_for(SOON, |r| r.view().is_some()));
        *source.0.lock().unwrap() = None;
        engine.set_view(String::new(), true);
        assert!(recorder.wait_for(SOON, |r| {
            r.view()
                .is_some_and(|view| view.notice == Some(labels::LIST_FAILED))
        }));
        assert_eq!(recorder.view().unwrap().others.rows.len(), 1);

        source.set(&["node"]);
        engine.set_view(String::new(), true);
        assert!(recorder.wait_for(SOON, |r| r.view().unwrap().notice.is_none()));
        engine.stop();
    }

    #[test]
    fn a_failed_first_read_does_not_load_forever() {
        let source = FakeSource::default();
        let (engine, recorder) = start(&source);
        engine.set_view(String::new(), true);
        assert!(recorder.wait_for(SOON, |r| r.view().is_some()));
        let view = recorder.view().unwrap();
        assert_eq!(view.notice, Some(labels::LIST_FAILED));
        assert_eq!(view.empty, None);
        engine.stop();
    }

    #[test]
    fn a_runaway_expression_is_set_aside() {
        let source = fake(&["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaab", "node"]);
        let (engine, recorder) = start(&source);
        engine.set_preferences(Preferences {
            prefilter_regex: "^(a+)+$".into(),
            ..Preferences::default()
        });
        assert!(recorder.wait_for(SOON, |r| {
            r.view()
                .is_some_and(|view| view.notice == Some(labels::EXPRESSION_TOO_SLOW))
        }));
        assert_eq!(recorder.view().unwrap().others.rows.len(), 2);

        engine.set_preferences(Preferences {
            prefilter_regex: "^node$".into(),
            ..Preferences::default()
        });
        assert!(recorder.wait_for(SOON, |r| {
            let view = r.view().unwrap();
            view.notice.is_none() && view.others.rows.len() == 1
        }));
        engine.stop();
    }

    #[test]
    fn an_unreadable_process_is_announced_only_once_it_is_gone() {
        let source = fake(&["node", "other"]);
        let (engine, recorder) = start(&source);
        let id = ProcessId { pid: 2, started: 1 };
        engine.set_watched(id, "other", true);

        source.2.store(true, Ordering::Relaxed);
        source.set(&["node"]);
        let limit = POLL_INTERVAL + Duration::from_secs(1);
        assert!(!recorder.wait_for(limit, |r| r.has("ended other 2")));
        assert_eq!(engine.0.lock().watcher.len(), 1);

        source.2.store(false, Ordering::Relaxed);
        assert!(recorder.wait_for(limit * 2, |r| r.has("ended other 2")));
        engine.stop();
    }

    #[test]
    fn few_runaway_threads_at_once() {
        let name = "a".repeat(60) + "b";
        let source = fake(&[&name]);
        let (engine, recorder) = start(&source);
        for expression in ["^(a+)+$", "^(a+)+c$", "^(a*)*$"] {
            engine.set_preferences(Preferences {
                prefilter_regex: expression.into(),
                ..Preferences::default()
            });
            assert!(recorder.wait_for(SOON, |_| {
                engine.0.lock().slow_expressions.contains(expression)
            }));
            assert!(engine.0.matching.load(Ordering::Relaxed) <= MAX_ABANDONED);
        }
        engine.stop();
    }

    #[test]
    fn a_panic_is_survived() {
        assert_eq!(surviving("the test", || panic!("on purpose")), None::<()>);
        assert_eq!(surviving("the test", || 1), Some(1));
    }

    #[test]
    fn an_invalid_expression_is_ignored() {
        let source = fake(&["node"]);
        let (engine, recorder) = start(&source);
        engine.set_preferences(Preferences {
            prefilter_regex: "node|(cargo".into(),
            ..Preferences::default()
        });
        assert!(recorder.wait_for(SOON, |r| r.view().is_some()));
        assert_eq!(recorder.view().unwrap().others.rows.len(), 1);
        engine.stop();
    }
}
