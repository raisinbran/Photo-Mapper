//! Restoring a library from a backup, without ever discarding the current one.
//!
//! Restoring happens in two steps because the library is open while the app runs. Choosing a
//! backup only *stages* it: the backup is opened read-only, checked, rewritten by SQLite into a
//! temporary file, brought up to the current schema and read through the app's own catalog code,
//! and only then published as `restore-pending.sqlite3`. The next time the app starts, after it
//! took the library's exclusive lock and before the library is opened, `apply_pending` runs a
//! journalled swap: the current database and its WAL and shared-memory files are moved together
//! into a new `previous-<time>` folder and the staged copy is put in place. The journal records
//! the folder before the first move, so a start after an interruption resumes the same swap and
//! the old database never ends up separated from its WAL. Nothing is deleted. If anything about
//! the file state is uncertain, the start stops with a message and the next start tries again.

use crate::db::Store;
use crate::export::{failure_message, hard_link, place_with, Temp};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::io::{ErrorKind, Write};
use std::path::Path;

pub const PENDING: &str = "restore-pending.sqlite3";
pub const JOURNAL: &str = "restore-journal";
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
    /// Base name of a temporary copy of the backup that could not be removed from the folder.
    pub temp_left: Option<String>,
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

const NOT_A_BACKUP: &str = "That file is not a Photo Mapper library backup.";

/// Quick read-only look at a chosen file: a sound SQLite file from this or an older app version
/// that has a photo table. Says nothing about whether its contents are usable; see `validate`.
fn look(path: &Path) -> Result<(), String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| NOT_A_BACKUP.to_string())?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|_| NOT_A_BACKUP.to_string())?;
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
    conn.query_row("SELECT count(*) FROM photo", [], |r| r.get::<_, i64>(0))
        .map_err(|_| NOT_A_BACKUP.to_string())?;
    Ok(())
}

/// Opens `path` with the app's own library code, which brings an older schema up to date, and
/// reads everything the app reads at start. Only for files this app owns (the staged copy): it
/// may write the migration. Returns the photo count.
fn validate(path: &Path) -> Result<i64, String> {
    let store = Store::open(path)
        .map_err(|_| "That backup could not be opened as a library.".to_string())?;
    let bad = |_| "That backup is not a usable Photo Mapper library.".to_string();
    let counts = store.catalog_counts().map_err(bad)?;
    store.all_photos().map_err(bad)?;
    store.photo_files().map_err(bad)?;
    store.online_maps().map_err(bad)?;
    Ok(counts.total)
}

/// Removes the WAL and shared-memory files SQLite may have left beside one of our own files.
fn remove_side_files(path: &Path) {
    for suffix in ["-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        let _ = std::fs::remove_file(std::path::PathBuf::from(name));
    }
}

/// Leaves one of our own staged files as a single self-contained file: no WAL mode, no side
/// files, so merely looking at it later creates nothing in the library folder.
fn settle(path: &Path) -> Result<(), String> {
    {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.pragma_update(None, "journal_mode", "DELETE")
            .map_err(|e| e.to_string())?;
    }
    remove_side_files(path);
    Ok(())
}

/// The backup staged in `dir`, if any, with its photo count.
pub fn staged(dir: &Path) -> Option<Staged> {
    let path = dir.join(PENDING);
    if !path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let photos = conn
        .query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
        .ok()?;
    Some(Staged {
        photos,
        temp_left: None,
    })
}

/// Verifies `backup` and stages it for the next start. Refuses if a restore is already staged.
pub fn stage(dir: &Path, backup: &Path) -> Result<Staged, String> {
    stage_with(dir, backup, &|p| std::fs::remove_file(p))
}

