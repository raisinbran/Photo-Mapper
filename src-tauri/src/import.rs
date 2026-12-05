//! Imports photo files the user picked in the native dialog. Originals are only read, never
//! written, moved or copied. Each file gets one truthful outcome; finished batches stay committed
//! when the user cancels, and nothing half-read is committed.

use crate::catalog::{CatalogCounts, NewPhoto};
use crate::db::Store;
use crate::decode::{self, DecodeError};
use crate::metadata;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read};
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
    /// JPEG or PNG whose pixel dimensions are beyond what the app will decode.
    ImageTooLarge,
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

/// Modification time in ns since the Unix epoch, where the filesystem reports one.
pub fn mtime_ns(meta: &std::fs::Metadata) -> Option<i64> {
    let since = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    i64::try_from(since.as_nanos()).ok()
}

/// Reads the file once, within the size limit, so the hash, the metadata and the decode check
/// all describe the same bytes even if the file changes meanwhile. The image must decode as JPEG
/// or PNG; bad metadata alone is kept as absent or invalid.
fn read_photo(file: &Located) -> Result<NewPhoto, Reason> {
    let f = File::open(&file.path).map_err(|_| Reason::Unreadable)?;
    let mtime = f.metadata().ok().as_ref().and_then(mtime_ns);
    let mut bytes = Vec::new();
    f.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Reason::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Reason::TooLarge);
    }
    let (content_hash, size_bytes) =
        metadata::content_hash(bytes.as_slice()).map_err(|_| Reason::Unreadable)?;
    let meta = metadata::extract(&mut Cursor::new(&bytes)).map_err(|_| Reason::Unreadable)?;
    match decode::decode(&bytes) {
        Ok(_) => {}
        Err(DecodeError::TooLarge) => return Err(Reason::ImageTooLarge),
        Err(_) => return Err(Reason::NotAnImage),
    }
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
        mtime_ns: mtime,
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
            None => match store.find_by_hash(&p.photo.content_hash) {
                Ok(owner) => owner,
                Err(_) => {
                    // Without the lookup, a duplicate cannot be ruled out: do not add it.
                    report.problem(p.photo.rel_path, Reason::Database);
                    continue;
                }
            },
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

/// The original for a stored root and relative path, only if it still resolves (after links) to
/// a regular file inside that root. A link that now points outside the root counts as missing.
pub fn resolve_original(root: &str, rel: &str) -> Option<PathBuf> {
    crate::catalog::check_rel_path(rel).ok()?;
    let real_root = std::fs::canonicalize(root).ok()?;
    let real = std::fs::canonicalize(original_path(root, rel)).ok()?;
    (real.starts_with(&real_root) && real.is_file()).then_some(real)
}

/// Whether `path` holds exactly the imported bytes. Reads at most the recorded size plus one byte.
fn same_content(path: &Path, size: i64, hash: &str) -> bool {
    let Ok(f) = File::open(path) else {
        return false;
    };
    let limit = u64::try_from(size).unwrap_or(0) + 1;
    metadata::content_hash(f.take(limit))
        .is_ok_and(|(h, n)| i64::try_from(n) == Ok(size) && h == hash)
}

