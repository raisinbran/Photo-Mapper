//! Imports photo files the user picked in the native dialog. Originals are only read, never
//! written, moved or copied. Each file gets one truthful outcome; finished batches stay committed
//! when the user cancels, and nothing half-read is committed.

use crate::catalog::{CatalogCounts, NewPhoto};
use crate::db::Store;
use crate::metadata;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// The JPEG and PNG baseline from issue #10; other types are reported, not guessed at.
pub const EXTENSIONS: &[&str] = &["jpg", "jpeg", "png"];
/// Larger files are skipped: no supported photo is this big, and hashing one would stall import.
pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
/// Files committed per transaction.
const BATCH: usize = 50;
/// Problems listed by name in the summary; the rest are only counted.
const MAX_PROBLEMS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    NotAFile,
    UnsupportedType,
    UnsupportedName,
    TooLarge,
    Unreadable,
    NotAnImage,
    /// The same bytes are already in the library under another file.
    Duplicate,
    Database,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    /// The file name only; folders stay on the native side.
    pub name: String,
    pub reason: Reason,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub selected: usize,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub duplicates: usize,
    pub failed: usize,
    pub cancelled: bool,
    pub problems: Vec<Problem>,
    pub counts: CatalogCounts,
}

impl Report {
    fn problem(&mut self, name: String, reason: Reason) {
        if reason == Reason::Duplicate {
            self.duplicates += 1;
        } else {
            self.failed += 1;
        }
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(Problem { name, reason });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// A picked file resolved to its real folder and name.
#[derive(Debug, PartialEq)]
struct Located {
    path: PathBuf,
    root: String,
    root_label: String,
    name: String,
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "(unnamed)".into())
}

/// Resolves links so the stored root is the folder that really holds the file, then applies the
/// type, name and size rules. Only regular files pass.
fn locate(picked: &Path) -> Result<Located, Reason> {
    let path = std::fs::canonicalize(picked).map_err(|_| Reason::Unreadable)?;
    let meta = std::fs::metadata(&path).map_err(|_| Reason::Unreadable)?;
    if !meta.is_file() {
        return Err(Reason::NotAFile);
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(Reason::UnsupportedName)?
        .to_string();
    // The catalog's portable path rule, checked per file so one odd name cannot fail a batch.
    crate::catalog::check_rel_path(&name).map_err(|_| Reason::UnsupportedName)?;
    let ext = Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !ext.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
        return Err(Reason::UnsupportedType);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(Reason::TooLarge);
    }
    let dir = path.parent().ok_or(Reason::NotAFile)?;
    let root = dir.to_str().ok_or(Reason::UnsupportedName)?.to_string();
    let root_label = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.clone());
    Ok(Located {
        path,
        root,
        root_label,
        name,
    })
}

/// Hashes the whole file, then reads its header and EXIF. A file without a readable JPEG or PNG
/// header is refused, but bad metadata alone is kept as absent or invalid.
fn read_photo(file: &Located) -> Result<NewPhoto, Reason> {
    let mut f = BufReader::new(File::open(&file.path).map_err(|_| Reason::Unreadable)?);
    let (content_hash, size_bytes) =
        metadata::content_hash(&mut f).map_err(|_| Reason::Unreadable)?;
    f.seek(SeekFrom::Start(0)).map_err(|_| Reason::Unreadable)?;
    let meta = metadata::extract(&mut f).map_err(|_| Reason::Unreadable)?;
    if meta.width.is_none() || meta.height.is_none() {
        return Err(Reason::NotAnImage);
    }
    Ok(NewPhoto {
        rel_path: file.name.clone(),
        size_bytes,
        content_hash,
        gps: meta.gps(),
        captured: meta.captured,
        make: meta.make,
        model: meta.model,
        orientation: meta.orientation,
        width: meta.width,
        height: meta.height,
    })
}

struct Pending {
    root: String,
    root_label: String,
    photo: NewPhoto,
}

/// Commits one batch. Content already catalogued under another file, or seen twice in this
/// import, is reported as a duplicate and not added again.
fn commit(store: &Mutex<Store>, pending: &mut Vec<Pending>, report: &mut Report) {
    if pending.is_empty() {
        return;
    }
    let Ok(mut store) = store.lock() else {
        for p in pending.drain(..) {
            report.problem(p.photo.rel_path, Reason::Database);
        }
        return;
    };
    let mut groups: HashMap<i64, Vec<NewPhoto>> = HashMap::new();
    let mut claimed: HashMap<String, (i64, String)> = HashMap::new();
    for p in pending.drain(..) {
        let root_id = match store.add_root(&p.root_label, &p.root) {
            Ok(id) => id,
            Err(_) => {
                report.problem(p.photo.rel_path, Reason::Database);
                continue;
            }
        };
        let here = (root_id, p.photo.rel_path.clone());
        let owner = match claimed.get(&p.photo.content_hash) {
            Some(owner) => Some(owner.clone()),
            None => store.find_by_hash(&p.photo.content_hash).ok().flatten(),
        };
        if owner.as_ref().is_some_and(|o| *o != here) {
            report.problem(p.photo.rel_path, Reason::Duplicate);
            continue;
        }
        claimed.insert(p.photo.content_hash.clone(), here);
        groups.entry(root_id).or_default().push(p.photo);
    }
    for (root_id, photos) in groups {
        match store.import_batch(root_id, &photos) {
            Ok(s) => {
                report.added += s.added;
                report.updated += s.updated;
                report.unchanged += s.unchanged;
            }
            Err(_) => {
                for p in photos {
                    report.problem(p.rel_path, Reason::Database);
                }
            }
        }
    }
}

