//! The set of watched processes, and what a fresh process list says about it.

use std::time::{Duration, Instant};

use super::process::{ProcessId, ProcessInfo};

pub const POLL_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
pub struct Watched {
    pub id: ProcessId,
    pub name: String,
}

/// Holds no clock of its own: every method that cares is told the time.
#[derive(Default)]
pub struct Watcher {
    watched: Vec<Watched>,
    next_poll: Option<Instant>,
}

impl Watcher {
    /// Whether the set changed. Watching the same process twice changes
    /// nothing.
    pub fn add(&mut self, id: ProcessId, name: &str, now: Instant) -> bool {
        if self.contains(id) {
            return false;
        }
        self.watched.push(Watched {
            id,
            name: name.to_string(),
        });
        self.next_poll.get_or_insert(now + POLL_INTERVAL);
        true
    }

    pub fn remove(&mut self, id: ProcessId) -> bool {
        let before = self.watched.len();
        self.watched.retain(|watched| !watched.id.is_same(id));
        self.stop_when_empty();
        self.watched.len() != before
    }

    pub fn contains(&self, id: ProcessId) -> bool {
        self.watched.iter().any(|watched| watched.id.is_same(id))
    }

    pub fn len(&self) -> usize {
        self.watched.len()
    }

    pub fn is_empty(&self) -> bool {
        self.watched.is_empty()
    }

    /// When the next poll is due; `None` while there is nothing to watch.
    pub fn next_poll(&self) -> Option<Instant> {
        self.next_poll
    }

    /// Taken before reading the process list: a process watched while the list
    /// was being read may well be missing from it.
    pub fn ids(&self) -> Vec<ProcessId> {
        self.watched.iter().map(|watched| watched.id).collect()
    }

    /// The candidates `poll` may conclude about: the listed ones, and the
    /// missing ones that are really gone. The others wait for the next poll.
    pub fn settled(
        mut candidates: Vec<ProcessId>,
        processes: &[ProcessInfo],
        is_gone: impl Fn(ProcessId) -> bool,
    ) -> Vec<ProcessId> {
        candidates.retain(|id| processes.iter().any(|p| p.id.pid == id.pid) || is_gone(*id));
        candidates
    }

    /// Applies one read of the process list, and returns what ended. A failed
    /// read (`None`) only schedules the next one.
    pub fn poll(
        &mut self,
        candidates: &[ProcessId],
        processes: Option<&[ProcessInfo]>,
        now: Instant,
    ) -> Vec<Watched> {
        if self.next_poll.is_some() {
            self.next_poll = Some(now + POLL_INTERVAL);
        }
        let Some(processes) = processes else {
            return Vec::new();
        };

        let mut ended = Vec::new();
        self.watched.retain_mut(|watched| {
            if let Some(process) = processes.iter().find(|p| p.id.is_same(watched.id)) {
                // The name announced at the end is the last one seen: a
                // process that called exec() changed it.
                if watched.name != process.name {
                    watched.name.clone_from(&process.name);
                }
                return true;
            }
            if !candidates.contains(&watched.id) {
                return true;
            }
            ended.push(watched.clone());
            false
        });
        self.stop_when_empty();
        ended
    }

