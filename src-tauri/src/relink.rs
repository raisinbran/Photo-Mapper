//! Pointing a source folder at a new location (the library moved, a drive letter or mount point
//! changed) after checking that the files there are the same photos and drawings.
//!
//! Nothing is guessed: every photo of the folder is looked up by its recorded relative path in the
//! chosen folder and accepted only if its size and SHA-256 match what was imported. A file with
//! the same name but different content refuses the whole relink. CAD drawings stored under the
//! folder are checked the same way, so no stored file acquires a new location unverified. Files that are not there stay
//! missing; the folder is still relinked if at least one file matched. The new path and the verified
//! state of every photo of the folder are committed together. Choosing the folder's current location
//! rechecks it the same way without redirecting anything. No original is touched.

use crate::catalog::PhotoFile;
use crate::db::Store;
use crate::import::{resolve_original, verified_stamp};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relinked {
    /// Whether the result was committed (the folder's photos were rechecked and, if the location
    /// differed, the folder now points at the chosen one).
    pub applied: bool,
    /// Whether the folder's location changed (false for a recheck of the current location).
    pub redirected: bool,
    /// Photos and drawings found at the new location with identical content.
    pub matched: usize,
    /// Photos and drawings not found there (they stay missing).
    pub absent: usize,
    /// Photos and drawings whose file there has the same name but different content.
    pub different: usize,
    /// How many of `matched` are drawings, so the photos are `matched - matched_drawings`.
    pub matched_drawings: usize,
    /// How many of `absent` are drawings.
    pub absent_drawings: usize,
    /// Why nothing changed, when `applied` is false.
    pub reason: Option<String>,
}