/// Imports `files` in order. Checks `cancel` before each file; on cancel the files already read
/// are committed and the rest are left untouched. The store is locked only while committing.
pub fn run(
    store: &Mutex<Store>,
    files: &[PathBuf],
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Report {
    let mut report = Report {
        selected: files.len(),
        ..Report::default()
    };
    let mut pending = Vec::new();
    for (i, picked) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        match locate(picked).and_then(|f| read_photo(&f).map(|p| (f, p))) {
            Ok((f, photo)) => pending.push(Pending {
                root: f.root,
                root_label: f.root_label,
                photo,
            }),
            Err(reason) => report.problem(display_name(picked), reason),
        }
        if pending.len() >= BATCH {
            commit(store, &mut pending, &mut report);
        }
        progress(Progress {
            done: i + 1,
            total: files.len(),
        });
    }
    commit(store, &mut pending, &mut report);
    if let Ok(store) = store.lock() {
        report.counts = store.catalog_counts().unwrap_or_default();
    }
    report
}

/// Rebuilds a stored root plus '/'-separated relative path with native separators. Pushing each
/// segment keeps Windows verbatim (`\\?\`) roots valid, where a '/' would not be translated.
pub fn original_path(root: &str, rel: &str) -> PathBuf {
    let mut path = PathBuf::from(root);
    for seg in rel.split('/') {
        path.push(seg);
    }
    path
}

