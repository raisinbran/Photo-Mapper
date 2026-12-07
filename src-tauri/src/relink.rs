//! Pointing a source folder at a new location (the library moved, a drive letter or mount point
//! changed) after checking that the files there are the same photos.
//!
//! Nothing is guessed: every photo of the folder is looked up by its recorded relative path in the
//! chosen folder and accepted only if its size and SHA-256 match what was imported. A file with
//! the same name but different content refuses the whole relink. Files that are not there stay
//! missing; the folder is still relinked if at least one file matched. No original is touched.

use crate::catalog::PhotoFile;
use crate::db::Store;
use crate::import::{check_files, resolve_original, same_content};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relinked {
    /// Whether the folder now points at the chosen location.
    pub applied: bool,
    /// Photos found at the new location with identical content.
    pub matched: usize,
    /// Photos not found there (they stay missing).
    pub absent: usize,
    /// Photos whose file there has the same name but different content.
    pub different: usize,
    /// Why nothing changed, when `applied` is false.
    pub reason: Option<String>,
}

/// Checks `picked` against folder `root_id` and, only if safe, points the folder at it.
pub fn relink(store: &Mutex<Store>, root_id: i64, picked: &Path) -> Result<Relinked, String> {
    let (old_path, files, others) = {
        let s = store
            .lock()
            .map_err(|_| "The library is busy.".to_string())?;
        let roots = s.roots().map_err(|e| e.to_string())?;
        let Some(this) = roots.iter().find(|r| r.id == root_id) else {
            return Err("That source folder is not in the library.".into());
        };
        let old = this.path.clone();
        let files: Vec<PhotoFile> = s
            .photo_files()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|f| f.root == old)
            .collect();
        let others: Vec<String> = roots
            .into_iter()
            .filter(|r| r.id != root_id)
            .map(|r| r.path)
            .collect();
        (old, files, others)
    };
    let refuse = |reason: &str, counts: (usize, usize, usize)| Relinked {
        applied: false,
        matched: counts.0,
        absent: counts.1,
        different: counts.2,
        reason: Some(reason.to_string()),
    };

    let real = std::fs::canonicalize(picked)
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| "That folder cannot be read.".to_string())?;
    let new_path = real
        .to_str()
        .ok_or_else(|| "That folder's name cannot be stored.".to_string())?
        .to_string();
    if new_path == old_path {
        return Ok(refuse("That is already this folder's location.", (0, 0, 0)));
    }
    if others.contains(&new_path) {
        return Ok(refuse(
            "Another source folder already uses that location.",
            (0, 0, 0),
        ));
    }

    let (mut matched, mut absent, mut different) = (0, 0, 0);
    for f in &files {
        match resolve_original(&new_path, &f.rel_path) {
            None => absent += 1,
            Some(found) if same_content(&found, f.size_bytes, &f.content_hash) => matched += 1,
            Some(_) => different += 1,
        }
    }
    let counts = (matched, absent, different);
    if different > 0 {
        return Ok(refuse(
            "Some files there have the same names but different content, so nothing was changed.",
            counts,
        ));
    }
    if matched == 0 {
        return Ok(refuse(
            "None of this folder's photos were found there, so nothing was changed.",
            counts,
        ));
    }
    store
        .lock()
        .map_err(|_| "The library is busy.".to_string())?
        .set_root_path(root_id, &new_path)
        .map_err(|e| e.to_string())?;
    // Refresh present/missing for every photo against the new location.
    check_files(store).map_err(|e| e.to_string())?;
    Ok(Relinked {
        applied: true,
        matched,
        absent,
        different,
        reason: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Gps, NewPhoto};
    use crate::metadata;
    use crate::test_support::Scratch;
    use std::fs;

    fn bytes(tag: u8) -> Vec<u8> {
        (0..64).map(|i| tag.wrapping_add(i)).collect()
    }

    /// A library with `names` imported from a real folder, as the importer records them.
    fn library(src: &Path, names: &[&str]) -> (Scratch, Mutex<Store>) {
        let dir = Scratch::new("rl-lib");
        let store = Store::open(&dir.path().join("library.sqlite3")).unwrap();
        let root = fs::canonicalize(src).unwrap();
        let id = store.add_root("src", root.to_str().unwrap()).unwrap();
        let mut store = store;
        let photos: Vec<NewPhoto> = names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let data = bytes(u8::try_from(i).unwrap());
                fs::write(src.join(n), &data).unwrap();
                let (hash, size) = metadata::content_hash(&data[..]).unwrap();
                NewPhoto {
                    rel_path: (*n).into(),
                    size_bytes: size,
                    content_hash: hash,
                    gps: Gps::Absent,
                    captured: None,
                    make: None,
                    model: None,
                    orientation: None,
                    width: None,
                    height: None,
                    stamp: None,
                }
            })
            .collect();
        store.import_batch(id, &photos).unwrap();
        (dir, Mutex::new(store))
    }

    fn copy_all(from: &Path, to: &Path, skip: &[&str]) {
        for e in fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            if !skip.contains(&e.file_name().to_str().unwrap()) {
                fs::copy(e.path(), to.join(e.file_name())).unwrap();
            }
        }
    }

    fn counts(store: &Mutex<Store>) -> (i64, i64) {
        let r = store.lock().unwrap().roots().unwrap();
        (r[0].photos, r[0].missing)
    }

    #[test]
    fn a_moved_folder_is_relinked_and_everything_is_present_again() {
        let old = Scratch::new("rl-old");
        let new = Scratch::new("rl-new");
        let (_dir, store) = library(old.path(), &["a.jpg", "b.jpg"]);
        copy_all(old.path(), new.path(), &[]);
        fs::remove_dir_all(old.path()).unwrap();
        check_files(&store).unwrap();
        assert_eq!(counts(&store), (2, 2));
        let done = relink(&store, 1, new.path()).unwrap();
        assert_eq!(
            (done.applied, done.matched, done.absent, done.different),
            (true, 2, 0, 0)
        );
        assert_eq!(counts(&store), (2, 0));
        let root = store.lock().unwrap().roots().unwrap()[0].path.clone();
        assert_eq!(
            root,
            fs::canonicalize(new.path()).unwrap().to_str().unwrap()
        );
    }

    #[test]
    fn files_that_did_not_move_stay_missing_but_the_folder_is_still_relinked() {
        let old = Scratch::new("rl-old");
        let new = Scratch::new("rl-new");
        let (_dir, store) = library(old.path(), &["a.jpg", "b.jpg"]);
        copy_all(old.path(), new.path(), &["b.jpg"]);
        let done = relink(&store, 1, new.path()).unwrap();
        assert_eq!((done.applied, done.matched, done.absent), (true, 1, 1));
        assert_eq!(counts(&store), (2, 1));
    }

    #[test]
    fn a_same_named_file_with_different_content_refuses_and_changes_nothing() {
        let old = Scratch::new("rl-old");
        let new = Scratch::new("rl-new");
        let (_dir, store) = library(old.path(), &["a.jpg", "b.jpg"]);
        copy_all(old.path(), new.path(), &[]);
        fs::write(new.path().join("b.jpg"), b"someone else's photo").unwrap();
        let before = store.lock().unwrap().roots().unwrap();
        let done = relink(&store, 1, new.path()).unwrap();
        assert!(!done.applied);
        assert_eq!((done.matched, done.different), (1, 1));
        assert_eq!(store.lock().unwrap().roots().unwrap(), before);
    }

    #[test]
    fn an_unrelated_folder_and_the_same_folder_change_nothing() {
        let old = Scratch::new("rl-old");
        let empty = Scratch::new("rl-empty");
        let (_dir, store) = library(old.path(), &["a.jpg"]);
        let none = relink(&store, 1, empty.path()).unwrap();
        assert!(!none.applied && none.matched == 0);
        let same = relink(&store, 1, old.path()).unwrap();
        assert!(!same.applied);
        assert!(relink(&store, 99, empty.path()).is_err());
        assert!(relink(&store, 1, &empty.path().join("nope")).is_err());
    }

    #[test]
    fn a_location_another_source_folder_uses_is_refused() {
        let old = Scratch::new("rl-old");
        let other = Scratch::new("rl-other");
        let (_dir, store) = library(old.path(), &["a.jpg"]);
        let other_real = fs::canonicalize(other.path()).unwrap();
        store
            .lock()
            .unwrap()
            .add_root("other", other_real.to_str().unwrap())
            .unwrap();
        fs::copy(old.path().join("a.jpg"), other.path().join("a.jpg")).unwrap();
        let done = relink(&store, 1, other.path()).unwrap();
        assert!(!done.applied);
        assert!(done.reason.unwrap().contains("Another source folder"));
    }
}
