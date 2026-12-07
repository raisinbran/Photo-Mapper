//! Library backup: a consistent, verified copy of the catalog database in a folder the person
//! chose. The copy is made by SQLite itself (`VACUUM INTO`) from a transaction-consistent view, so
//! it is safe while the library is open. It is written under an owned temporary name, checked, and
//! only then given its final name without replacing anything.
//!
//! A backup holds the catalog only: photo records, locations, flags and settings. It does not hold
//! the original photos or the preview cache (previews are rebuilt). It contains each photo's GPS
//! position and the folder paths of the source roots, so it is as sensitive as the library.

use crate::db::Store;
use crate::export::{hard_link, place_with, Temp};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub file_name: String,
    pub photos: i64,
    pub bytes: u64,
    /// File name (not path) of a temporary copy that could not be removed from the folder after
    /// the backup was published; it holds the same private data.
    pub temp_left: Option<String>,
}

/// Allows one backup at a time. Dropping the guard frees the slot, whatever the outcome.
pub struct Running<'a>(&'a AtomicBool);

impl<'a> Running<'a> {
    pub fn begin(flag: &'a AtomicBool) -> Option<Running<'a>> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Running(flag))
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The steps that touch the file system after the copy is made, replaceable in tests.
pub struct Steps<'a> {
    pub verify: &'a dyn Fn(&Path, i64) -> Result<(), String>,
    pub remove: &'a dyn Fn(&Path) -> std::io::Result<()>,
}

/// Writes a backup of `store` into `dest`, which must already be a folder.
pub fn create(store: &Mutex<Store>, dest: &Path) -> Result<BackupInfo, String> {
    create_with(
        store,
        dest,
        &Steps {
            verify: &verify,
            remove: &|p| std::fs::remove_file(p),
        },
    )
}

pub fn create_with(
    store: &Mutex<Store>,
    dest: &Path,
    steps: &Steps<'_>,
) -> Result<BackupInfo, String> {
    if !dest.is_dir() {
        return Err("The backup folder does not exist.".into());
    }
    let mut temp = Temp::create(dest).map_err(|e| format!("Could not write to the folder: {e}"))?;
    match write_and_publish(store, dest, &mut temp, steps) {
        Ok(info) => Ok(info),
        Err(message) => {
            // Remove only our own temporary file, and say so if that did not work.
            temp.armed = false;
            // Warn unless the removal worked or the file is confirmed gone.
            let left = match (steps.remove)(&temp.path) {
                Ok(()) => false,
                Err(e) => e.kind() != ErrorKind::NotFound,
            };
            Err(if left {
                format!(
                    "{message} A temporary file named {} may remain in the folder; it can hold the \
                     same private data, so delete it.",
                    base_name(&temp.path)
                )
            } else {
                message
            })
        }
    }
}

fn base_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn write_and_publish(
    store: &Mutex<Store>,
    dest: &Path,
    temp: &mut Temp,
    steps: &Steps<'_>,
) -> Result<BackupInfo, String> {
    temp.release();
    let (stamp, photos) = {
        let guard = store
            .lock()
            .map_err(|_| "The library is busy.".to_string())?;
        let conn = guard.conn();
        let stamp: String = conn
            .query_row("SELECT strftime('%Y%m%dT%H%M%SZ', 'now')", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let photos: i64 = conn
            .query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let target = temp
            .path
            .to_str()
            .ok_or("The backup folder name cannot be used.")?;
        // INTO accepts the empty file this backup owns; it fails rather than overwrite real data.
        conn.execute("VACUUM INTO ?1", [target])
            .map_err(|e| format!("The backup could not be written: {e}"))?;
        (stamp, photos)
    };
    (steps.verify)(&temp.path, photos)?;
    let bytes = std::fs::metadata(&temp.path)
        .map_err(|e| e.to_string())?
        .len();
    let base = format!("photo-mapper-library-{stamp}");
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{base}.sqlite3")
        } else {
            format!("{base} ({n}).sqlite3")
        };
        match place_with(&temp.path, &dest.join(&name), hard_link, steps.remove) {
            Ok(removed) => {
                temp.armed = false;
                return Ok(BackupInfo {
                    file_name: name,
                    photos,
                    bytes,
                    temp_left: (!removed).then(|| base_name(&temp.path)),
                });
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err(
                    "The folder's file system cannot hold the backup safely (it needs \
                            hard links, which many removable drives lack)."
                        .into(),
                )
            }
        }
    }
    Err("Too many backups with the same name.".into())
}