/// Checks `picked` against folder `root_id` and, only if safe, points the folder at it.
pub fn relink(store: &Mutex<Store>, root_id: i64, picked: &Path) -> Result<Relinked, String> {
    let (old_path, files, drawings, others) = {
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
        let drawings = s.drawing_files(root_id).map_err(|e| e.to_string())?;
        let others: Vec<String> = roots
            .into_iter()
            .filter(|r| r.id != root_id)
            .map(|r| r.path)
            .collect();
        (old, files, drawings, others)
    };
    let refuse = |reason: &str, counts: (usize, usize, usize), drawn: (usize, usize)| Relinked {
        applied: false,
        redirected: false,
        matched: counts.0,
        absent: counts.1,
        different: counts.2,
        matched_drawings: drawn.0,
        absent_drawings: drawn.1,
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
    let redirect = new_path != old_path;
    if redirect && others.contains(&new_path) {
        return Ok(refuse(
            "Another source folder already uses that location.",
            (0, 0, 0),
            (0, 0),
        ));
    }

    let (mut matched, mut absent, mut different) = (0, 0, 0);
    let mut states: Vec<(i64, bool, Option<i64>)> = Vec::with_capacity(files.len());
    for f in &files {
        match resolve_original(&new_path, &f.rel_path) {
            None => {
                absent += 1;
                states.push((f.id, false, None));
            }
            Some(found) => match verified_stamp(&found, f.size_bytes, &f.content_hash) {
                Some(stamp) => {
                    matched += 1;
                    states.push((f.id, true, stamp));
                }
                None => different += 1,
            },
        }
    }
    let (photos_matched, photos_absent) = (matched, absent);
    let mut drawing_states: Vec<(i64, bool)> = Vec::with_capacity(drawings.len());
    for d in &drawings {
        match resolve_original(&new_path, &d.rel_path) {
            None => {
                absent += 1;
                drawing_states.push((d.id, false));
            }
            Some(found) => match verified_stamp(&found, d.size_bytes, &d.content_hash) {
                Some(_) => {
                    matched += 1;
                    drawing_states.push((d.id, true));
                }
                None => different += 1,
            },
        }
    }
    let counts = (matched, absent, different);
    let drawn = (matched - photos_matched, absent - photos_absent);
    if different > 0 {
        return Ok(refuse(
            "Some files there have the same names but different content, so nothing was changed.",
            counts,
            drawn,
        ));
    }
    if matched == 0 {
        return Ok(refuse(
            "None of this folder's files were found there, so nothing was changed.",
            counts,
            drawn,
        ));
    }
    // One transaction: the new path and every verified state, or nothing.
    store
        .lock()
        .map_err(|_| "The library is busy.".to_string())?
        .relink_root(
            root_id,
            redirect.then_some(new_path.as_str()),
            &states,
            &drawing_states,
        )
        .map_err(|e| e.to_string())?;
    Ok(Relinked {
        applied: true,
        redirected: redirect,
        matched,
        absent,
        different,
        matched_drawings: drawn.0,
        absent_drawings: drawn.1,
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
        crate::import::check_files(&store).unwrap();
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
    fn an_unrelated_or_unknown_folder_changes_nothing() {
        let old = Scratch::new("rl-old");
        let empty = Scratch::new("rl-empty");
        let (_dir, store) = library(old.path(), &["a.jpg"]);
        let none = relink(&store, 1, empty.path()).unwrap();
        assert!(!none.applied && none.matched == 0);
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

    #[test]
    fn choosing_the_current_folder_rechecks_it_without_redirecting() {
        let old = Scratch::new("rl-old");
        let (_dir, store) = library(old.path(), &["a.jpg", "b.jpg"]);
        let kept = fs::read(old.path().join("b.jpg")).unwrap();
        fs::remove_file(old.path().join("b.jpg")).unwrap();
        let before_path = store.lock().unwrap().roots().unwrap()[0].path.clone();
        let first = relink(&store, 1, old.path()).unwrap();
        assert!(first.applied && !first.redirected);
        assert_eq!((first.matched, first.absent), (1, 1));
        assert_eq!(counts(&store), (2, 1));
        // The missing original is copied back, then the same folder is rechecked.
        fs::write(old.path().join("b.jpg"), kept).unwrap();
        let again = relink(&store, 1, old.path()).unwrap();
        assert!(again.applied && !again.redirected);
        assert_eq!(counts(&store), (2, 0));
        assert_eq!(store.lock().unwrap().roots().unwrap()[0].path, before_path);
    }

    #[test]
    fn a_failed_commit_leaves_the_path_and_every_state_as_they_were() {
        let old = Scratch::new("rl-old");
        let (_dir, store) = library(old.path(), &["a.jpg", "b.jpg"]);
        let before = store.lock().unwrap().photo_files().unwrap();
        let roots_before = store.lock().unwrap().roots().unwrap();
        // The second state names a photo that does not exist: the whole commit must roll back,
        // including the new path and the first (valid) state.
        let bad = vec![(before[0].id, false, None), (9999, true, None)];
        let err = store
            .lock()
            .unwrap()
            .relink_root(1, Some("/somewhere/else"), &bad, &[]);
        assert!(err.is_err());
        assert_eq!(store.lock().unwrap().roots().unwrap(), roots_before);
        assert_eq!(store.lock().unwrap().photo_files().unwrap(), before);
    }

    /// Adds a drawing record for `name`, whose DXF text is `text`, to folder 1 of `store`.
    fn add_drawing(store: &Mutex<Store>, src: &Path, name: &str, text: &str) -> i64 {
        fs::write(src.join(name), text).unwrap();
        let (hash, size) = metadata::content_hash(text.as_bytes()).unwrap();
        let drawing = crate::cad::dxf::parse(text, 0.01).unwrap();
        store
            .lock()
            .unwrap()
            .add_drawing(&crate::drawing_store::NewDrawing {
                root_id: 1,
                rel_path: name,
                size_bytes: size,
                content_hash: &hash,
                drawing: &drawing,
                format: crate::drawing_store::DrawingFormat::Dxf,
                crs_hint: None,
            })
            .unwrap()
            .id
    }

    const DXF: &str =
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n1\n21\n1\n0\nENDSEC\n0\nEOF\n";

    #[test]
    fn a_different_drawing_refuses_a_relink_even_when_every_photo_matches() {
        let old = Scratch::new("rl-old");
        let (_dir, store) = library(old.path(), &["a.jpg", "b.jpg"]);
        add_drawing(&store, old.path(), "plan.dxf", DXF);
        let new = Scratch::new("rl-new");
        for n in ["a.jpg", "b.jpg"] {
            fs::copy(old.path().join(n), new.path().join(n)).unwrap();
        }
        fs::write(new.path().join("plan.dxf"), DXF.replace("11\n1", "11\n9")).unwrap();
        let before = store.lock().unwrap().roots().unwrap()[0].path.clone();

        let r = relink(&store, 1, new.path()).unwrap();
        assert!(!r.applied);
        assert_eq!((r.matched, r.different, r.matched_drawings), (2, 1, 0));
        assert_eq!(store.lock().unwrap().roots().unwrap()[0].path, before);
        assert!(store.lock().unwrap().drawings().unwrap()[0].file_present);
    }

    #[test]
    fn matching_and_absent_drawings_are_verified_and_recorded_with_the_relink() {
        let old = Scratch::new("rl-old");
        let (_dir, store) = library(old.path(), &["a.jpg"]);
        let kept = add_drawing(&store, old.path(), "keep.dxf", DXF);
        let gone = add_drawing(
            &store,
            old.path(),
            "gone.dxf",
            &DXF.replace("21\n1", "21\n2"),
        );
        let new = Scratch::new("rl-new");
        fs::copy(old.path().join("a.jpg"), new.path().join("a.jpg")).unwrap();
        fs::copy(old.path().join("keep.dxf"), new.path().join("keep.dxf")).unwrap();

        let r = relink(&store, 1, new.path()).unwrap();
        assert!(r.applied && r.redirected);
        assert_eq!((r.matched, r.absent, r.different), (2, 1, 0));
        // One of the two matches and the one absent file are drawings, not photos (#155).
        assert_eq!((r.matched_drawings, r.absent_drawings), (1, 1));
        let list = store.lock().unwrap().drawings().unwrap();
        let present = |id| list.iter().find(|d| d.id == id).unwrap().file_present;
        assert!(present(kept) && !present(gone));
    }

    #[test]
    fn a_folder_with_only_drawings_can_be_relinked_when_they_match() {
        let old = Scratch::new("rl-old");
        let (_dir, store) = library(old.path(), &[]);
        add_drawing(&store, old.path(), "keep.dxf", DXF);
        let new = Scratch::new("rl-new");
        fs::copy(old.path().join("keep.dxf"), new.path().join("keep.dxf")).unwrap();
        let r = relink(&store, 1, new.path()).unwrap();
        assert!(r.applied && r.matched == 1 && r.matched_drawings == 1);
    }

    #[test]
    fn a_folder_counts_its_photos_and_drawings_apart_and_its_missing_files_together() {
        let old = Scratch::new("rl-old");
        let (_dir, store) = library(old.path(), &["a.jpg", "b.jpg"]);
        add_drawing(&store, old.path(), "keep.dxf", DXF);
        add_drawing(&store, old.path(), "gone.dxf", DXF);
        let new = Scratch::new("rl-new");
        copy_all(old.path(), new.path(), &["b.jpg", "gone.dxf"]);
        assert!(relink(&store, 1, new.path()).unwrap().applied);
        let root = &store.lock().unwrap().roots().unwrap()[0];
        assert_eq!((root.photos, root.drawings, root.missing), (2, 2, 2));
    }

    #[test]
    fn landxml_drawings_are_relinked_by_content_like_dxf() {
        let xml = r#"<LandXML version="1.2"><Alignments><Alignment><CoordGeom><Line><Start>0 0</Start><End>1 1</End></Line></CoordGeom></Alignment></Alignments></LandXML>"#;
        let old = Scratch::new("rl-old");
        let (_dir, store) = library(old.path(), &[]);
        fs::write(old.path().join("route.xml"), xml).unwrap();
        let (hash, size) = metadata::content_hash(xml.as_bytes()).unwrap();
        let read = crate::cad::landxml::parse_bytes(xml.as_bytes(), 0.01).unwrap();
        store
            .lock()
            .unwrap()
            .add_drawing(&crate::drawing_store::NewDrawing {
                root_id: 1,
                rel_path: "route.xml",
                size_bytes: size,
                content_hash: &hash,
                format: crate::drawing_store::DrawingFormat::LandXml,
                drawing: &read.drawing,
                crs_hint: None,
            })
            .unwrap();
        add_drawing(&store, old.path(), "plan.dxf", DXF);

        // A changed LandXML file refuses the relink, even though the DXF matches.
        let new = Scratch::new("rl-new");
        fs::copy(old.path().join("plan.dxf"), new.path().join("plan.dxf")).unwrap();
        fs::write(new.path().join("route.xml"), xml.replace("1 1", "2 2")).unwrap();
        assert!(!relink(&store, 1, new.path()).unwrap().applied);

        fs::write(new.path().join("route.xml"), xml).unwrap();
        let r = relink(&store, 1, new.path()).unwrap();
        assert!(r.applied && r.matched == 2);
    }
}
