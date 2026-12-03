//! One WatchMe at a time: a second one would show a second icon with a watch
//! list of its own, and race the first for the preferences.
//!
//! A locked file rather than a socket, because WatchMe opens none.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// Kept for as long as the app runs; the system releases it with the process,
/// however that ends.
pub struct Lock(#[allow(dead_code)] Option<File>);

/// `None` when another instance holds the lock. Being unable to tell, on a
/// read-only home for instance, is no reason not to start.
pub fn lock(directory: &Path) -> Option<Lock> {
    let open = || -> io::Result<File> {
        fs::create_dir_all(directory)?;
        File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(directory.join("instance.lock"))
    };
    let file = match open() {
        Ok(file) => file,
        Err(error) => {
            eprintln!("WatchMe: the instance lock could not be opened: {error}");
            return Some(Lock(None));
        }
    };
    // Quitting and reopening at once: the first one may still be on its way out.
    let patience = Instant::now() + Duration::from_millis(500);
    while matches!(file.try_lock(), Err(TryLockError::WouldBlock)) && Instant::now() < patience {
        std::thread::sleep(Duration::from_millis(50));
    }
    match file.try_lock() {
        Ok(()) => Some(Lock(Some(file))),
        Err(TryLockError::WouldBlock) => None,
        Err(TryLockError::Error(error)) => {
            eprintln!("WatchMe: the instance could not be locked: {error}");
            Some(Lock(None))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_instance_is_refused_until_the_first_ends() {
        let directory =
            std::env::temp_dir().join(format!("watchme-instance-{}", std::process::id()));
        let first = lock(&directory).expect("the first instance starts");
        assert!(lock(&directory).is_none());
        drop(first);
        assert!(lock(&directory).is_some());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_directory_that_cannot_be_made_does_not_prevent_starting() {
        assert!(lock(Path::new("/dev/null/watchme")).is_some());
    }
}
