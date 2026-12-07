//! Batch export: copies original files, unchanged, into a folder the person chose. Each file is
//! written under a temporary name, checked against the fingerprint recorded at import, and only
//! then given its final name, so a final name never holds partial or unverified bytes. An existing
//! file is never replaced.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// What to do when a file of the same name is already in the destination.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OnConflict {
    /// Leave the existing file alone and report this photo as skipped.
    Skip,
    /// Save under the next free "name (2).ext".
    Rename,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    /// The original, already resolved inside its approved root; `None` if it no longer resolves
    /// to a regular file there.
    pub source: Option<PathBuf>,
    /// The original file name; made safe for any supported OS before use.
    pub name: String,
    /// Hex SHA-256 recorded at import.
    pub hash: String,
    /// Byte length recorded at import; no more than this (plus one) is ever read.
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Copied,
    /// A file with this name was already there and the policy was to leave it.
    SkippedExists,
    /// The original is not readable (moved, deleted or permission denied).
    SourceUnavailable,
    /// The original no longer matches what was imported; nothing was written under its name.
    SourceChanged,
    /// The destination could not be written (full disk, no permission).
    WriteFailed,
    /// Export was cancelled before this file started.
    NotStarted,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileResult {
    pub id: i64,
    pub outcome: Outcome,
    /// The final file name in the destination, for copied files.
    pub saved_as: Option<String>,
    /// The copy is in place but its temporary file could not be removed from the folder.
    pub temp_left: bool,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub copied: usize,
    pub skipped: usize,
    pub failed: usize,
    pub not_started: usize,
    pub cancelled: bool,
    pub results: Vec<FileResult>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// Limits how often progress crosses to the window. The start (0 of N, which lets the window show
/// Cancel while the first file copies) and the end are always sent; events in between are sent at
/// most once per interval.
pub struct Throttle {
    every: std::time::Duration,
    last: Option<std::time::Instant>,
}

impl Throttle {
    pub fn new(every: std::time::Duration) -> Self {
        Throttle { every, last: None }
    }

    pub fn admit(&mut self, done: usize, total: usize, now: std::time::Instant) -> bool {
        let due = self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) >= self.every);
        if done == 0 || done == total || due {
            self.last = Some(now);
            true
        } else {
            false
        }
    }
}

/// Names Windows refuses for files, whatever the extension.
const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// A file name that is safe to create on Windows, macOS and Linux. Folders, control characters
/// and characters Windows forbids become "_"; the name is otherwise kept.
pub fn safe_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = last
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    while name.ends_with('.') || name.ends_with(' ') {
        name.pop();
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_lowercase();
    if name.is_empty() || RESERVED.contains(&stem.as_str()) {
        name.insert(0, '_');
    }
    if name.len() > 200 {
        let keep = (0..=200)
            .rev()
            .find(|i| name.is_char_boundary(*i))
            .unwrap_or(0);
        name.truncate(keep);
    }
    name
}

fn numbered(name: &str, n: u32) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{} ({n}){}", &name[..dot], &name[dot..]),
        _ => format!("{name} ({n})"),
    }
}

/// The export item for a catalogued photo. The original is resolved inside its approved root the
/// same way previews and the file check do, so a redirected root or a leaf link that now points
/// elsewhere resolves to nothing and is reported as unavailable.
pub fn item_for(f: &crate::catalog::PhotoFile) -> Item {
    Item {
        id: f.id,
        source: crate::import::resolve_original(&f.root, &f.rel_path),
        name: f
            .rel_path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string(),
        hash: f.content_hash.clone(),
        size: u64::try_from(f.size_bytes).unwrap_or(0),
    }
}

/// A temporary file this export created itself. It is removed on drop unless `keep` was called,
/// and only ever this exact path: a pre-existing file at a colliding name is never touched.
pub(crate) struct Temp {
    pub(crate) path: PathBuf,
    file: Option<File>,
    pub(crate) armed: bool,
}

