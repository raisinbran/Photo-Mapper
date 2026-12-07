//! Restoring a library from a backup, without ever discarding the current one.
//!
//! Restoring happens in two steps because the library is open while the app runs. Choosing a
//! backup only *stages* it: the backup is opened read-only, checked, and rewritten by SQLite into
//! `restore-pending.sqlite3` next to the library. The next time the app starts, before the library
//! is opened, `apply_pending` moves the current database and its WAL and shared-memory files into
//! a new `previous-<time>` folder and puts the staged copy in place. Nothing is deleted: the
//! previous library stays in that folder until the person removes it.

use crate::export::{hard_link, place_with, Temp};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::io::ErrorKind;
use std::path::Path;

pub const PENDING: &str = "restore-pending.sqlite3";
const LIBRARY: &str = "library.sqlite3";
/// The database and the side files SQLite keeps for it while it is open.
const FILES: [&str; 3] = [
    "library.sqlite3",
    "library.sqlite3-wal",
    "library.sqlite3-shm",
];

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    pub photos: i64,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub photos: i64,
    /// Name of the folder (inside the library folder) that now holds the previous library.
    pub previous: Option<String>,
}

/// The current UTC time as `YYYYMMDDTHHMMSSZ`, from SQLite so no date library is needed.
pub fn now_stamp() -> String {
    Connection::open_in_memory()
        .and_then(|c| c.query_row("SELECT strftime('%Y%m%dT%H%M%SZ', 'now')", [], |r| r.get(0)))
        .unwrap_or_else(|_| "unknown-time".to_string())
}

/// What the Settings screen shows about restoring.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreState {
    /// A backup waiting to replace the library at the next start.
    pub staged: Option<Staged>,
    /// A restore that was applied at this start.
    pub applied: Option<Applied>,
}

/// Checks that `path` is a sound library this app can open and returns its photo count.
pub fn inspect(path: &Path) -> Result<i64, String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| "That file is not a Photo Mapper library backup.".to_string())?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|_| "That file is not a Photo Mapper library backup.".to_string())?;
    if check != "ok" {
        return Err("That backup failed its integrity check and was not used.".into());
    }
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if version > crate::db::SCHEMA_VERSION {
        return Err("That backup was made by a newer version of the app.".into());
    }
    if version < 2 {
        return Err("That file is not a Photo Mapper library backup with photos.".into());
    }
    conn.query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
        .map_err(|_| "That file is not a Photo Mapper library backup.".to_string())
}

/// The backup staged in `dir`, if any, with its photo count.
pub fn staged(dir: &Path) -> Option<Staged> {
    let path = dir.join(PENDING);
    path.is_file()
        .then(|| inspect(&path).ok().map(|photos| Staged { photos }))?
}

/// Verifies `backup` and stages it for the next start. Refuses if a restore is already staged.
pub fn stage(dir: &Path, backup: &Path) -> Result<Staged, String> {
    if dir.join(PENDING).symlink_metadata().is_ok() {
        return Err("A restore is already waiting for the next start. Discard it first.".into());
    }
    let photos = inspect(backup)?;
    let mut temp =
        Temp::create(dir).map_err(|e| format!("Could not write to the library folder: {e}"))?;
    temp.release();
    {
        // SQLite writes a clean single-file copy; the backup file itself is never modified.
        let source = Connection::open_with_flags(backup, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        let target = temp
            .path
            .to_str()
            .ok_or("The library folder name cannot be used.")?;
        source
            .execute("VACUUM INTO ?1", [target])
            .map_err(|e| format!("The backup could not be copied: {e}"))?;
    }
    if inspect(&temp.path)? != photos {
        return Err("The copy of the backup does not match the backup.".into());
    }
    match place_with(&temp.path, &dir.join(PENDING), hard_link, |p| {
        std::fs::remove_file(p)
    }) {
        Ok(_) => {
            temp.armed = false;
            // A leftover temporary name only holds a copy of the backup the person chose.
            let _ = std::fs::remove_file(&temp.path);
            Ok(Staged { photos })
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            Err("A restore is already waiting for the next start. Discard it first.".into())
        }
        Err(_) => Err("The library folder's file system cannot hold the restore safely.".into()),
    }
}

/// Removes a staged restore. The current library is not touched.
pub fn discard(dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(dir.join(PENDING)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("The staged restore could not be removed: {e}")),
    }
}