    fn stop_when_empty(&mut self) {
        if self.watched.is_empty() {
            self.next_poll = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(pid: u32, started: u64) -> ProcessId {
        ProcessId { pid, started }
    }

    fn process(pid: u32, started: u64, name: &str) -> ProcessInfo {
        ProcessInfo {
            id: id(pid, started),
            name: name.to_string(),
            cmd: String::new(),
        }
    }

    fn watching(ids: &[(u32, u64)], now: Instant) -> Watcher {
        let mut watcher = Watcher::default();
        for (pid, started) in ids {
            watcher.add(id(*pid, *started), "node", now);
        }
        watcher
    }

    #[test]
    fn adding_twice_or_removing_a_stranger_changes_nothing() {
        let now = Instant::now();
        let mut watcher = watching(&[(1, 10)], now);
        assert!(!watcher.add(id(1, 10), "node", now));
        assert!(!watcher.remove(id(2, 10)));
        assert_eq!(watcher.len(), 1);
        assert!(watcher.remove(id(1, 10)));
        assert!(watcher.is_empty());
    }

    #[test]
    fn polls_are_scheduled_only_while_something_is_watched() {
        let now = Instant::now();
        let mut watcher = Watcher::default();
        assert_eq!(watcher.next_poll(), None);

        watcher.add(id(1, 10), "node", now);
        assert_eq!(watcher.next_poll(), Some(now + POLL_INTERVAL));

        let later = now + Duration::from_secs(1);
        watcher.add(id(2, 10), "python", later);
        assert_eq!(
            watcher.next_poll(),
            Some(now + POLL_INTERVAL),
            "a second process must not postpone the poll"
        );

        watcher.remove(id(1, 10));
        assert!(watcher.next_poll().is_some());
        watcher.remove(id(2, 10));
        assert_eq!(watcher.next_poll(), None);
    }

    #[test]
    fn a_missing_process_ended() {
        let now = Instant::now();
        let mut watcher = watching(&[(1, 10), (2, 10)], now);
        let ids = watcher.ids();
        let ended = watcher.poll(&ids, Some(&[process(2, 10, "python")]), now);
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].id.pid, 1);
        assert!(!watcher.contains(id(1, 10)));
        assert!(watcher.contains(id(2, 10)));
    }

    #[test]
    fn a_missing_process_that_is_not_gone_is_kept_until_it_is() {
        let now = Instant::now();
        let mut watcher = watching(&[(1, 10), (2, 10)], now);
        let list = [process(9, 1, "x")];

        let settled = Watcher::settled(watcher.ids(), &list, |id| id.pid == 2);
        assert_eq!(settled, [id(2, 10)]);
        let ended = watcher.poll(&settled, Some(&list), now);
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].id.pid, 2);
        assert!(watcher.contains(id(1, 10)));
        assert!(watcher.next_poll().is_some());

        let settled = Watcher::settled(watcher.ids(), &list, |_| true);
        assert_eq!(watcher.poll(&settled, Some(&list), now).len(), 1);
    }

    #[test]
    fn a_pid_listed_for_another_process_needs_no_second_opinion() {
        let list = [process(1, 99, "other")];
        let settled = Watcher::settled(vec![id(1, 10)], &list, |_| panic!("asked"));
        assert_eq!(settled, [id(1, 10)]);
    }

    #[test]
    fn a_recycled_pid_ended() {
        let now = Instant::now();
        let mut watcher = watching(&[(1, 10)], now);
        let ids = watcher.ids();
        let ended = watcher.poll(&ids, Some(&[process(1, 99, "other")]), now);
        assert_eq!(ended[0].name, "node", "named after what was watched");
        assert_eq!(watcher.next_poll(), None);
    }

    #[test]
    fn a_failed_read_ends_nothing_and_keeps_polling() {
        let now = Instant::now();
        let mut watcher = watching(&[(1, 10)], now);
        let ids = watcher.ids();
        let later = now + POLL_INTERVAL;
        assert!(watcher.poll(&ids, None, later).is_empty());
        assert_eq!(watcher.len(), 1);
        assert_eq!(watcher.next_poll(), Some(later + POLL_INTERVAL));
    }

    #[test]
    fn a_process_watched_during_the_read_did_not_end() {
        let now = Instant::now();
        let mut watcher = watching(&[(1, 10)], now);
        let ids = watcher.ids();
        watcher.add(id(2, 10), "late", now);
        let ended = watcher.poll(&ids, Some(&[process(1, 10, "node")]), now);
        assert!(ended.is_empty());
        assert!(watcher.contains(id(2, 10)));
    }

    #[test]
    fn the_announced_name_is_the_last_one_seen() {
        let now = Instant::now();
        let mut watcher = watching(&[(1, 10)], now);
        let ids = watcher.ids();
        watcher.poll(&ids, Some(&[process(1, 10, "after exec")]), now);
        let ended = watcher.poll(&ids, Some(&[process(9, 1, "x")]), now);
        assert_eq!(ended[0].name, "after exec");
    }
}