impl Temp {
    pub(crate) fn create(dest: &Path) -> std::io::Result<Temp> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        Self::create_with(dest, |_| {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            format!(".pm-export-{}-{nanos}-{n}.part", std::process::id())
        })
    }

    /// Closes the open handle, keeping the (still owned) file, so another writer can fill it.
    pub(crate) fn release(&mut self) {
        self.file = None;
    }

    /// Tries names from `name_for(attempt)` until one can be created exclusively.
    fn create_with(dest: &Path, name_for: impl Fn(u32) -> String) -> std::io::Result<Temp> {
        for attempt in 0..100 {
            let path = dest.join(name_for(attempt));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    return Ok(Temp {
                        path,
                        file: Some(file),
                        armed: true,
                    })
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

enum Copy {
    Done(Temp),
    Source(Outcome),
    Write,
}

/// Copies `source` into a new temporary file, hashing the bytes read, and accepts only a copy
/// whose size and hash match the import. The source must be a regular file of the recorded size,
/// and at most one byte more than that is read from it.
fn copy_verified(source: &Path, dest: &Path, size: u64, expected: &str) -> Copy {
    let Ok(input) = File::open(source) else {
        return Copy::Source(Outcome::SourceUnavailable);
    };
    match input.metadata() {
        Ok(m) if m.is_file() => {
            if m.len() != size {
                return Copy::Source(Outcome::SourceChanged);
            }
        }
        _ => return Copy::Source(Outcome::SourceUnavailable),
    }
    let mut input = input.take(size + 1);
    let Ok(mut temp) = Temp::create(dest) else {
        return Copy::Write;
    };
    let Some(mut out) = temp.file.take() else {
        return Copy::Write;
    };
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return Copy::Source(Outcome::SourceUnavailable),
        };
        total += n as u64;
        hasher.update(&buf[..n]);
        if out.write_all(&buf[..n]).is_err() {
            return Copy::Write;
        }
    }
    let hex = hasher
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            use std::fmt::Write;
            let _ = write!(s, "{b:02x}");
            s
        });
    if total != size || hex != expected {
        return Copy::Source(Outcome::SourceChanged);
    }
    if out.sync_all().is_err() {
        return Copy::Write;
    }
    Copy::Done(temp)
}

pub(crate) fn hard_link(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to)
}

/// The message for a failed operation, plus a warning naming the temporary file (basename only)
/// when its removal could not be confirmed. `NotFound` counts as confirmed gone.
pub(crate) fn failure_message(
    temp: &mut Temp,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    message: String,
) -> String {
    temp.armed = false;
    let left = match remove(&temp.path) {
        Ok(()) => false,
        Err(e) => e.kind() != ErrorKind::NotFound,
    };
    if left {
        format!(
            "{message} A temporary file named {} may remain in the folder; it can hold the \
             same private data, so delete it.",
            temp.path.file_name().unwrap_or_default().to_string_lossy()
        )
    } else {
        message
    }
}

/// Gives the temporary file its final name without ever replacing anything: a hard link fails if
/// the name exists, so the check and the creation are one atomic step. A file system that cannot
/// make hard links is not exported to; there is no check-then-rename fallback, because another
/// program could create the name in between and the rename would replace it. Returns whether the
/// temporary name could also be removed.
pub(crate) fn place(
    temp: &Path,
    final_path: &Path,
    link: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<bool> {
    place_with(temp, final_path, link, |p| std::fs::remove_file(p))
}

/// `place` with the removal of the temporary name injectable, so a failed cleanup can be tested.
pub(crate) fn place_with(
    temp: &Path,
    final_path: &Path,
    link: impl Fn(&Path, &Path) -> std::io::Result<()>,
    remove: impl Fn(&Path) -> std::io::Result<()>,
) -> std::io::Result<bool> {
    link(temp, final_path)?;
    Ok(remove(temp).is_ok())
}

/// Copies every item into `dest`, which must already be a folder. `progress` gets (0, total)
/// before the first file and (done, total) after each file. Cancelling stops before the next file; files already copied stay.
pub fn run(
    items: &[Item],
    dest: &Path,
    policy: OnConflict,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
) -> Result<Report, String> {
    if !dest.is_dir() {
        return Err("The export folder does not exist.".into());
    }
    let mut report = Report::default();
    // Before the first file is touched, so a window can show the running state and Cancel while a
    // large first file is still copying.
    progress(0, items.len());
    for (i, item) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            for rest in &items[i..] {
                report.not_started += 1;
                report.results.push(FileResult {
                    id: rest.id,
                    outcome: Outcome::NotStarted,
                    saved_as: None,
                    temp_left: false,
                });
            }
            break;
        }
        let result = export_one(item, dest, policy);
        match result.outcome {
            Outcome::Copied => report.copied += 1,
            Outcome::SkippedExists => report.skipped += 1,
            _ => report.failed += 1,
        }
        report.results.push(result);
        progress(i + 1, items.len());
    }
    Ok(report)
}