/// Marks each photo present only when its original still exists with the recorded size, so a
/// different file that took the same name is not silently trusted. Never deletes anything.
pub fn check_files(store: &Mutex<Store>) -> crate::db::Result<CatalogCounts> {
    let files = store
        .lock()
        .map_err(|_| crate::db::StoreError::Poisoned)?
        .photo_files()?;
    let states: Vec<(i64, bool)> = files
        .iter()
        .map(|f| {
            let present = std::fs::metadata(original_path(&f.root, &f.rel_path))
                .is_ok_and(|m| m.is_file() && i64::try_from(m.len()) == Ok(f.size_bytes));
            (f.id, present)
        })
        .collect();
    let mut store = store.lock().map_err(|_| crate::db::StoreError::Poisoned)?;
    store.set_file_states(&states)?;
    store.catalog_counts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::fixtures::{jpeg, Spec};
    use crate::test_support::Scratch;

    fn store(dir: &Scratch) -> Mutex<Store> {
        Mutex::new(Store::open(&dir.path().join("library.sqlite3")).unwrap())
    }

    fn photo_spec(seed: u16) -> Spec {
        Spec {
            datetime_original: Some("2024:05:06 07:08:09"),
            lat: Some(([(10, 1), (0, 1), (0, 1)], "N")),
            lon: Some(([(20, 1), (0, 1), (0, 1)], "E")),
            size: (64 + seed, 48),
            ..Spec::default()
        }
    }

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn import(store: &Mutex<Store>, files: &[PathBuf]) -> Report {
        run(store, files, &AtomicBool::new(false), |_| {})
    }

    #[test]
    fn imports_photos_and_reports_every_file() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let mut files: Vec<PathBuf> = (0..3)
            .map(|i| write(src.path(), &format!("p{i}.jpg"), &jpeg(&photo_spec(i))))
            .collect();
        let no_gps = Spec {
            make: Some("Synthetic"),
            size: (10, 10),
            ..Spec::default()
        };
        files.push(write(src.path(), "NOGPS.JPEG", &jpeg(&no_gps)));
        files.push(write(src.path(), "notes.txt", b"hello"));
        files.push(write(src.path(), "fake.jpg", b"not really a jpeg"));
        files.push(src.path().join("vanished.jpg"));
        std::fs::create_dir(src.path().join("folder.jpg")).unwrap();
        files.push(src.path().join("folder.jpg"));

        let mut seen = Vec::new();
        let r = run(&s, &files, &AtomicBool::new(false), |p| seen.push(p));
        assert_eq!((r.selected, r.added, r.failed, r.duplicates), (8, 4, 4, 0));
        assert!(!r.cancelled);
        let reasons: Vec<_> = r
            .problems
            .iter()
            .map(|p| (p.name.as_str(), p.reason))
            .collect();
        assert_eq!(
            reasons,
            [
                ("notes.txt", Reason::UnsupportedType),
                ("fake.jpg", Reason::NotAnImage),
                ("vanished.jpg", Reason::Unreadable),
                ("folder.jpg", Reason::NotAFile),
            ]
        );
        assert_eq!(seen.last(), Some(&Progress { done: 8, total: 8 }));
        assert_eq!(
            (r.counts.total, r.counts.located, r.counts.absent),
            (4, 3, 1)
        );
    }

    /// Legal on macOS and Linux, but not portable to a Windows copy of the library.
    #[cfg(unix)]
    #[test]
    fn a_name_with_a_colon_is_refused_alone() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let files = [
            write(src.path(), "a:b.jpg", &jpeg(&photo_spec(1))),
            write(src.path(), "ok.jpg", &jpeg(&photo_spec(2))),
        ];
        let r = import(&s, &files);
        assert_eq!((r.added, r.failed), (1, 1));
        assert_eq!(r.problems[0].reason, Reason::UnsupportedName);
    }

    #[test]
    fn reimport_is_unchanged_and_an_edited_file_is_updated() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let files = vec![
            write(src.path(), "a.jpg", &jpeg(&photo_spec(1))),
            write(src.path(), "b.jpg", &jpeg(&photo_spec(2))),
        ];
        let original = std::fs::read(&files[0]).unwrap();
        assert_eq!(import(&s, &files).added, 2);
        write(src.path(), "b.jpg", &jpeg(&photo_spec(3)));
        let r = import(&s, &files);
        assert_eq!((r.added, r.updated, r.unchanged), (0, 1, 1));
        assert_eq!(r.counts.total, 2);
        assert_eq!(
            std::fs::read(&files[0]).unwrap(),
            original,
            "originals are never written"
        );
    }

    #[test]
    fn identical_bytes_are_one_photo() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let other = Scratch::new("import-src2");
        let s = store(&lib);
        let bytes = jpeg(&photo_spec(1));
        let first = write(src.path(), "a.jpg", &bytes);
        let copy = write(src.path(), "a copy.jpg", &bytes);
        let r = import(&s, &[first, copy]);
        assert_eq!((r.added, r.duplicates), (1, 1));
        assert_eq!(r.problems[0].name, "a copy.jpg");
        // In a later import from another folder, too.
        let r = import(&s, &[write(other.path(), "again.jpg", &bytes)]);
        assert_eq!((r.added, r.duplicates, r.counts.total), (0, 1, 1));
    }

    #[test]
    fn cancel_keeps_finished_files_and_stops() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let files: Vec<PathBuf> = (0..120)
            .map(|i| write(src.path(), &format!("p{i}.jpg"), &jpeg(&photo_spec(i))))
            .collect();
        let cancel = AtomicBool::new(false);
        let r = run(&s, &files, &cancel, |p| {
            if p.done == 70 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert!(r.cancelled);
        assert_eq!((r.added, r.counts.total), (70, 70));
        // Importing again finishes the rest without duplicating the first 70.
        let r = import(&s, &files);
        assert_eq!((r.added, r.unchanged, r.counts.total), (50, 70, 120));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_is_stored_under_its_real_folder() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let links = Scratch::new("import-links");
        let s = store(&lib);
        let real = write(src.path(), "real.jpg", &jpeg(&photo_spec(1)));
        let link = links.path().join("link.jpg");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(import(&s, &[link]).added, 1);
        let files = s.lock().unwrap().photo_files().unwrap();
        let real_dir = std::fs::canonicalize(src.path()).unwrap();
        assert_eq!(files[0].root, real_dir.to_str().unwrap());
        assert_eq!(files[0].rel_path, "real.jpg");
    }

    #[test]
    fn missing_and_replaced_originals_are_marked_not_deleted() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let a = write(src.path(), "a.jpg", &jpeg(&photo_spec(1)));
        let b = write(src.path(), "b.jpg", &jpeg(&photo_spec(2)));
        import(&s, &[a.clone(), b.clone()]);
        std::fs::remove_file(&a).unwrap();
        write(src.path(), "b.jpg", b"a different, shorter file");
        let counts = check_files(&s).unwrap();
        assert_eq!((counts.total, counts.missing), (2, 2));
        // Restoring the original brings it back.
        write(src.path(), "a.jpg", &jpeg(&photo_spec(1)));
        assert_eq!(check_files(&s).unwrap().missing, 1);
    }

    #[test]
    fn original_path_uses_native_separators() {
        let p = original_path("root", "a/b.jpg");
        assert_eq!(p, Path::new("root").join("a").join("b.jpg"));
    }
}
