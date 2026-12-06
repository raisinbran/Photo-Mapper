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
    pub source: PathBuf,
    /// The original file name; made safe for any supported OS before use.
    pub name: String,
    /// Hex SHA-256 recorded at import.
    pub hash: String,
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

fn temp_path(dest: &Path) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    dest.join(format!(".pm-export-{}-{n}.part", std::process::id()))
}

enum Copy {
    Done,
    Source(Outcome),
    Write,
}

/// Copies `source` to `temp`, hashing the bytes read, and accepts only a copy whose hash matches.
fn copy_verified(source: &Path, temp: &Path, expected: &str) -> Copy {
    let Ok(mut input) = File::open(source) else {
        return Copy::Source(Outcome::SourceUnavailable);
    };
    let Ok(mut out) = OpenOptions::new().write(true).create_new(true).open(temp) else {
        return Copy::Write;
    };
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return Copy::Source(Outcome::SourceUnavailable),
        };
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
    if hex != expected {
        return Copy::Source(Outcome::SourceChanged);
    }
    if out.sync_all().is_err() {
        return Copy::Write;
    }
    Copy::Done
}

/// Gives `temp` the final name `name` without replacing anything. A hard link fails if the name
/// exists, which makes the check and the creation one step; file systems without hard links fall
/// back to a check followed by a rename.
fn place(temp: &Path, final_path: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(temp, final_path) {
        Ok(()) => std::fs::remove_file(temp),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            if final_path.symlink_metadata().is_ok() {
                return Err(ErrorKind::AlreadyExists.into());
            }
            std::fs::rename(temp, final_path)
        }
    }
}

/// Copies every item into `dest`, which must already be a folder. `progress` gets (done, total)
/// after each file. Cancelling stops before the next file; files already copied stay.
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
    for (i, item) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            for rest in &items[i..] {
                report.not_started += 1;
                report.results.push(FileResult {
                    id: rest.id,
                    outcome: Outcome::NotStarted,
                    saved_as: None,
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
    };
    let name = safe_name(&item.name);
    if policy == OnConflict::Skip && dest.join(&name).symlink_metadata().is_ok() {
        return fail(Outcome::SkippedExists);
    }
    let temp = temp_path(dest);
    match copy_verified(&item.source, &temp, &item.hash) {
        Copy::Done => {}
        Copy::Source(outcome) => {
            let _ = std::fs::remove_file(&temp);
            return fail(outcome);
        }
        Copy::Write => {
            let _ = std::fs::remove_file(&temp);
            return fail(Outcome::WriteFailed);
        }
    }
    let mut n = 1;
    loop {
        let candidate = if n == 1 {
            name.clone()
        } else {
            numbered(&name, n)
        };
        match place(&temp, &dest.join(&candidate)) {
            Ok(()) => {
                return FileResult {
                    id: item.id,
                    outcome: Outcome::Copied,
                    saved_as: Some(candidate),
                }
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if policy == OnConflict::Skip || n >= 9999 {
                    let _ = std::fs::remove_file(&temp);
                    return fail(Outcome::SkippedExists);
                }
                n += 1;
            }
            Err(_) => {
                let _ = std::fs::remove_file(&temp);
                return fail(Outcome::WriteFailed);
            }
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
            source,
            name: name.into(),
            hash: content_hash(bytes).unwrap().0,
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
        assert_eq!(std::fs::read(&a.source).unwrap(), bytes);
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
        std::fs::write(&changed.source, b"edited later").unwrap();
        let mut gone = item(2, src.path(), "g.jpg", b"x");
        gone.source = src.path().join("does-not-exist");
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
