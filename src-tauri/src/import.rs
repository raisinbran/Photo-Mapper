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

/// A fingerprint of what the filesystem reports about an open file, used to skip re-hashing an
/// original that has not been touched. It combines the size and modification time with the
/// change time, which ordinary copy and restore tools do not set back (Unix ctime and inode;
/// Windows ChangeTime), so a timestamp-preserving copy over the original still changes it. It is
/// a fast check, not proof of identity: previews re-verify the content hash before reading.
pub fn file_stamp(file: &File) -> Option<i64> {
    use sha2::{Digest, Sha256};
    let meta = file.metadata().ok()?;
    let since = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    let mut h = Sha256::new();
    h.update(meta.len().to_le_bytes());
    h.update(since.as_nanos().to_le_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        h.update(meta.ctime().to_le_bytes());
        h.update(meta.ctime_nsec().to_le_bytes());
        h.update(meta.dev().to_le_bytes());
        h.update(meta.ino().to_le_bytes());
    }
    #[cfg(windows)]
    h.update(windows_change_time(file)?.to_le_bytes());
    let digest = h.finalize();
    Some(i64::from_le_bytes(digest[..8].try_into().ok()?))
}

/// The file's NTFS change time (updated on any write or attribute change), via
/// GetFileInformationByHandleEx, which stable std does not expose.
#[cfg(windows)]
pub(crate) fn windows_change_time(file: &File) -> Option<i64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileBasicInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO,
    };
    let mut info = FILE_BASIC_INFO::default();
    // SAFETY: the handle is a live file handle borrowed from `file` for the call, and the buffer
    // is a FILE_BASIC_INFO of exactly the size passed, as FileBasicInfo requires.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            (&raw mut info).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    (ok != 0).then_some(info.ChangeTime)
}