/// Re-checks every original. One still present with its recorded size and modification time is
/// trusted without re-reading; one that changed, came back, or has no recorded time is re-hashed
/// and marked present only if its content matches. A link escaping the root, a different size or
/// different content is marked missing. Never deletes anything or touches the files.
pub fn check_files(store: &Mutex<Store>) -> crate::db::Result<CatalogCounts> {
    let files = store
        .lock()
        .map_err(|_| crate::db::StoreError::Poisoned)?
        .photo_files()?;
    let states: Vec<(i64, bool, Option<i64>)> = files
        .iter()
        .map(|f| {
            let Some(path) = resolve_original(&f.root, &f.rel_path) else {
                return (f.id, false, None);
            };
            let Ok(meta) = std::fs::metadata(&path) else {
                return (f.id, false, None);
            };
            if i64::try_from(meta.len()) != Ok(f.size_bytes) {
                return (f.id, false, None);
            }
            let mtime = mtime_ns(&meta);
            if f.present && mtime.is_some() && mtime == f.mtime_ns {
                return (f.id, true, None);
            }
            let ok = same_content(&path, f.size_bytes, &f.content_hash);
            (f.id, ok, if ok { mtime } else { None })
        })
        .collect();
    let mut store = store.lock().map_err(|_| crate::db::StoreError::Poisoned)?;
    store.set_file_states(&states)?;
    store.catalog_counts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::fixtures::{jpeg, real_jpeg, Spec};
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
            .map(|i| write(src.path(), &format!("p{i}.jpg"), &real_jpeg(&photo_spec(i))))
            .collect();
        let no_gps = Spec {
            make: Some("Synthetic"),
            size: (10, 10),
            ..Spec::default()
        };
        files.push(write(src.path(), "NOGPS.JPEG", &real_jpeg(&no_gps)));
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
            write(src.path(), "a:b.jpg", &real_jpeg(&photo_spec(1))),
            write(src.path(), "ok.jpg", &real_jpeg(&photo_spec(2))),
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
            write(src.path(), "a.jpg", &real_jpeg(&photo_spec(1))),
            write(src.path(), "b.jpg", &real_jpeg(&photo_spec(2))),
        ];
        let original = std::fs::read(&files[0]).unwrap();
        assert_eq!(import(&s, &files).added, 2);
        write(src.path(), "b.jpg", &real_jpeg(&photo_spec(3)));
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
        let bytes = real_jpeg(&photo_spec(1));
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
            .map(|i| write(src.path(), &format!("p{i}.jpg"), &real_jpeg(&photo_spec(i))))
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
        let real = write(src.path(), "real.jpg", &real_jpeg(&photo_spec(1)));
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
        let a = write(src.path(), "a.jpg", &real_jpeg(&photo_spec(1)));
        let b = write(src.path(), "b.jpg", &real_jpeg(&photo_spec(2)));
        import(&s, &[a.clone(), b.clone()]);
        std::fs::remove_file(&a).unwrap();
        write(src.path(), "b.jpg", b"a different, shorter file");
        let counts = check_files(&s).unwrap();
        assert_eq!((counts.total, counts.missing), (2, 2));
        // Restoring the original brings it back.
        write(src.path(), "a.jpg", &real_jpeg(&photo_spec(1)));
        assert_eq!(check_files(&s).unwrap().missing, 1);
    }

    #[test]
    fn only_files_that_really_decode_are_imported() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let good = real_jpeg(&photo_spec(1));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(30, 20))
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let files = [
            // A real PNG with a .jpg name is accepted by content.
            write(src.path(), "png-named.jpg", &png),
            // Header and EXIF but no pixels.
            write(src.path(), "header-only.jpg", &jpeg(&photo_spec(2))),
            // A real JPEG cut in half.
            write(src.path(), "truncated.jpg", &good[..good.len() / 2]),
            // A GIF header renamed .jpg: its dimensions are readable, its format is not supported.
            write(
                src.path(),
                "gif.jpg",
                b"GIF89a\x28\x00\x1e\x00\x00\x00\x00;",
            ),
        ];
        let r = import(&s, &files);
        assert_eq!((r.added, r.failed), (1, 3));
        assert!(
            r.problems.iter().all(|p| p.reason == Reason::NotAnImage),
            "{:?}",
            r.problems
        );
    }

    #[test]
    fn a_failed_duplicate_lookup_is_a_database_error_not_a_new_photo() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let file = write(src.path(), "a.jpg", &real_jpeg(&photo_spec(1)));
        s.lock()
            .unwrap()
            .conn()
            .execute_batch("ALTER TABLE photo RENAME TO photo_gone")
            .unwrap();
        let r = import(&s, &[file]);
        assert_eq!((r.added, r.failed), (0, 1));
        assert_eq!(r.problems[0].reason, Reason::Database);
    }

    #[test]
    fn a_same_size_replacement_or_returning_file_is_verified_by_content() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let original = real_jpeg(&photo_spec(1));
        let a = write(src.path(), "a.jpg", &original);
        import(&s, std::slice::from_ref(&a));
        assert_eq!(check_files(&s).unwrap().missing, 0);

        // Same length, different bytes, and a different modification time.
        let mut other = original.clone();
        let last = other.len() - 3;
        other[last] ^= 0x55;
        std::fs::write(&a, &other).unwrap();
        let f = File::options().write(true).open(&a).unwrap();
        f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(check_files(&s).unwrap().missing, 1);

        // Gone, then back with the right bytes: present again only after re-hashing.
        std::fs::remove_file(&a).unwrap();
        assert_eq!(check_files(&s).unwrap().missing, 1);
        write(src.path(), "a.jpg", &original);
        assert_eq!(check_files(&s).unwrap().missing, 0);
    }

    #[cfg(unix)]
    #[test]
    fn an_original_replaced_by_a_link_outside_its_folder_is_missing() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let outside = Scratch::new("import-outside");
        let s = store(&lib);
        let bytes = real_jpeg(&photo_spec(1));
        let a = write(src.path(), "a.jpg", &bytes);
        import(&s, std::slice::from_ref(&a));
        // Identical bytes elsewhere, linked in place of the original.
        let elsewhere = write(outside.path(), "a.jpg", &bytes);
        std::fs::remove_file(&a).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &a).unwrap();
        assert_eq!(check_files(&s).unwrap().missing, 1);
        assert_eq!(
            resolve_original(src.path().to_str().unwrap(), "a.jpg"),
            None
        );
        assert_eq!(
            resolve_original(src.path().to_str().unwrap(), "../x.jpg"),
            None
        );
    }

    #[test]
    fn original_path_uses_native_separators() {
        let p = original_path("root", "a/b.jpg");
        assert_eq!(p, Path::new("root").join("a").join("b.jpg"));
    }
}