fn export_one(item: &Item, dest: &Path, policy: OnConflict) -> FileResult {
    let fail = |outcome| FileResult {
        id: item.id,
        outcome,
        saved_as: None,
        temp_left: false,
    };
    let Some(source) = &item.source else {
        return fail(Outcome::SourceUnavailable);
    };
    let name = safe_name(&item.name);
    if policy == OnConflict::Skip && dest.join(&name).symlink_metadata().is_ok() {
        return fail(Outcome::SkippedExists);
    }
    let temp = match copy_verified(source, dest, item.size, &item.hash) {
        Copy::Done(temp) => temp,
        Copy::Source(outcome) => return fail(outcome),
        Copy::Write => return fail(Outcome::WriteFailed),
    };
    publish(item, dest, &name, policy, temp, hard_link)
}

/// Tries the final name (and, when renaming, the next free numbered ones) until one is created.
fn publish(
    item: &Item,
    dest: &Path,
    name: &str,
    policy: OnConflict,
    mut temp: Temp,
    link: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> FileResult {
    let fail = |outcome| FileResult {
        id: item.id,
        outcome,
        saved_as: None,
        temp_left: false,
    };
    let mut n = 1;
    loop {
        let candidate = if n == 1 {
            name.to_string()
        } else {
            numbered(name, n)
        };
        match place(&temp.path, &dest.join(&candidate), &link) {
            Ok(removed) => {
                // The copy is in place; the temporary name is only dropped if it was removed.
                temp.armed = false;
                return FileResult {
                    id: item.id,
                    outcome: Outcome::Copied,
                    saved_as: Some(candidate),
                    temp_left: !removed,
                };
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if policy == OnConflict::Skip || n >= 9999 {
                    return fail(Outcome::SkippedExists);
                }
                n += 1;
            }
            Err(_) => return fail(Outcome::WriteFailed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::content_hash;
    use crate::test_support::Scratch;

    fn item(id: i64, dir: &Path, name: &str, bytes: &[u8]) -> Item {
        let source = dir.join(format!("src-{id}"));
        std::fs::write(&source, bytes).unwrap();
        Item {
            id,
            source: Some(source),
            name: name.into(),
            hash: content_hash(bytes).unwrap().0,
            size: bytes.len() as u64,
        }
    }

    fn go(items: &[Item], dest: &Path, policy: OnConflict) -> Report {
        run(items, dest, policy, &AtomicBool::new(false), |_, _| {}).unwrap()
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn copies_bytes_exactly_and_leaves_no_temporary_files() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let bytes: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let a = item(1, src.path(), "a.jpg", &bytes);
        let r = go(std::slice::from_ref(&a), dst.path(), OnConflict::Skip);
        assert_eq!((r.copied, r.skipped, r.failed), (1, 0, 0));
        assert_eq!(r.results[0].saved_as.as_deref(), Some("a.jpg"));
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), bytes);
        assert_eq!(files_in(dst.path()), ["a.jpg"]);
        assert_eq!(std::fs::read(a.source.as_ref().unwrap()).unwrap(), bytes);
    }

    #[test]
    fn never_replaces_an_existing_file() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        std::fs::write(dst.path().join("a.jpg"), b"mine").unwrap();
        let a = item(1, src.path(), "a.jpg", b"new bytes");

        let r = go(std::slice::from_ref(&a), dst.path(), OnConflict::Skip);
        assert_eq!((r.copied, r.skipped), (0, 1));
        assert_eq!(r.results[0].outcome, Outcome::SkippedExists);
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"mine");

        let r = go(&[a.clone(), a], dst.path(), OnConflict::Rename);
        assert_eq!(r.copied, 2);
        assert_eq!(r.results[0].saved_as.as_deref(), Some("a (2).jpg"));
        assert_eq!(r.results[1].saved_as.as_deref(), Some("a (3).jpg"));
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"mine");
        assert_eq!(files_in(dst.path()), ["a (2).jpg", "a (3).jpg", "a.jpg"]);
    }

    #[test]
    fn a_changed_or_missing_original_writes_nothing() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let changed = item(1, src.path(), "c.jpg", b"original");
        std::fs::write(changed.source.as_ref().unwrap(), b"edited later").unwrap();
        let mut gone = item(2, src.path(), "g.jpg", b"x");
        gone.source = None;
        let r = go(&[changed, gone], dst.path(), OnConflict::Rename);
        assert_eq!(r.failed, 2);
        assert_eq!(r.results[0].outcome, Outcome::SourceChanged);
        assert_eq!(r.results[1].outcome, Outcome::SourceUnavailable);
        assert!(files_in(dst.path()).is_empty());
    }

    #[test]
    fn cancel_stops_before_the_next_file_and_keeps_finished_ones() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let items: Vec<Item> = (0..3)
            .map(|i| item(i, src.path(), &format!("p{i}.jpg"), &[i as u8; 10]))
            .collect();
        let cancel = AtomicBool::new(false);
        let r = run(&items, dst.path(), OnConflict::Skip, &cancel, |done, _| {
            if done == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        assert!(r.cancelled);
        assert_eq!((r.copied, r.not_started), (1, 2));
        assert_eq!(files_in(dst.path()), ["p0.jpg"]);
    }

    #[test]
    fn progress_starts_at_zero_before_the_first_file_is_copied() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let items: Vec<Item> = (0..2)
            .map(|i| item(i, src.path(), &format!("p{i}.jpg"), &[i as u8; 10]))
            .collect();
        let mut seen: Vec<(usize, usize, usize)> = Vec::new();
        run(
            &items,
            dst.path(),
            OnConflict::Skip,
            &AtomicBool::new(false),
            |d, t| {
                seen.push((d, t, files_in(dst.path()).len()));
            },
        )
        .unwrap();
        // (done, total, files in the folder at that moment)
        assert_eq!(seen, [(0, 2, 0), (1, 2, 1), (2, 2, 2)]);
    }

    #[test]
    fn the_throttle_always_forwards_the_start_and_end_and_limits_the_rest() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut t = Throttle::new(Duration::from_millis(100));
        // The start is forwarded even when it arrives right after the throttle was created.
        assert!(t.admit(0, 5, ms(0)));
        // Intermediate events inside the interval are dropped, then one is let through.
        assert!(!t.admit(1, 5, ms(10)));
        assert!(!t.admit(2, 5, ms(99)));
        assert!(t.admit(3, 5, ms(100)));
        assert!(!t.admit(4, 5, ms(150)));
        // The final event is always forwarded.
        assert!(t.admit(5, 5, ms(151)));
        // A start that follows another event inside the interval is still forwarded.
        let mut t = Throttle::new(Duration::from_millis(100));
        assert!(t.admit(1, 5, ms(0)));
        assert!(t.admit(0, 5, ms(1)));
    }

    #[test]
    fn missing_destination_is_an_error() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"x");
        let gone = dst.path().join("nope");
        assert!(run(
            &[a],
            &gone,
            OnConflict::Skip,
            &AtomicBool::new(false),
            |_, _| {}
        )
        .is_err());
    }

    #[test]
    fn a_name_taken_after_the_check_is_never_replaced_and_failure_is_safe() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        let source = a.source.clone().unwrap();
        let temp = copy_verified(&source, dst.path(), a.size, &a.hash);
        let Copy::Done(temp) = temp else {
            panic!("copy should verify")
        };
        // Another program creates the name after our "does it exist" check but before placement.
        std::fs::write(dst.path().join("a.jpg"), b"theirs").unwrap();
        let r = publish(&a, dst.path(), "a.jpg", OnConflict::Skip, temp, hard_link);
        assert_eq!(r.outcome, Outcome::SkippedExists);
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"theirs");
        assert_eq!(
            files_in(dst.path()),
            ["a.jpg"],
            "our temporary file is removed"
        );

        // A file system without hard links: fail, do not fall back to a replacing rename.
        let Copy::Done(temp) = copy_verified(&source, dst.path(), a.size, &a.hash) else {
            panic!("copy should verify")
        };
        let no_links = |_: &Path, _: &Path| Err(std::io::Error::from(ErrorKind::Unsupported));
        let r = publish(&a, dst.path(), "b.jpg", OnConflict::Rename, temp, no_links);
        assert_eq!(r.outcome, Outcome::WriteFailed);
        assert_eq!(files_in(dst.path()), ["a.jpg"]);
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"theirs");
    }

    #[test]
    fn cleanup_only_removes_files_this_export_created() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        // A file the person (or another program) keeps in the folder, on both failure paths.
        let sentinel = dst.path().join(".pm-export-sentinel.part");
        std::fs::write(&sentinel, b"keep me").unwrap();
        let mut gone = item(1, src.path(), "g.jpg", b"x");
        gone.source = Some(src.path().join("does-not-exist"));
        let changed = item(2, src.path(), "c.jpg", b"original");
        std::fs::write(changed.source.as_ref().unwrap(), b"edited").unwrap();
        let r = go(&[gone, changed], dst.path(), OnConflict::Rename);
        assert_eq!(r.failed, 2);
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"keep me");
        assert_eq!(files_in(dst.path()), [".pm-export-sentinel.part"]);
    }

    #[test]
    fn a_collision_at_the_generated_temporary_name_is_retried_and_never_deleted() {
        let dst = Scratch::new("exp-dst");
        let taken = dst.path().join(".pm-export-taken.part");
        std::fs::write(&taken, b"not ours").unwrap();
        let temp = Temp::create_with(dst.path(), |attempt| {
            if attempt == 0 {
                ".pm-export-taken.part".into()
            } else {
                format!(".pm-export-free-{attempt}.part")
            }
        })
        .unwrap();
        assert_eq!(temp.path.file_name().unwrap(), ".pm-export-free-1.part");
        drop(temp);
        // Our own temporary file is removed on drop; the one that was already there is untouched.
        assert_eq!(files_in(dst.path()), [".pm-export-taken.part"]);
        assert_eq!(std::fs::read(&taken).unwrap(), b"not ours");

        // Every name taken: fail, and still delete nothing.
        let err = Temp::create_with(dst.path(), |_| ".pm-export-taken.part".into());
        assert!(err.is_err());
        assert_eq!(std::fs::read(&taken).unwrap(), b"not ours");
    }

    #[test]
    fn only_the_recorded_size_is_read_and_only_regular_files_are_copied() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        // A replacement that is larger than what was imported is refused before any copy.
        let big = item(1, src.path(), "big.jpg", b"1234");
        std::fs::write(big.source.as_ref().unwrap(), vec![7u8; 10_000]).unwrap();
        // A directory where the original used to be is not a regular file.
        let mut dir = item(2, src.path(), "dir.jpg", b"1234");
        let d = src.path().join("a-directory");
        std::fs::create_dir(&d).unwrap();
        dir.source = Some(d);
        let r = go(&[big, dir], dst.path(), OnConflict::Rename);
        assert_eq!(r.results[0].outcome, Outcome::SourceChanged);
        assert_eq!(r.results[1].outcome, Outcome::SourceUnavailable);
        assert!(files_in(dst.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_redirected_root_or_original_is_not_exported() {
        use crate::catalog::PhotoFile;
        let area = Scratch::new("exp-area");
        let dst = Scratch::new("exp-dst");
        let real = std::fs::canonicalize(area.path()).unwrap();
        let root = real.join("root");
        let outside = real.join("outside");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&outside).unwrap();
        let bytes = b"secret outside the library";
        std::fs::write(outside.join("o.jpg"), bytes).unwrap();
        std::os::unix::fs::symlink(outside.join("o.jpg"), root.join("leaf.jpg")).unwrap();
        let hash = content_hash(&bytes[..]).unwrap().0;
        let file = |root: &Path, rel: &str| PhotoFile {
            id: 1,
            root: root.to_str().unwrap().into(),
            rel_path: rel.into(),
            size_bytes: bytes.len() as i64,
            content_hash: hash.clone(),
            stamp: None,
            present: true,
        };
        // The original became a link to a file outside its root.
        let leaf = item_for(&file(&root, "leaf.jpg"));
        // The root itself was replaced by a link to another folder.
        let link = real.join("root-link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let moved = item_for(&file(&link, "o.jpg"));
        let r = go(&[leaf, moved], dst.path(), OnConflict::Rename);
        assert_eq!(r.failed, 2);
        assert!(r
            .results
            .iter()
            .all(|x| x.outcome == Outcome::SourceUnavailable));
        assert!(files_in(dst.path()).is_empty());
    }

    #[test]
    fn names_are_made_safe_without_losing_the_original_name() {
        assert_eq!(safe_name("IMG_0001.JPG"), "IMG_0001.JPG");
        assert_eq!(safe_name("../../evil.jpg"), "evil.jpg");
        assert_eq!(safe_name("a\\b\\c.jpg"), "c.jpg");
        assert_eq!(safe_name("what?.jpg"), "what_.jpg");
        assert_eq!(safe_name("CON.jpg"), "_CON.jpg");
        assert_eq!(safe_name("photo. "), "photo");
        assert_eq!(safe_name(".."), "_");
        assert_eq!(safe_name(""), "_");
        assert_eq!(safe_name("日本語.jpg"), "日本語.jpg");
        assert!(safe_name(&"x".repeat(500)).len() <= 200);
        assert_eq!(numbered("a.tar.gz", 2), "a.tar (2).gz");
        assert_eq!(numbered("noext", 2), "noext (2)");
    }
}