pub fn stage_with(
    dir: &Path,
    backup: &Path,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<Staged, String> {
    if dir.join(PENDING).symlink_metadata().is_ok() {
        return Err("A restore is already waiting for the next start. Discard it first.".into());
    }
    look(backup)?;
    let mut temp =
        Temp::create(dir).map_err(|e| format!("Could not write to the library folder: {e}"))?;
    temp.release();
    match stage_copy(dir, backup, &mut temp, remove) {
        Ok(staged) => Ok(staged),
        Err(message) => {
            remove_side_files(&temp.path);
            Err(failure_message(&mut temp, remove, message))
        }
    }
}

fn stage_copy(
    dir: &Path,
    backup: &Path,
    temp: &mut Temp,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<Staged, String> {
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
    // Brought up to the current schema and read like the app reads a library, before publishing.
    let photos = validate(&temp.path)?;
    settle(&temp.path)?;
    match place_with(&temp.path, &dir.join(PENDING), hard_link, remove) {
        Ok(removed) => {
            temp.armed = false;
            Ok(Staged {
                photos,
                temp_left: (!removed).then(|| {
                    temp.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
            })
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

/// Counts file system steps so a test can stop the swap after any one of them.
pub struct Fault {
    stop_after: Option<usize>,
    done: usize,
}

impl Fault {
    pub fn none() -> Fault {
        Fault {
            stop_after: None,
            done: 0,
        }
    }

    #[cfg(test)]
    fn after(n: usize) -> Fault {
        Fault {
            stop_after: Some(n),
            done: 0,
        }
    }

    fn step(&mut self) -> Result<(), String> {
        if self.stop_after == Some(self.done) {
            return Err("interrupted".into());
        }
        self.done += 1;
        Ok(())
    }
}

/// Whether `path` exists. An error is not "absent": it stops the swap rather than guessing.
fn exists(path: &Path) -> Result<bool, String> {
    path.try_exists().map_err(|e| {
        format!(
            "Could not tell whether {} exists: {e}",
            path.file_name().unwrap_or_default().to_string_lossy()
        )
    })
}

fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(f) = std::fs::File::open(dir) {
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Run at start, with the library lock held and before the library is opened. With a staged
/// restore (or a journalled swap that an earlier start did not finish) moves the current library
/// aside and puts the staged one in its place; with neither, does nothing. Errors stop the start;
/// the journal stays so the next start resumes, and no file is ever deleted.
pub fn apply_pending(dir: &Path, stamp: &str) -> Result<Option<Applied>, String> {
    apply_with(dir, stamp, &mut Fault::none())
}

fn apply_with(dir: &Path, stamp: &str, fault: &mut Fault) -> Result<Option<Applied>, String> {
    let journal = dir.join(JOURNAL);
    let pending = dir.join(PENDING);
    let holder_name = if exists(&journal)? {
        let text = std::fs::read_to_string(&journal)
            .map_err(|e| format!("Could not read the restore journal: {e}"))?;
        let name = text.trim().to_string();
        let ok =
            name.starts_with("previous-") && !name.contains(['/', '\\']) && !name.contains("..");
        if !ok {
            return Err("The restore journal is not understood; nothing was changed.".into());
        }
        name
    } else {
        if !exists(&pending)? {
            return Ok(None);
        }
        validate(&pending)?;
        settle(&pending)?;
        let name = new_holder(dir, stamp, fault)?;
        write_journal(dir, &journal, &name)?;
        fault.step()?;
        name
    };
    let holder = dir.join(&holder_name);
    std::fs::create_dir_all(&holder)
        .map_err(|e| format!("Could not prepare the previous-library folder: {e}"))?;
    let finish = |e: String| {
        format!(
            "{e} The restore will resume at the next start; your previous library is safe in the \
             library folder or in {holder_name}."
        )
    };

    let library = dir.join(LIBRARY);
    if exists(&pending).map_err(finish)? {
        // Database, WAL and shared memory move together, in this order, resuming where one stopped.
        for name in FILES {
            let (from, to) = (dir.join(name), holder.join(name));
            if exists(&from).map_err(finish)? {
                if exists(&to).map_err(finish)? {
                    return Err(finish(format!(
                        "{name} exists both in the library folder and in {holder_name}."
                    )));
                }
                std::fs::rename(&from, &to)
                    .map_err(|e| finish(format!("Could not move {name} aside: {e}")))?;
                sync_dir(dir);
                fault.step().map_err(finish)?;
            }
        }
        // Put the staged copy in place.
        std::fs::rename(&pending, &library)
            .map_err(|e| finish(format!("Could not put the restored library in place: {e}")))?;
        sync_dir(dir);
        fault.step().map_err(finish)?;
    } else if !exists(&library).map_err(finish)? {
        // The staged copy is gone and no library is in place: nothing safe to continue with.
        return Err(finish(
            "Neither a staged restore nor a library was found.".into(),
        ));
    }
    // Otherwise an earlier start already put the staged copy in place; only the journal is left.
    std::fs::remove_file(&journal)
        .map_err(|e| finish(format!("Could not finish the restore journal: {e}")))?;
    sync_dir(dir);
    fault.step().map_err(finish)?;

    let photos = {
        let conn = Connection::open_with_flags(&library, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        conn.query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
            .map_err(|e| e.to_string())?
    };
    let kept = match std::fs::remove_dir(&holder) {
        Ok(()) => None, // empty: there was no previous library
        Err(_) => Some(holder_name),
    };
    Ok(Some(Applied {
        photos,
        previous: kept,
    }))
}

/// Creates a fresh `previous-<stamp>` folder; a name that exists is never reused.
fn new_holder(dir: &Path, stamp: &str, fault: &mut Fault) -> Result<String, String> {
    for n in 1..1000 {
        let name = if n == 1 {
            format!("previous-{stamp}")
        } else {
            format!("previous-{stamp}-{n}")
        };
        match std::fs::create_dir(dir.join(&name)) {
            Ok(()) => {
                fault.step()?;
                return Ok(name);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not prepare the restore: {e}")),
        }
    }
    Err("Could not prepare the restore: too many previous libraries.".into())
}

/// Writes the journal (the chosen folder name) to a synced temporary file and publishes it
/// without replacing anything.
fn write_journal(dir: &Path, journal: &Path, holder: &str) -> Result<(), String> {
    let mut temp =
        Temp::create(dir).map_err(|e| format!("Could not write the restore journal: {e}"))?;
    temp.release();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(&temp.path)
        .map_err(|e| e.to_string())?;
    file.write_all(holder.as_bytes())
        .map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    let removed = place_with(&temp.path, journal, hard_link, |p| std::fs::remove_file(p))
        .map_err(|e| format!("Could not write the restore journal: {e}"))?;
    temp.armed = !removed; // a leftover temporary name is removed on drop; nothing else is touched
    sync_dir(dir);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup;
    use crate::catalog::{Gps, NewPhoto};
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

    fn fill(store: &mut Store, n: usize) {
        let root = store.add_root("src", "/tmp/pm-restore-test").unwrap();
        let photos: Vec<NewPhoto> = (0..n).map(photo).collect();
        store.import_batch(root, &photos).unwrap();
    }

    /// A library folder holding `n` photos as a crashed app leaves it: the database file plus a
    /// WAL and shared-memory file that hold the newest rows. Made by copying the files of a live
    /// library, so the copies stay on disk when that library closes cleanly.
    fn crash_image(dir: &Path, n: usize) {
        let live_dir = Scratch::new("rs-live");
        let mut live = Store::open(&live_dir.path().join(LIBRARY)).unwrap();
        fill(&mut live, n);
        for name in FILES {
            std::fs::copy(live_dir.path().join(name), dir.join(name)).unwrap();
        }
        drop(live);
        // The database file alone does not hold the rows; they are in the WAL.
        let alone = Scratch::new("rs-alone");
        std::fs::copy(dir.join(LIBRARY), alone.path().join(LIBRARY)).unwrap();
        let rows = Connection::open(alone.path().join(LIBRARY))
            .and_then(|c| c.query_row("SELECT count(*) FROM photo", [], |r| r.get::<_, i64>(0)))
            .unwrap_or(0);
        assert!(
            rows < n as i64,
            "the rows must live in the WAL for this test to mean anything"
        );
    }

    fn backup_of(n: usize, into: &Path) -> PathBuf {
        let lib = Scratch::new("rs-bk-src");
        let mut store = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut store, n);
        let store = Mutex::new(store);
        let info = backup::create(&store, into).unwrap();
        into.join(info.file_name)
    }

    fn count(path: &Path) -> i64 {
        Store::open(path).unwrap().catalog_counts().unwrap().total
    }

    fn holders(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_dir())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn staging_verifies_copies_and_leaves_the_backup_and_library_untouched() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        let before = std::fs::read(&file).unwrap();
        let mut live = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut live, 1);
        let s = stage(lib.path(), &file).unwrap();
        assert_eq!((s.photos, s.temp_left), (3, None));
        assert_eq!(staged(lib.path()).map(|s| s.photos), Some(3));
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(live.catalog_counts().unwrap().total, 1);
        assert!(stage(lib.path(), &file)
            .unwrap_err()
            .contains("already waiting"));
        assert_eq!(staged(lib.path()).map(|s| s.photos), Some(3));
        // No temporary or side files of the staged copy are left in the library folder.
        let stray: Vec<String> = std::fs::read_dir(lib.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with('.') || n.starts_with("restore-pending.sqlite3-"))
            .collect();
        assert!(stray.is_empty(), "{stray:?}");
        discard(lib.path()).unwrap();
        assert!(staged(lib.path()).is_none());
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
        let other = bk.path().join("other.sqlite3");
        Connection::open(&other)
            .unwrap()
            .execute_batch("CREATE TABLE t (x INTEGER);")
            .unwrap();
        assert!(stage(lib.path(), &other).is_err());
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
    fn a_fabricated_database_with_the_right_version_and_a_photo_table_is_rejected() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let mut live = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut live, 2);
        let fake = bk.path().join("fake.sqlite3");
        let c = Connection::open(&fake).unwrap();
        c.execute_batch("CREATE TABLE photo (x INTEGER);").unwrap();
        c.pragma_update(None, "user_version", crate::db::SCHEMA_VERSION)
            .unwrap();
        drop(c);
        let err = stage(lib.path(), &fake).unwrap_err();
        assert!(
            err.contains("not a usable") || err.contains("could not be opened"),
            "{err}"
        );
        assert!(staged(lib.path()).is_none());
        assert_eq!(live.catalog_counts().unwrap().total, 2);
        let leftovers: Vec<_> = std::fs::read_dir(lib.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with("library.sqlite3"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn a_valid_older_schema_is_migrated_in_the_staged_copy() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let old = bk.path().join("v2.sqlite3");
        let c = Connection::open(&old).unwrap();
        c.execute_batch(crate::db::MIGRATIONS[0]).unwrap();
        c.execute_batch(crate::db::MIGRATIONS[1]).unwrap();
        c.execute(
            "INSERT INTO source_root (label, path) VALUES ('s', '/tmp/x')",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO photo (root_id, rel_path, size_bytes, content_hash, gps_state, lat, lon)
             VALUES (1, 'a.jpg', 10, 'h', 'located', 1.0, 2.0)",
            [],
        )
        .unwrap();
        c.pragma_update(None, "user_version", 2).unwrap();
        drop(c);
        let s = stage(lib.path(), &old).unwrap();
        assert_eq!(s.photos, 1);
        let applied = apply_pending(lib.path(), "t").unwrap().unwrap();
        assert_eq!(applied.photos, 1);
        let store = Store::open(&lib.path().join(LIBRARY)).unwrap();
        assert_eq!(store.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
    }

    #[test]
    fn staging_reports_a_temporary_copy_it_could_not_remove_on_success_and_on_failure() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(2, bk.path());
        let stuck = |_: &Path| Err(std::io::Error::from(ErrorKind::PermissionDenied));
        let s = stage_with(lib.path(), &file, &stuck).unwrap();
        let left = s.temp_left.expect("the leftover is named");
        assert!(left.starts_with(".pm-export-") && lib.path().join(&left).exists());
        discard(lib.path()).unwrap();
        std::fs::remove_file(lib.path().join(&left)).unwrap();

        let fake = bk.path().join("fake.sqlite3");
        let c = Connection::open(&fake).unwrap();
        c.execute_batch("CREATE TABLE photo (x INTEGER);").unwrap();
        c.pragma_update(None, "user_version", crate::db::SCHEMA_VERSION)
            .unwrap();
        drop(c);
        let err = stage_with(lib.path(), &fake, &stuck).unwrap_err();
        let named = std::fs::read_dir(lib.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with(".pm-export-"))
            .expect("the failed attempt left its temporary file");
        assert!(err.contains("may remain") && err.contains(&named), "{err}");
        // Confirmed gone: no warning.
        let gone = |_: &Path| Err(std::io::Error::from(ErrorKind::NotFound));
        assert!(!stage_with(lib.path(), &fake, &gone)
            .unwrap_err()
            .contains("may remain"));
    }

    #[test]
    fn applying_moves_the_database_and_its_wal_aside_together_and_keeps_every_row() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(4, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        let wal_bytes = std::fs::read(lib.path().join("library.sqlite3-wal")).unwrap();
        let applied = apply_pending(lib.path(), "20261207T010203Z")
            .unwrap()
            .unwrap();
        assert_eq!(applied.photos, 4);
        let previous = applied.previous.unwrap();
        assert_eq!(previous, "previous-20261207T010203Z");
        assert_eq!(count(&lib.path().join(LIBRARY)), 4);
        assert!(!lib.path().join(PENDING).exists() && !lib.path().join(JOURNAL).exists());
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
        assert!(holders(lib.path()).is_empty());
    }

    #[test]
    fn interrupting_the_swap_after_any_step_loses_nothing_and_the_next_start_finishes_it() {
        let mut interrupted_at_least_once = false;
        for stop in 0..12 {
            let lib = Scratch::new("rs-lib");
            let bk = Scratch::new("rs-bk");
            let file = backup_of(4, bk.path());
            crash_image(lib.path(), 2);
            stage(lib.path(), &file).unwrap();

            let originals: Vec<(&str, Vec<u8>)> = FILES
                .iter()
                .map(|n| (*n, std::fs::read(lib.path().join(n)).unwrap()))
                .collect();
            let first = apply_with(lib.path(), "t", &mut Fault::after(stop));
            interrupted_at_least_once |= first.is_err();
            if let Err(message) = &first {
                assert!(message.contains("interrupted"), "{message}");
                // Whatever the state, every file of the old library is still on disk, unchanged,
                // in the library folder or in the previous-library folder: nothing was lost.
                for (name, bytes) in &originals {
                    let homes: Vec<PathBuf> = [lib.path().to_path_buf()]
                        .into_iter()
                        .chain(holders(lib.path()))
                        .map(|d| d.join(name))
                        .filter(|p| p.exists())
                        .collect();
                    // After the staged copy is installed, a new library may sit in the library
                    // folder too; the old file must still be somewhere, byte for byte.
                    let intact = homes
                        .iter()
                        .filter(|p| std::fs::read(p).unwrap() == *bytes)
                        .count();
                    assert_eq!(intact, 1, "stop {stop}: {name} must survive unchanged");
                }
            }
            // The next start resumes (or has nothing left to do) and ends in the same final state.
            let again = apply_pending(lib.path(), "later").unwrap();
            let _ = again; // the final state below is what matters, whichever step was interrupted
            assert_eq!(count(&lib.path().join(LIBRARY)), 4, "stop {stop}");
            let full: Vec<PathBuf> = holders(lib.path())
                .into_iter()
                .filter(|h| std::fs::read_dir(h).unwrap().next().is_some())
                .collect();
            assert_eq!(full.len(), 1, "stop {stop}: exactly one previous library");
            assert_eq!(
                count(&full[0].join(LIBRARY)),
                2,
                "stop {stop}: old rows kept with their WAL"
            );
            assert!(!lib.path().join(JOURNAL).exists() && !lib.path().join(PENDING).exists());
        }
        assert!(interrupted_at_least_once);
    }

    #[test]
    fn uncertain_file_state_fails_closed_and_changes_nothing() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        // A journal naming a folder that already holds a database while another sits in the library folder.
        let holder = lib.path().join("previous-x");
        std::fs::create_dir(&holder).unwrap();
        std::fs::write(holder.join(LIBRARY), b"another database").unwrap();
        std::fs::write(lib.path().join(JOURNAL), b"previous-x").unwrap();
        let err = apply_pending(lib.path(), "t").unwrap_err();
        assert!(err.contains("exists both"), "{err}");
        assert_eq!(
            std::fs::read(holder.join(LIBRARY)).unwrap(),
            b"another database"
        );
        assert!(lib.path().join(LIBRARY).exists() && lib.path().join(PENDING).exists());
        // A journal that does not name a previous-… folder is not followed anywhere.
        std::fs::write(lib.path().join(JOURNAL), b"../elsewhere").unwrap();
        assert!(apply_pending(lib.path(), "t")
            .unwrap_err()
            .contains("not understood"));
    }

    #[test]
    fn an_existing_previous_folder_is_never_reused() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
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