/// Opens the copy read-only and checks it is a sound library with the same photo count.
fn verify(path: &Path, photos: i64) -> Result<(), String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("The backup could not be reopened: {e}"))?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if check != "ok" {
        return Err(format!("The backup failed its integrity check: {check}"));
    }
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if version != crate::db::SCHEMA_VERSION {
        return Err("The backup has an unexpected library version.".into());
    }
    let copied: i64 = conn
        .query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if copied != photos {
        return Err("The backup holds a different number of photos than the library.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Gps, NewPhoto};
    use crate::test_support::Scratch;

    fn filled(lib: &Scratch, n: usize) -> Mutex<Store> {
        let mut store = Store::open(&lib.path().join("library.sqlite3")).unwrap();
        let root = store.add_root("src", "/tmp/pm-backup-test").unwrap();
        let photos: Vec<NewPhoto> = (0..n)
            .map(|i| NewPhoto {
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
            })
            .collect();
        store.import_batch(root, &photos).unwrap();
        store.set_photo_flag(1, true).unwrap();
        Mutex::new(store)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_backup_of_an_open_library_reopens_with_the_same_photos_flags_and_locations() {
        let lib = Scratch::new("bk-lib");
        let dst = Scratch::new("bk-dst");
        let store = filled(&lib, 3);
        let info = create(&store, dst.path()).unwrap();
        assert_eq!(info.photos, 3);
        assert!(info.file_name.starts_with("photo-mapper-library-") && info.bytes > 0);
        assert_eq!(names(dst.path()), vec![info.file_name.clone()]);

        let copy = Store::open(&dst.path().join(&info.file_name)).unwrap();
        assert_eq!(copy.catalog_counts().unwrap().total, 3);
        assert_eq!(copy.catalog_counts().unwrap().located, 3);
        let flagged = copy
            .all_photos()
            .unwrap()
            .iter()
            .filter(|p| p.flagged)
            .count();
        assert_eq!(flagged, 1);
        // The live library is untouched and still writable.
        assert_eq!(store.lock().unwrap().catalog_counts().unwrap().total, 3);
    }

    #[test]
    fn existing_files_are_never_replaced_and_names_do_not_collide() {
        let lib = Scratch::new("bk-lib");
        let dst = Scratch::new("bk-dst");
        let store = filled(&lib, 1);
        let a = create(&store, dst.path()).unwrap();
        let b = create(&store, dst.path()).unwrap();
        assert_ne!(a.file_name, b.file_name);
        assert_eq!(names(dst.path()).len(), 2);
        // A person's file with a backup-looking name survives.
        let theirs = dst.path().join("theirs.sqlite3");
        std::fs::write(&theirs, b"keep").unwrap();
        create(&store, dst.path()).unwrap();
        assert_eq!(std::fs::read(&theirs).unwrap(), b"keep");
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let lib = Scratch::new("bk-lib");
        let dst = Scratch::new("bk-dst");
        let store = filled(&lib, 1);
        assert!(create(&store, &dst.path().join("nope")).is_err());
    }

    #[test]
    fn a_failed_verification_publishes_nothing_and_removes_the_temporary_file() {
        let lib = Scratch::new("bk-lib");
        let dst = Scratch::new("bk-dst");
        let store = filled(&lib, 2);
        let reject =
            |_: &Path, _: i64| Err("The backup holds a different number of photos.".to_string());
        let steps = Steps {
            verify: &reject,
            remove: &|p| std::fs::remove_file(p),
        };
        let err = create_with(&store, dst.path(), &steps).unwrap_err();
        assert!(err.contains("different number"));
        assert!(!err.contains("may remain"));
        assert!(names(dst.path()).is_empty());
    }

    #[test]
    fn a_failed_cleanup_is_reported_both_on_success_and_on_failure() {
        let lib = Scratch::new("bk-lib");
        let dst = Scratch::new("bk-dst");
        let store = filled(&lib, 1);
        let stuck = |_: &Path| Err(std::io::Error::from(ErrorKind::PermissionDenied));
        // Success: the backup is published, but the temporary name stays and the result says so.
        let ok = Steps {
            verify: &verify,
            remove: &stuck,
        };
        let info = create_with(&store, dst.path(), &ok).unwrap();
        let left = info.temp_left.clone().expect("leftover name is reported");
        assert!(left.starts_with(".pm-export-") && left.ends_with(".part"));
        let mut expected = vec![info.file_name.clone(), left];
        expected.sort();
        assert_eq!(
            names(dst.path()),
            expected,
            "the backup plus exactly the named leftover"
        );
        // Failure: the error names the file that may remain.
        let reject = |_: &Path, _: i64| Err("no".to_string());
        let bad = Steps {
            verify: &reject,
            remove: &stuck,
        };
        let err = create_with(&store, dst.path(), &bad).unwrap_err();
        let leftover = names(dst.path())
            .into_iter()
            .find(|n| n.starts_with(".pm-export-") && n != info.temp_left.as_ref().unwrap())
            .expect("the failed attempt's temporary file is still there");
        assert!(err.contains("may remain") && err.contains(&leftover));

        // A cleanup that reports "not found" means the file is confirmed gone: no warning.
        let gone = |_: &Path| Err(std::io::Error::from(ErrorKind::NotFound));
        let quiet = Steps {
            verify: &reject,
            remove: &gone,
        };
        assert!(!create_with(&store, dst.path(), &quiet)
            .unwrap_err()
            .contains("may remain"));
    }

    #[test]
    fn only_one_backup_runs_at_a_time() {
        let flag = AtomicBool::new(false);
        let first = Running::begin(&flag).unwrap();
        assert!(Running::begin(&flag).is_none());
        drop(first);
        assert!(Running::begin(&flag).is_some());
    }
}
