//! What the page shows, already filtered, sorted and worded.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use super::filter::{self, Prefilter};
use super::labels;
use super::process::{ProcessId, ProcessInfo};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub pid: u32,
    pub started: u64,
    pub name: String,
    pub cmd: String,
    pub watched: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Section {
    pub heading: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyState {
    pub title: &'static str,
    pub hint: String,
    /// There is a filter to clear.
    pub filtered: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    /// Watched processes first: they are the reason the panel is open, and
    /// must not scroll out of reach in a list of hundreds.
    pub watched: Section,
    pub others: Section,
    pub empty: Option<EmptyState>,
    pub status: String,
    pub notice: Option<&'static str>,
}

#[derive(Default)]
pub struct Request<'a> {
    pub query: &'a str,
    pub watched: &'a [ProcessId],
    pub notice: Option<&'static str>,
}

/// The processes the expression lets through. `None` when `cancelled` was
/// raised on the way.
pub fn prefilter(
    processes: &[ProcessInfo],
    expression: &Prefilter,
    cancelled: &AtomicBool,
) -> Option<HashSet<u32>> {
    let mut kept = HashSet::new();
    for process in processes {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        if expression.matches(process) {
            kept.insert(process.id.pid);
        }
    }
    Some(kept)
}

/// `allowed` holds the PIDs the expression in Preferences lets through, or
/// `None` when no valid expression is set.
pub fn build(
    mut processes: Vec<ProcessInfo>,
    allowed: Option<&HashSet<u32>>,
    request: &Request,
) -> View {
    let total = processes.len();
    let needle = filter::needle(request.query);

    processes.retain(|process| {
        allowed.is_none_or(|pids| pids.contains(&process.id.pid))
            && filter::matches_needle(&needle, process)
    });
    processes.sort_by(filter::compare);

    let shown = processes.len();
    let mut watched = Vec::new();
    let mut others = Vec::new();
    for process in processes {
        let is_watched = request
            .watched
            .iter()
            .any(|watched| watched.is_same(process.id));
        let section = if is_watched {
            &mut watched
        } else {
            &mut others
        };
        section.push(Row {
            pid: process.id.pid,
            started: process.id.started,
            name: process.name,
            cmd: process.cmd,
            watched: is_watched,
        });
    }

    let watching = request.watched.len();
    View {
        empty: (shown == 0).then(|| {
            let (title, hint) = labels::empty_state(&needle, allowed.is_some(), total);
            EmptyState {
                title,
                hint,
                filtered: !needle.is_empty(),
            }
        }),
        status: labels::status(shown, total, watching),
        watched: Section {
            heading: labels::watched_heading(watched.len(), watching),
            rows: watched,
        },
        others: Section {
            heading: labels::others_heading(shown < total).to_string(),
            rows: others,
        },
        notice: request.notice,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, name: &str) -> ProcessInfo {
        ProcessInfo {
            id: ProcessId { pid, started: 1 },
            name: name.to_string(),
            cmd: format!("/bin/{name}"),
        }
    }

    fn list() -> Vec<ProcessInfo> {
        vec![
            process(3, "node"),
            process(9, "zsh"),
            process(2, "node"),
            process(1, "Finder"),
        ]
    }

    fn view(query: &str, watched: &[u32], allowed: Option<&HashSet<u32>>) -> View {
        let watched: Vec<_> = watched
            .iter()
            .map(|pid| ProcessId {
                pid: *pid,
                started: 1,
            })
            .collect();
        build(
            list(),
            allowed,
            &Request {
                query,
                watched: &watched,
                notice: None,
            },
        )
    }

    fn pids(section: &Section) -> Vec<u32> {
        section.rows.iter().map(|row| row.pid).collect()
    }

    #[test]
    fn watched_rows_come_first_then_name_then_pid() {
        let view = view("", &[9], None);
        assert_eq!(pids(&view.watched), [9]);
        assert_eq!(pids(&view.others), [1, 2, 3]);
        assert!(view.watched.rows[0].watched);
        assert_eq!(view.watched.heading, "1 watched");
        assert_eq!(view.others.heading, "All processes");
        assert_eq!(view.status, "4 processes  ·  1 watched");
        assert_eq!(view.empty, None);
    }

    #[test]
    fn a_filter_hides_a_watched_row_without_forgetting_it() {
        let view = view(" NODE ", &[9], None);
        assert_eq!(pids(&view.watched), [] as [u32; 0]);
        assert_eq!(pids(&view.others), [2, 3]);
        assert_eq!(view.others.heading, "Matches");
        assert_eq!(view.status, "2 of 4 processes  ·  1 watched");
    }

    #[test]
    fn the_filter_and_the_expression_both_apply() {
        let allowed = HashSet::from([1, 2]);
        assert_eq!(pids(&view("node", &[], Some(&allowed)).others), [2]);
        assert_eq!(pids(&view("", &[], Some(&allowed)).others), [1, 2]);
    }

    #[test]
    fn empty_states_say_why() {
        let nothing = HashSet::new();
        let filtered = view("ZZZ", &[], Some(&nothing)).empty.unwrap();
        assert_eq!(
            filtered.hint,
            "Nothing in 4 running processes matches “zzz”."
        );
        assert!(filtered.filtered);

        let excluded = view("", &[], Some(&nothing)).empty.unwrap();
        assert_eq!(excluded.title, "Everything is filtered out");
        assert!(!excluded.filtered);
    }

    #[test]
    fn a_recycled_pid_is_not_shown_as_watched() {
        let watched = [ProcessId { pid: 9, started: 7 }];
        let view = build(
            list(),
            None,
            &Request {
                query: "",
                watched: &watched,
                notice: None,
            },
        );
        assert!(view.watched.rows.is_empty());
    }
}
