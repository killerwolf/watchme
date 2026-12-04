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

    /// Whether a process missing from the list has really ended. The list also
    /// leaves out a process macOS could not describe at that instant, and an
    /// end announced by mistake cannot be taken back: in doubt, `false`.
    fn is_gone(&self, id: ProcessId) -> bool;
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

    fn is_gone(&self, id: ProcessId) -> bool {
        is_gone(id, probe(id.pid))
    }
}

/// What the system says of one PID.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Probe {
    Running { started: u64 },
    Absent,
    Unreadable,
}

fn is_gone(id: ProcessId, probe: Probe) -> bool {
    match probe {
        // Someone else owns the PID now.
        Probe::Running { started } => !id.is_same(ProcessId {
            pid: id.pid,
            started,
        }),
        Probe::Absent => true,
        Probe::Unreadable => false,
    }
}

/// What `ps` asks, which needs no right over the process. A zombie has ended,
/// whether its parent collects it or not.
#[cfg(target_os = "macos")]
fn probe(pid: u32) -> Probe {
    // struct kinfo_proc of <sys/sysctl.h>, which libc does not declare: the
    // start time comes first, then the status.
    const SIZE: usize = 648;
    const STATUS: usize = 36;

    let Ok(pid) = libc::c_int::try_from(pid) else {
        return Probe::Absent;
    };
    let mut query = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
    let mut info = [0u8; SIZE];
    let mut size = SIZE;
    // SAFETY: both buffers are as long as they are said to be.
    let result = unsafe {
        libc::sysctl(
            query.as_mut_ptr(),
            query.len() as libc::c_uint,
            info.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    let started = i64::from_ne_bytes(*info.first_chunk().expect("a longer buffer"));
    match (result, size) {
        (0, 0) => Probe::Absent,
        (0, SIZE) if u32::from(info[STATUS]) == libc::SZOMB => Probe::Absent,
        (0, SIZE) => Probe::Running {
            started: u64::try_from(started).unwrap_or(0),
        },
        _ => Probe::Unreadable,
    }
}

#[cfg(not(target_os = "macos"))]
fn probe(_: u32) -> Probe {
    Probe::Absent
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

    #[test]
    fn only_a_process_known_to_be_over_is_gone() {
        let watched = id(7, 100);
        assert!(is_gone(watched, Probe::Absent));
        assert!(!is_gone(watched, Probe::Unreadable));
        assert!(!is_gone(watched, Probe::Running { started: 100 }));
        assert!(is_gone(watched, Probe::Running { started: 200 }), "reused");
        assert!(!is_gone(id(7, 0), Probe::Running { started: 200 }));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_system_tells_running_zombie_and_absent_apart() {
        let mut child = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let pid = child.id();
        let Probe::Running { started } = probe(pid) else {
            panic!("a running child is found: {:?}", probe(pid));
        };
        let listed = SystemProcesses.read().unwrap();
        let listed = listed.iter().find(|p| p.id.pid == pid).unwrap();
        assert_eq!(listed.id.started, started, "the same clock as the list");
        assert!(!SystemProcesses.is_gone(listed.id));
        assert!(SystemProcesses.is_gone(id(pid, started + 1)), "PID reuse");

        // Ended, not collected yet.
        child.kill().unwrap();
        let patience = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while probe(pid) != Probe::Absent && std::time::Instant::now() < patience {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(probe(pid), Probe::Absent, "a zombie has ended");
        child.wait().unwrap();
        assert_eq!(probe(pid), Probe::Absent);
        assert_eq!(probe(u32::MAX), Probe::Absent);
        // launchd belongs to another user.
        assert!(matches!(probe(1), Probe::Running { .. }));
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
