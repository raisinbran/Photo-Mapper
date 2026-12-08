//! One running copy of the app per library folder. The lock is held for as long as the app runs
//! (the operating system drops it if the process dies), and is taken before anything restores,
//! moves or opens the library, so a second copy can never write to files being replaced.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

pub const LOCK_FILE: &str = "library.lock";

/// Holds the library folder's exclusive lock until dropped.
#[derive(Debug)]
pub struct LibraryLock {
    _file: File,
}

pub fn acquire(dir: &Path) -> Result<LibraryLock, String> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))
        .map_err(|e| format!("Could not open the library lock: {e}"))?;
    match file.try_lock() {
        Ok(()) => Ok(LibraryLock { _file: file }),
        Err(TryLockError::WouldBlock) => Err(
            "Another Photo Mapper window is already using this library. Close it and try again."
                .into(),
        ),
        Err(TryLockError::Error(e)) => Err(format!("Could not lock the library: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    /// Takes the lock again after a release. A lock belongs to the open file, not to this handle,
    /// so a child process another test forks at that instant briefly holds a copy of the handle
    /// until it execs; the lock is free once that copy closes, so wait for it briefly.
    fn reacquire(dir: &Path) -> Result<LibraryLock, String> {
        let mut last = acquire(dir);
        for _ in 0..200 {
            if last.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            last = acquire(dir);
        }
        last
    }

    /// Runs in a child copy of this test binary: takes the lock, says so, and holds it until its
    /// input closes. Does nothing in the normal test run.
    #[test]
    fn child_that_holds_the_lock() {
        let Some(dir) = std::env::var_os("PM_LOCK_CHILD_DIR") else {
            return;
        };
        let _lock = acquire(Path::new(&dir)).expect("child takes the lock");
        println!("LOCKED");
        std::io::stdout().flush().unwrap();
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
    }

    #[test]
    fn a_second_process_cannot_take_the_lock_until_the_first_ends() {
        let dir = Scratch::new("lock");
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "lock::tests::child_that_holds_the_lock",
                "--nocapture",
            ])
            .env("PM_LOCK_CHILD_DIR", dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        loop {
            line.clear();
            assert!(out.read_line(&mut line).unwrap() > 0, "child ended early");
            if line.trim() == "LOCKED" {
                break;
            }
        }
        // Another process owns the library: this one is refused.
        let refused = acquire(dir.path()).unwrap_err();
        assert!(refused.contains("Another Photo Mapper window"));
        // The child ends (closing its input); the lock goes with the process.
        drop(child.stdin.take());
        child.wait().unwrap();
        assert!(reacquire(dir.path()).is_ok());
    }

    #[test]
    fn the_same_process_cannot_hold_it_twice() {
        let dir = Scratch::new("lock");
        let first = acquire(dir.path()).unwrap();
        assert!(acquire(dir.path()).is_err());
        drop(first);
        assert!(reacquire(dir.path()).is_ok());
    }
}