/// Reads the file once, within the size limit, so the hash, the metadata and the decode check
/// all describe the same bytes even if the file changes meanwhile. The image must decode as JPEG
/// or PNG; bad metadata alone is kept as absent or invalid.
fn read_photo(file: &Located, previews: &Path) -> Result<NewPhoto, Reason> {
    let f = File::open(&file.path).map_err(|_| Reason::Unreadable)?;
    let stamp = file_stamp(&f);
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
    let image = match decode::decode(&bytes) {
        Ok(image) => image,
        Err(DecodeError::TooLarge) => return Err(Reason::ImageTooLarge),
        Err(_) => return Err(Reason::NotAnImage),
    };
    if meta.width.is_none() || meta.height.is_none() {
        return Err(Reason::NotAnImage);
    }
    crate::thumbs::store_preview(previews, &content_hash, &image, meta.orientation);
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
        stamp,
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
    previews: &Path,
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
        match locate(picked).and_then(|f| read_photo(&f, previews).map(|p| (f, p))) {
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
/// a regular file inside that root. Roots are stored already resolved at import, so a root that
/// no longer resolves to itself (its folder was replaced by a link) is refused rather than
/// followed, and a file link that now points outside the root counts as missing.
pub fn resolve_original(root: &str, rel: &str) -> Option<PathBuf> {
    crate::catalog::check_rel_path(rel).ok()?;
    let real_root = std::fs::canonicalize(root).ok()?;
    if real_root != Path::new(root) {
        return None;
    }
    let real = std::fs::canonicalize(original_path(root, rel)).ok()?;
    (real.starts_with(&real_root) && real.is_file()).then_some(real)
}

/// Whether `path` holds exactly the imported bytes, and the stamp of those very bytes.
///
/// The file is opened once. Its stamp is taken from that handle before and after hashing, and a
/// change in between means the bytes may not be the ones hashed, so nothing is verified. A file
/// replaced by another through its path after the open is not followed: the handle still reads
/// the original, whose stamp is the one returned. `None` means not verified; `Some(stamp)` means
/// verified, with `stamp` itself `None` where the platform gives none. Reads at most the recorded
/// size plus one byte.
pub(crate) fn verified_stamp(path: &Path, size: i64, hash: &str) -> Option<Option<i64>> {
    let download = std::fs::metadata(path).is_ok_and(|m| online_only(&m));
    verified_stamp_retrying(path, size, hash, download, || {})
}

/// Reading an online-only file downloads it, which changes its change time part-way through the
/// read, so such a file gets one more try now that it is here. Any other change still fails.
fn verified_stamp_retrying(
    path: &Path,
    size: i64,
    hash: &str,
    download: bool,
    mut after_hash: impl FnMut(),
) -> Option<Option<i64>> {
    let mut attempt = || verified_stamp_with(path, size, hash, || {}, &mut after_hash);
    attempt().or_else(|| if download { attempt() } else { None })
}

fn verified_stamp_with(
    path: &Path,
    size: i64,
    hash: &str,
    after_open: impl FnOnce(),
    after_hash: impl FnOnce(),
) -> Option<Option<i64>> {
    let f = File::open(path).ok()?;
    let before = file_stamp(&f);
    after_open();
    let limit = u64::try_from(size).unwrap_or(0) + 1;
    let (h, n) = metadata::content_hash((&f).take(limit)).ok()?;
    after_hash();
    if i64::try_from(n) != Ok(size) || h != hash {
        return None;
    }
    let after = file_stamp(&f);
    (before == after).then_some(after)
}

/// Re-checks every original. One still present with an unchanged size and `file_stamp` is
/// trusted without re-reading; one that changed, came back, or has no recorded stamp is
/// re-hashed and marked present only if its content matches. A link escaping the root, a different size or
/// different content is marked missing. An online-only file of the right size is not read and
/// keeps its last state. Never deletes anything or touches the files.
pub fn check_files(store: &Mutex<Store>) -> crate::db::Result<CatalogCounts> {
    check_files_with(store, online_only)
}

/// Whether reading the file would download it first (OneDrive, iCloud Drive and the like).
fn online_only(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // OFFLINE, RECALL_ON_OPEN and RECALL_ON_DATA_ACCESS.
        meta.file_attributes() & (0x1000 | 0x4_0000 | 0x40_0000) != 0
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        // SF_DATALESS.
        meta.st_flags() & 0x4000_0000 != 0
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = meta;
        false
    }
}

fn check_files_with(
    store: &Mutex<Store>,
    online_only: impl Fn(&std::fs::Metadata) -> bool,
) -> crate::db::Result<CatalogCounts> {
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
            // Not opened, so nothing is downloaded: the last answer stands until the file is
            // here. Reads that use its bytes still check them.
            if online_only(&meta) {
                return (f.id, f.present, f.stamp);
            }
            // A still-present file whose cheap stamp is unchanged is trusted without re-reading.
            let current = File::open(&path).ok().as_ref().and_then(file_stamp);
            if f.present && current.is_some() && current == f.stamp {
                return (f.id, true, None);
            }
            match verified_stamp(&path, f.size_bytes, &f.content_hash) {
                Some(stamp) => (f.id, true, stamp),
                None => (f.id, false, None),
            }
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
        let cache = Scratch::new("import-previews");
        run(store, files, &AtomicBool::new(false), cache.path(), |_| {})
    }

    #[test]
    fn imported_photos_survive_a_restart_and_a_second_open_of_the_same_library() {
        let lib = Scratch::new("persist-lib");
        let src = Scratch::new("persist-src");
        let files: Vec<PathBuf> = (0..3)
            .map(|i| write(src.path(), &format!("p{i}.jpg"), &real_jpeg(&photo_spec(i))))
            .collect();
        let path = lib.path().join("library.sqlite3");
        let first = store(&lib);
        let r = import(&first, &files);
        assert_eq!((r.added, r.counts.total, r.counts.located), (3, 3, 3));

        // A second app instance opening the same profile while the first still runs (a quit that
        // did not end the process) sees the committed photos, and the data is intact after both exit.
        let second = Store::open(&path).unwrap();
        assert_eq!(second.catalog_counts().unwrap().total, 3);
        drop(second);
        drop(first);

        let reopened = Store::open(&path).unwrap();
        let c = reopened.catalog_counts().unwrap();
        assert_eq!((c.total, c.located), (3, 3));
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
        let r = run(
            &s,
            &files,
            &AtomicBool::new(false),
            &src.path().join("previews"),
            |p| seen.push(p),
        );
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
        let r = run(&s, &files, &cancel, &src.path().join("previews"), |p| {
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
            // Cut off just before the end marker: EXIF and nearly all pixels intact.
            write(src.path(), "cut-tail.jpg", &good[..good.len() - 2]),
            // A GIF header renamed .jpg: its dimensions are readable, its format is not supported.
            write(
                src.path(),
                "gif.jpg",
                b"GIF89a\x28\x00\x1e\x00\x00\x00\x00;",
            ),
        ];
        let r = import(&s, &files);
        assert_eq!((r.added, r.failed), (1, 4));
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

    #[test]
    fn a_same_size_replacement_that_keeps_the_modification_time_is_still_caught() {
        let lib = Scratch::new("import-lib");
        let src = Scratch::new("import-src");
        let s = store(&lib);
        let original = real_jpeg(&photo_spec(1));
        let a = write(src.path(), "a.jpg", &original);
        import(&s, std::slice::from_ref(&a));
        assert_eq!(check_files(&s).unwrap().missing, 0);
        let kept = std::fs::metadata(&a).unwrap().modified().unwrap();

        // What a timestamp-preserving copy does: new bytes of the same length, old mtime.
        let mut other = original.clone();
        let last = other.len() - 3;
        other[last] ^= 0x55;
        std::fs::write(&a, &other).unwrap();
        File::options()
            .write(true)
            .open(&a)
            .unwrap()
            .set_modified(kept)
            .unwrap();
        assert_eq!(std::fs::metadata(&a).unwrap().modified().unwrap(), kept);
        assert_eq!(check_files(&s).unwrap().missing, 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_source_folder_replaced_by_a_link_is_refused() {
        let lib = Scratch::new("import-lib");
        let parent = Scratch::new("import-parent");
        let outside = Scratch::new("import-outside");
        let s = store(&lib);
        let bytes = real_jpeg(&photo_spec(1));
        let folder = parent.path().join("photos");
        std::fs::create_dir(&folder).unwrap();
        let a = write(&folder, "a.jpg", &bytes);
        import(&s, std::slice::from_ref(&a));
        assert_eq!(check_files(&s).unwrap().missing, 0);
        // The same bytes in another folder, and the source folder swapped for a link to it.
        write(outside.path(), "a.jpg", &bytes);
        std::fs::rename(&folder, parent.path().join("old")).unwrap();
        std::os::unix::fs::symlink(outside.path(), &folder).unwrap();
        assert_eq!(check_files(&s).unwrap().missing, 1);
        let root = s.lock().unwrap().photo_files().unwrap()[0].root.clone();
        assert_eq!(resolve_original(&root, "a.jpg"), None);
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

    #[test]
    fn a_file_replaced_after_it_was_opened_keeps_the_stamp_of_the_bytes_that_were_hashed() {
        let dir = Scratch::new("vs");
        let path = dir.path().join("a.jpg");
        let original = b"original bytes!!".to_vec();
        std::fs::write(&path, &original).unwrap();
        let (hash, size) = metadata::content_hash(&original[..]).unwrap();
        let size = i64::try_from(size).unwrap();
        let own = verified_stamp(&path, size, &hash).unwrap();
        assert!(own.is_some());
        // Same size, different bytes, put at the path after the open (a restore replacing it).
        let replaced = verified_stamp_with(
            &path,
            size,
            &hash,
            || {
                let other = dir.path().join("other");
                std::fs::write(&other, b"replacement!!!!!").unwrap();
                std::fs::rename(&other, dir.path().join("a.jpg")).unwrap();
            },
            || {},
        );
        // Whatever the platform does with the open handle, the replacement's stamp is never
        // recorded for the original's bytes. On Unix the rename changes the old file's change
        // time between the two stamps, so the result is "not verified".
        let now = File::open(&path).ok().as_ref().and_then(file_stamp);
        assert_ne!(now, own, "the file at the path is now the replacement");
        assert_ne!(replaced, Some(now));
        #[cfg(unix)]
        assert_eq!(replaced, None);
        assert_eq!(
            verified_stamp(&path, size, &hash),
            None,
            "and it does not verify"
        );
    }

    #[test]
    fn a_download_during_the_read_is_verified_on_a_second_try() {
        let dir = Scratch::new("stamp-download");
        let path = dir.path().join("a.jpg");
        std::fs::write(&path, b"original").unwrap();
        let (hash, size) = metadata::content_hash(&b"original"[..]).unwrap();
        // The first read sees the file's times change under it, as a download does.
        let run = |download: bool| {
            let mut reads = 0;
            let verified = verified_stamp_retrying(&path, size as i64, &hash, download, || {
                reads += 1;
                if reads == 1 {
                    let file = std::fs::File::options().write(true).open(&path).unwrap();
                    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
                    file.set_modified(later).unwrap();
                }
            });
            (verified.is_some(), reads)
        };
        assert_eq!(run(false), (false, 1));
        assert_eq!(run(true), (true, 2));
    }

    #[test]
    fn a_file_rewritten_in_place_while_it_was_hashed_is_not_verified() {
        let dir = Scratch::new("vs");
        let path = dir.path().join("a.jpg");
        let original = b"original bytes!!".to_vec();
        std::fs::write(&path, &original).unwrap();
        let (hash, size) = metadata::content_hash(&original[..]).unwrap();
        let size = i64::try_from(size).unwrap();
        let result = verified_stamp_with(
            &path,
            size,
            &hash,
            || {},
            || {
                std::thread::sleep(std::time::Duration::from_millis(20));
                std::fs::write(&path, b"replacement!!!!!").unwrap();
            },
        );
        assert_eq!(result, None);
    }

    #[test]
    fn import_saves_a_preview_that_outlives_the_original() {
        let lib = Scratch::new("preview-lib");
        let src = Scratch::new("preview-src");
        let s = store(&lib);
        let cache = lib.path().join("thumbs");
        let file = write(src.path(), "a.jpg", &real_jpeg(&photo_spec(0)));
        let report = run(
            &s,
            std::slice::from_ref(&file),
            &AtomicBool::new(false),
            &cache,
            |_| {},
        );
        assert_eq!(report.added, 1);
        std::fs::remove_file(&file).unwrap();
        let id = s.lock().unwrap().photo_files().unwrap()[0].id;
        assert!(!crate::thumbs::get(&s, &cache, id).unwrap().is_empty());
    }

    #[test]
    fn the_file_check_does_not_read_an_online_only_original() {
        let lib = Scratch::new("cloud-lib");
        let src = Scratch::new("cloud-src");
        let s = store(&lib);
        let bytes = real_jpeg(&photo_spec(0));
        let file = write(src.path(), "a.jpg", &bytes);
        assert_eq!(import(&s, std::slice::from_ref(&file)).added, 1);
        // Same size, other bytes: reading it would mark it missing.
        let mut other = bytes.clone();
        *other.last_mut().unwrap() ^= 1;
        std::fs::write(&file, &other).unwrap();
        assert_eq!(check_files_with(&s, |_| true).unwrap().missing, 0);
        assert_eq!(check_files_with(&s, |_| false).unwrap().missing, 1);
        // A missing one is not brought back without being read either.
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(check_files_with(&s, |_| true).unwrap().missing, 1);
        assert_eq!(check_files_with(&s, |_| false).unwrap().missing, 0);
    }
}
