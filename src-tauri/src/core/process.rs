//! What a process is, and where the list of them comes from.

use serde::{Deserialize, Serialize};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// A PID is recycled, so it does not identify a process on its own. The start
/// time, in seconds, tells two owners of the same PID apart; it is 0 when the
/// system does not give it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProcessId {
    pub pid: u32,
    pub started: u64,
}

impl ProcessId {
    /// An unknown start time matches any other, which is the PID-only
    /// comparison WatchMe used to make everywhere.
    pub fn is_same(self, other: Self) -> bool {
        self.pid == other.pid
            && (self.started == other.started || self.started == 0 || other.started == 0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProcessInfo {
    pub id: ProcessId,
    pub name: String,
    pub cmd: String,
}

pub trait ProcessSource: Send + Sync {
    /// Every process visible now. No answer is an error, never an empty list:
    /// a failed read must not look like every process ending at once.
    fn read(&self) -> Result<Vec<ProcessInfo>, String>;
}

pub struct SystemProcesses;

impl ProcessSource for SystemProcesses {
    fn read(&self) -> Result<Vec<ProcessInfo>, String> {
        // A fresh System each time: a kept one would go on reporting the name
        // a process had before it called exec().
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::Always)
                .without_tasks(),
        );
        let processes: Vec<_> = system
            .processes()
            .iter()
            .map(|(pid, process)| ProcessInfo {
                id: ProcessId {
                    pid: pid.as_u32(),
                    started: process.start_time(),
                },
                name: process.name().to_string_lossy().into_owned(),
                cmd: process
                    .cmd()
                    .iter()
                    .map(|part| part.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" "),
            })
            .collect();
        if processes.is_empty() {
            return Err("the system returned no process".to_string());
        }
        Ok(processes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn id(pid: u32, started: u64) -> ProcessId {
        ProcessId { pid, started }
    }

    #[test]
    fn a_recycled_pid_is_another_process() {
        assert!(id(7, 100).is_same(id(7, 100)));
        assert!(!id(7, 100).is_same(id(7, 200)));
        assert!(!id(7, 100).is_same(id(8, 100)));
        assert!(id(7, 0).is_same(id(7, 200)));
    }

    #[test]
    fn a_child_is_listed_then_gone() {
        let mut child = Command::new("/bin/sleep")
            .arg("60")
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let find = |pid| {
            SystemProcesses
                .read()
                .unwrap()
                .into_iter()
                .find(|process| process.id.pid == pid)
        };

        let seen = find(child.id()).expect("a running child is listed");
        assert_eq!(seen.name, "sleep");
        assert_eq!(seen.cmd, "/bin/sleep 60");
        assert!(seen.id.started > 0);
        assert_eq!(find(child.id()).unwrap().id, seen.id, "stable identity");

        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(find(child.id()), None);
    }

    /// The targeted read has to return what the full one returned. Run by
    /// hand: processes starting in between make it flaky by nature.
    #[test]
    #[ignore = "compares two reads of a live system"]
    fn the_targeted_read_matches_the_full_one() {
        let mut full = System::new_all();
        full.refresh_all();
        let ours = SystemProcesses.read().unwrap();
        let mut differences = Vec::new();
        for (pid, process) in full.processes() {
            let name = process.name().to_string_lossy().into_owned();
            match ours.iter().find(|p| p.id.pid == pid.as_u32()) {
                None => differences.push(format!("{pid} {name} missing")),
                Some(p) if p.name != name => differences.push(format!("{pid} {name} renamed")),
                Some(p) if p.cmd.is_empty() != process.cmd().is_empty() => {
                    differences.push(format!("{pid} {name} command"))
                }
                _ => {}
            }
        }
        println!(
            "full {} targeted {} differences {differences:?}",
            full.processes().len(),
            ours.len()
        );
        assert!(differences.len() < 5, "{differences:?}");
    }
}