/// Run at start, before the library is opened. With a staged restore, moves the current library
/// aside and puts the staged one in its place; with none, does nothing. On any error the library
/// is put back as it was where possible, and the error stops the start rather than letting the
/// app create an empty library over the person's data.
pub fn apply_pending(dir: &Path, stamp: &str) -> Result<Option<Applied>, String> {
    let pending = dir.join(PENDING);
    if !pending.is_file() {
        return Ok(None);
    }
    let photos = inspect(&pending)?;
    // A numbered folder name that does not exist yet; create_dir fails rather than reuse one.
    let mut previous = None;
    for n in 1..1000 {
        let name = if n == 1 {
            format!("previous-{stamp}")
        } else {
            format!("previous-{stamp}-{n}")
        };
        match std::fs::create_dir(dir.join(&name)) {
            Ok(()) => {
                previous = Some(name);
                break;
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not prepare the restore: {e}")),
        }
    }
    let previous = previous.ok_or("Could not prepare the restore: too many previous libraries.")?;
    let holder = dir.join(&previous);
    let mut moved: Vec<&str> = Vec::new();
    for name in FILES {
        let from = dir.join(name);
        if from.symlink_metadata().is_err() {
            continue;
        }
        if let Err(e) = std::fs::rename(&from, holder.join(name)) {
            undo(dir, &holder, &moved);
            return Err(format!("Could not move the current library aside: {e}"));
        }
        moved.push(name);
    }
    if let Err(e) = std::fs::rename(&pending, dir.join(LIBRARY)) {
        undo(dir, &holder, &moved);
        return Err(format!("Could not put the restored library in place: {e}"));
    }
    let kept = if moved.is_empty() {
        let _ = std::fs::remove_dir(&holder);
        None
    } else {
        Some(previous)
    };
    Ok(Some(Applied {
        photos,
        previous: kept,
    }))
}

/// Puts back the files already moved aside, and removes the holder folder if it is then empty.
fn undo(dir: &Path, holder: &Path, moved: &[&str]) {
    for name in moved.iter().rev() {
        let _ = std::fs::rename(holder.join(name), dir.join(name));
    }
    let _ = std::fs::remove_dir(holder);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup;
    use crate::catalog::{Gps, NewPhoto};
    use crate::db::Store;
    use crate::test_support::Scratch;
    use std::path::PathBuf;
    use std::sync::Mutex;

    fn photo(i: usize) -> NewPhoto {
        NewPhoto {
            rel_path: format!("p{i}.jpg"),
            size_bytes: 10,
            content_hash: format!("{i:064x}"),
            gps: Gps::Located {
                lat: 10.0 + i as f64,
                lon: 20.0,
            },
            captured: None,
            make: None,
            model: None,
            orientation: None,
            width: Some(1),
            height: Some(1),
            stamp: None,
        }
    }

    /// A library folder holding `n` photos, still open (so its WAL files exist).
    fn library(dir: &Path, n: usize) -> Store {
        let mut store = Store::open(&dir.join(LIBRARY)).unwrap();
        let root = store.add_root("src", "/tmp/pm-restore-test").unwrap();
        let photos: Vec<NewPhoto> = (0..n).map(photo).collect();
        store.import_batch(root, &photos).unwrap();
        store
    }

    fn backup_of(n: usize, into: &Path) -> PathBuf {
        let lib = Scratch::new("rs-bk-src");
        let store = Mutex::new(library(lib.path(), n));
        let info = backup::create(&store, into).unwrap();
        into.join(info.file_name)
    }

    fn count(path: &Path) -> i64 {
        Store::open(path).unwrap().catalog_counts().unwrap().total
    }

    #[test]
    fn staging_verifies_copies_and_leaves_the_backup_and_library_untouched() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        let before = std::fs::read(&file).unwrap();
        let live = library(lib.path(), 1);
        let s = stage(lib.path(), &file).unwrap();
        assert_eq!(s, Staged { photos: 3 });
        assert_eq!(staged(lib.path()), Some(Staged { photos: 3 }));
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(live.catalog_counts().unwrap().total, 1);
        // A second stage is refused and does not disturb the first.
        assert!(stage(lib.path(), &file)
            .unwrap_err()
            .contains("already waiting"));
        assert_eq!(staged(lib.path()), Some(Staged { photos: 3 }));
        discard(lib.path()).unwrap();
        assert_eq!(staged(lib.path()), None);
        discard(lib.path()).unwrap();
    }

    #[test]
    fn bad_files_are_rejected_and_nothing_is_staged() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let junk = bk.path().join("junk.sqlite3");
        std::fs::write(&junk, b"definitely not sqlite").unwrap();
        assert!(stage(lib.path(), &junk).is_err());
        assert!(stage(lib.path(), &bk.path().join("missing.sqlite3")).is_err());
        // A SQLite file that is not a library.
        let other = bk.path().join("other.sqlite3");
        Connection::open(&other)
            .unwrap()
            .execute_batch("CREATE TABLE t (x INTEGER);")
            .unwrap();
        assert!(stage(lib.path(), &other).is_err());
        // A library from a newer app.
        let newer = bk.path().join("newer.sqlite3");
        let c = Connection::open(&newer).unwrap();
        c.execute_batch("CREATE TABLE photo (x INTEGER);").unwrap();
        c.pragma_update(None, "user_version", crate::db::SCHEMA_VERSION + 1)
            .unwrap();
        drop(c);
        assert!(stage(lib.path(), &newer).unwrap_err().contains("newer"));
        assert!(std::fs::read_dir(lib.path()).unwrap().next().is_none());
    }

    #[test]
    fn applying_moves_the_current_library_and_its_wal_aside_and_keeps_every_row() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(4, bk.path());
        let live = library(lib.path(), 2);
        // Leave the live store open: its WAL and shared-memory files exist on disk, as after a crash.
        assert!(lib.path().join("library.sqlite3-wal").exists());
        stage(lib.path(), &file).unwrap();
        let wal_bytes = std::fs::read(lib.path().join("library.sqlite3-wal")).unwrap();
        std::mem::forget(live); // the process that held it is gone

        let applied = apply_pending(lib.path(), "20261207T010203Z")
            .unwrap()
            .unwrap();
        assert_eq!(applied.photos, 4);
        let previous = applied.previous.unwrap();
        assert_eq!(previous, "previous-20261207T010203Z");
        assert_eq!(count(&lib.path().join(LIBRARY)), 4);
        assert!(!lib.path().join(PENDING).exists());
        // The old library, WAL included, is intact in the holder folder and still holds its 2 rows.
        let held = lib.path().join(&previous);
        assert_eq!(
            std::fs::read(held.join("library.sqlite3-wal")).unwrap(),
            wal_bytes
        );
        assert_eq!(count(&held.join(LIBRARY)), 2);
    }

    #[test]
    fn nothing_staged_means_nothing_happens_and_a_missing_library_is_fine() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        assert_eq!(apply_pending(lib.path(), "t").unwrap(), None);
        // A first start with a staged backup and no current library creates no holder folder.
        let file = backup_of(2, bk.path());
        stage(lib.path(), &file).unwrap();
        let applied = apply_pending(lib.path(), "t").unwrap().unwrap();
        assert_eq!(
            applied,
            Applied {
                photos: 2,
                previous: None
            }
        );
        assert_eq!(count(&lib.path().join(LIBRARY)), 2);
        assert!(!lib.path().join("previous-t").exists());
    }

    #[test]
    fn a_staged_file_that_no_longer_verifies_stops_the_start_and_touches_nothing() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        drop(library(lib.path(), 2));
        stage(lib.path(), &file).unwrap();
        std::fs::write(lib.path().join(PENDING), b"damaged after staging").unwrap();
        assert!(apply_pending(lib.path(), "t").is_err());
        assert_eq!(count(&lib.path().join(LIBRARY)), 2);
        assert!(!lib.path().join("previous-t").exists());
    }

    #[test]
    fn undo_puts_every_moved_file_back_and_removes_the_empty_holder() {
        let lib = Scratch::new("rs-lib");
        let holder = lib.path().join("previous-t");
        std::fs::create_dir(&holder).unwrap();
        std::fs::write(holder.join("library.sqlite3"), b"db").unwrap();
        std::fs::write(holder.join("library.sqlite3-wal"), b"wal").unwrap();
        undo(
            lib.path(),
            &holder,
            &["library.sqlite3", "library.sqlite3-wal"],
        );
        assert_eq!(
            std::fs::read(lib.path().join("library.sqlite3")).unwrap(),
            b"db"
        );
        assert_eq!(
            std::fs::read(lib.path().join("library.sqlite3-wal")).unwrap(),
            b"wal"
        );
        assert!(!holder.exists());
    }

    #[test]
    fn an_existing_previous_folder_is_never_reused() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        drop(library(lib.path(), 2));
        stage(lib.path(), &file).unwrap();
        std::fs::create_dir(lib.path().join("previous-t")).unwrap();
        std::fs::write(lib.path().join("previous-t").join("keep.txt"), b"keep").unwrap();
        let applied = apply_pending(lib.path(), "t").unwrap().unwrap();
        assert_eq!(applied.previous.as_deref(), Some("previous-t-2"));
        let kept = std::fs::read(lib.path().join("previous-t").join("keep.txt")).unwrap();
        assert_eq!(kept, b"keep");
        assert_eq!(count(&lib.path().join("previous-t-2").join(LIBRARY)), 2);
        assert_eq!(count(&lib.path().join(LIBRARY)), 3);
    }
}
