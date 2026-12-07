//! Library backup: a consistent, verified copy of the catalog database in a folder the person
//! chose. The copy is made by SQLite itself (`VACUUM INTO`) from a transaction-consistent view, so
//! it is safe while the library is open. It is written under an owned temporary name, checked, and
//! only then given its final name without replacing anything.
//!
//! A backup holds the catalog only: photo records, locations, flags and settings. It does not hold
//! the original photos or the preview cache (previews are rebuilt). It contains each photo's GPS
//! position and the folder paths of the source roots, so it is as sensitive as the library.

use crate::db::Store;
use crate::export::{hard_link, place, Temp};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub file_name: String,
    pub photos: i64,
    pub bytes: u64,
}

/// Writes a backup of `store` into `dest`, which must already be a folder.
pub fn create(store: &Mutex<Store>, dest: &Path) -> Result<BackupInfo, String> {
    if !dest.is_dir() {
        return Err("The backup folder does not exist.".into());
    }
    let mut temp = Temp::create(dest).map_err(|e| format!("Could not write to the folder: {e}"))?;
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
        // INTO accepts the empty file this export owns; it fails rather than overwrite real data.
        conn.execute("VACUUM INTO ?1", [target])
            .map_err(|e| format!("The backup could not be written: {e}"))?;
        (stamp, photos)
    };
    verify(&temp.path, photos)?;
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
        match place(&temp.path, &dest.join(&name), hard_link) {
            Ok(_) => {
                temp.armed = false;
                return Ok(BackupInfo {
                    file_name: name,
                    photos,
                    bytes,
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
    fn failures_leave_no_temporary_files_and_a_missing_folder_is_an_error() {
        let lib = Scratch::new("bk-lib");
        let dst = Scratch::new("bk-dst");
        let store = filled(&lib, 1);
        assert!(create(&store, &dst.path().join("nope")).is_err());
        // Verification rejects a copy with the wrong photo count and nothing is published.
        let info = create(&store, dst.path()).unwrap();
        assert!(verify(&dst.path().join(&info.file_name), 99).is_err());
        assert_eq!(names(dst.path()), [info.file_name]);
    }
}
