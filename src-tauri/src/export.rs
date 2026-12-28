//! Batch export: copies original files, unchanged, into a folder the person chose. Each file is
//! written under a temporary name, checked against the fingerprint recorded at import, and only
//! then given its final name, so a final name never holds partial or unverified bytes. An existing
//! file is replaced only when the person chose that after a preview, the file is a regular file
//! that has not changed since the preview, and it is swapped for the verified copy in one rename.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// What to do when a file of the same name is already in the destination.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnConflict {
    /// Leave the existing file alone and report this photo as skipped.
    Skip,
    /// Save under the next free "name (2).ext".
    Rename,
    /// Replace an existing file, but only one the preview listed as different and that is still
    /// exactly as previewed. Any other existing file is left alone.
    Replace,
}

/// What a file was when it was previewed: size, modified time, the file's identity on its volume
/// (device and inode on Unix, volume serial and file index on Windows), its change time, and the
/// SHA-256 of its contents, all taken through one open handle and confirmed to still be what the path names.
/// A file that no longer matches every part is not replaced, so an equal-length file with a
/// preserved time still fails on its content, and a file swapped in at the name while the hash was
/// being read fails on its identity. Where any part is unavailable there is no stamp, so the file
/// can never be replaced.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamp {
    size: u64,
    modified: std::time::SystemTime,
    identity: (u64, u64),
    /// The file's change time (Unix ctime in nanoseconds, Windows ChangeTime). Unlike the
    /// modified time, a writer cannot set it back, so it moves on any in-place write.
    changed: i128,
    hash: String,
}

#[cfg(unix)]
fn identity_of(file: &File) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata().ok()?;
    Some((m.dev(), m.ino()))
}

/// Volume serial number and 64-bit file index of an open file; stable std does not expose them.
#[cfg(windows)]
fn identity_of(file: &File) -> Option<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is a live file handle borrowed from `file` for the call, and `info` is
    // a BY_HANDLE_FILE_INFORMATION the call fills in.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    (ok != 0).then(|| {
        (
            u64::from(info.dwVolumeSerialNumber),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        )
    })
}

/// The change time of an open file, or `None` where it is not available (the file is then never
/// replaced).
#[cfg(unix)]
fn change_time_of(file: &File) -> Option<i128> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata().ok()?;
    Some(i128::from(m.ctime()) * 1_000_000_000 + i128::from(m.ctime_nsec()))
}

#[cfg(windows)]
fn change_time_of(file: &File) -> Option<i128> {
    crate::import::windows_change_time(file).map(i128::from)
}

#[cfg(not(any(unix, windows)))]
fn change_time_of(_: &File) -> Option<i128> {
    None
}

#[cfg(not(any(unix, windows)))]
fn identity_of(_: &File) -> Option<(u64, u64)> {
    None
}

/// Reads the regular file at `path` once through a single handle, hashing at most its size plus
/// one byte, and returns its stamp. `None` for a missing path, a link, a folder, an unreadable
/// file, a missing modified time or identity, a file whose handle metadata changed while it was
/// read, or a path that no longer names the file that was read.
pub(crate) fn stamp_of(path: &Path) -> Option<Stamp> {
    stamp_of_with(path, || {})
}

/// `stamp_of`, running `after_read` once the contents are hashed and before the path is checked
/// again, so a test can change what the path names at exactly that point.
fn stamp_of_with(path: &Path, after_read: impl FnOnce()) -> Option<Stamp> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    let before = file.metadata().ok()?;
    if !before.is_file() {
        return None;
    }
    let identity = identity_of(&file)?;
    let changed = change_time_of(&file)?;
    let mut input = file.take(before.len() + 1);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        match input.read(&mut buf).ok()? {
            0 => break,
            n => {
                total += n as u64;
                hasher.update(&buf[..n]);
            }
        }
    }
    let file = input.into_inner();
    after_read();
    let after = file.metadata().ok()?;
    let modified = before.modified().ok()?;
    if total != before.len()
        || after.len() != before.len()
        || after.modified().ok()? != modified
        || identity_of(&file)? != identity
        || change_time_of(&file)? != changed
    {
        return None;
    }
    // The name must still be a regular file (not a link) that is the very file that was read.
    if !path.symlink_metadata().ok()?.is_file() || identity_of(&File::open(path).ok()?)? != identity
    {
        return None;
    }
    Some(Stamp {
        size: total,
        modified,
        identity,
        changed,
        hash: sha_hex(hasher.finalize()),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictKind {
    /// The existing file has exactly the bytes that would be written.
    Identical,
    /// A regular file with other bytes; the only kind Replace can replace.
    Different,
    /// A folder or a link: never replaced.
    NotAFile,
    /// A regular file that is read-only, or that could not be read reliably (unreadable, no modified time, or changing
    /// while read), so it cannot be told apart later: never replaced.
    Unverifiable,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub id: i64,
    pub name: String,
    pub kind: ConflictKind,
    pub existing_bytes: u64,
    pub new_bytes: u64,
    #[serde(skip)]
    pub stamp: Option<Stamp>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// Photos with a readable original that would be written.
    pub total: usize,
    pub conflicts: Vec<Conflict>,
    /// Photos that share a file name with an earlier photo in this export; they are never
    /// replaced and, when keeping both, get a numbered name.
    pub shared_names: usize,
}

impl Preview {
    /// The stamps Replace may act on: only files previewed as different.
    pub fn approved(&self) -> HashMap<i64, Stamp> {
        self.conflicts
            .iter()
            .filter(|c| c.kind == ConflictKind::Different)
            .filter_map(|c| c.stamp.clone().map(|s| (c.id, s)))
            .collect()
    }
}

fn sha_hex(digest: impl AsRef<[u8]>) -> String {
    digest
        .as_ref()
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            use std::fmt::Write;
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Lists which photos would meet a file of the same name in `dest`. Nothing is written.
pub fn preview(items: &[Item], dest: &Path) -> Result<Preview, String> {
    if !dest.is_dir() {
        return Err("The export folder does not exist.".into());
    }
    let mut out = Preview::default();
    let mut claimed = HashSet::new();
    for item in items.iter().filter(|i| i.source.is_some()) {
        out.total += 1;
        let name = safe_name(&item.name);
        if !claimed.insert(collision_key(&name)) {
            out.shared_names += 1;
            continue;
        }
        let path = dest.join(&name);
        let Ok(meta) = path.symlink_metadata() else {
            continue;
        };
        let (kind, stamp) = if meta.is_file() {
            let stamp = stamp_of(&path);
            let kind = match &stamp {
                Some(_) if is_read_only(&path) => ConflictKind::Unverifiable,
                Some(st) if st.size == item.size && st.hash == item.hash => ConflictKind::Identical,
                Some(_) => ConflictKind::Different,
                None => ConflictKind::Unverifiable,
            };
            (kind, stamp)
        } else {
            (ConflictKind::NotAFile, None)
        };
        out.conflicts.push(Conflict {
            id: item.id,
            name,
            kind,
            existing_bytes: meta.len(),
            new_bytes: item.size,
            stamp,
        });
    }
    Ok(out)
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
    /// An existing, previewed file was swapped for the verified copy.
    Replaced,
    /// The file to replace changed or went away after the preview, so it was left alone.
    SkippedChanged,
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
    /// Base name of a temporary file that could not be removed from the folder (it can hold the
    /// same private data as the copy), so the person can delete it. Never a full path.
    pub temp_left: Option<String>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub copied: usize,
    pub replaced: usize,
    pub skipped: usize,
    pub failed: usize,
    pub not_started: usize,
    pub cancelled: bool,
    pub results: Vec<FileResult>,
    /// Names (basename only) of old files in the folder that look like temporary copies from an
    /// interrupted export. They are only reported; this app never deletes them.
    pub leftover_temps: Vec<String>,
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

const MAX_NAME: usize = 200;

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
    if name.len() > MAX_NAME {
        // Shorten the stem, never the extension, so the file keeps its type.
        let ext_at = match name.rfind('.') {
            Some(dot) if dot > 0 && name.len() - dot <= 16 => dot,
            _ => name.len(),
        };
        let ext = name[ext_at..].to_string();
        let keep = (0..=MAX_NAME - ext.len())
            .rev()
            .find(|i| name.is_char_boundary(*i))
            .unwrap_or(0);
        name.truncate(keep);
        if ext.is_empty() {
            // A cut that ends in a dot or space is not a valid Windows name.
            while name.ends_with('.') || name.ends_with(' ') {
                name.pop();
            }
        }
        name.push_str(&ext);
    }
    name
}

/// Names that the destination may treat as one file: canonically equivalent spellings (NFC and
/// NFD, as on macOS) and names differing only in case, including "ß" against "SS". Used on every
/// platform, so a batch behaves the same way wherever it runs. Under Replace a later photo with
/// the same key never replaces an earlier one; it is renamed, trying its own name first and a
/// numbered alternative only if the file system reports the name as taken.
fn collision_key(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    name.nfd()
        .collect::<String>()
        .to_uppercase()
        .to_lowercase()
        .nfd()
        .collect()
}

/// "name (n).ext", with the stem shortened so the whole name stays within `MAX_NAME` bytes.
fn numbered(name: &str, n: u32) -> String {
    let suffix = format!(" ({n})");
    let dot = match name.rfind('.') {
        Some(dot) if dot > 0 => dot,
        _ => name.len(),
    };
    let (stem, ext) = name.split_at(dot);
    let room = MAX_NAME.saturating_sub(ext.len() + suffix.len());
    let keep = (0..=room.min(stem.len()))
        .rev()
        .find(|i| stem.is_char_boundary(*i))
        .unwrap_or(0);
    format!("{}{suffix}{ext}", &stem[..keep])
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

/// How old a leftover temporary file must be before an export reports it.
const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(3600);

/// True for `.pm-export-<pid>-<nanos>-<n>.part`, the exact shape `Temp::create` generates.
fn is_temp_name(name: &str) -> bool {
    let Some(rest) = name
        .strip_prefix(".pm-export-")
        .and_then(|r| r.strip_suffix(".part"))
    else {
        return false;
    };
    let parts: Vec<&str> = rest.split('-').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Names of regular files in `dest` that have the generated temporary-name shape and have not
/// been touched for an hour. Nothing proves this app made them or that no other export is still
/// using them, so they are only reported and never deleted.
fn find_stale_temps(dest: &Path, now: std::time::SystemTime) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dest) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if !is_temp_name(&name) {
                return None;
            }
            let meta = std::fs::symlink_metadata(entry.path()).ok()?;
            let age = now.duration_since(meta.modified().ok()?).ok()?;
            (meta.is_file() && age >= STALE_AFTER).then_some(name)
        })
        .collect();
    found.sort();
    found
}

/// Name of the marker an export keeps in the library folder while it runs.
const RUNNING: &str = "export-running.json";
/// A marker larger than this was not written by `Running::begin` and is not read.
const RUNNING_MAX: u64 = 64 * 1024;

#[derive(Serialize, Deserialize)]
struct RunningMark {
    dest: PathBuf,
    pid: u32,
    /// Seconds since 1970 when the export started.
    started: u64,
}

/// Kept in the library folder while an export runs and removed when it ends, however it ends,
/// unless the app itself is stopped. It only lets the next start say that an export did not
/// finish; it is never a reason to delete anything. Best effort: if it cannot be written, or a
/// file of that name is already there (which is kept as it is), the export still runs and a
/// forced stop goes unreported.
pub struct Running(PathBuf);

impl Running {
    pub fn begin(library: &Path, dest: &Path) -> Option<Running> {
        let mark = RunningMark {
            dest: dest.to_path_buf(),
            pid: std::process::id(),
            started: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        };
        let body = serde_json::to_vec(&mark).ok()?;
        let path = library.join(RUNNING);
        // Exclusive creation never follows a link at that name or truncates an existing file.
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        let written = file.write_all(&body).and_then(|()| file.sync_all());
        drop(file);
        // From here the file is this export's own, so a failed write removes it.
        let running = Running(path);
        written.ok()?;
        Some(running)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// How far the folder of an export the app was stopped in the middle of could be looked at.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Checked {
    /// Every file in the folder was looked at.
    Done,
    /// Some files could not be looked at, so the list may be incomplete.
    Partly,
    /// The folder could not be opened (unplugged drive, moved or no permission).
    FolderUnavailable,
    /// The marker could not be read, so the folder is not known.
    MarkerUnreadable,
}

/// An export the app was stopped in the middle of, found at the next start.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Interrupted {
    /// The folder it was copying into, or `None` if the marker could not be read.
    pub folder: Option<String>,
    pub checked: Checked,
    /// Files in that folder named like the temporary copies that export would leave, by name.
    /// A name does not prove the export made a file, so nothing is deleted.
    pub possible_leftovers: Vec<String>,
}

/// Run at start, once the library has opened and while this app holds the library lock, so the
/// app that left a marker has stopped. Reports the export it was running and the files in its
/// folder that look like that export's unfinished copies. Deletes nothing in the export folder;
/// removes only the marker, so the report is shown once.
pub fn recover_interrupted(
    library: &Path,
    app_started: std::time::SystemTime,
) -> Option<Interrupted> {
    let path = library.join(RUNNING);
    let meta = match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        other => other,
    };
    let mark = meta
        .ok()
        .filter(|m| m.is_file() && m.len() <= RUNNING_MAX)
        .and_then(|_| std::fs::read(&path).ok())
        .and_then(|body| serde_json::from_slice::<RunningMark>(&body).ok())
        .and_then(|mark| {
            // Two seconds of slack for file systems that store coarse modification times. A start
            // time that cannot be represented, or is later than this start, is not a real record.
            let since = std::time::UNIX_EPOCH
                .checked_add(std::time::Duration::from_secs(
                    mark.started.saturating_sub(2),
                ))
                .filter(|since| *since <= app_started)?;
            Some((mark, since))
        });
    let found = match mark {
        Some((mark, since)) => {
            let (checked, possible_leftovers) = look_for_leftovers(&mark, since, app_started);
            Interrupted {
                folder: Some(mark.dest.display().to_string()),
                checked,
                possible_leftovers,
            }
        }
        None => Interrupted {
            folder: None,
            checked: Checked::MarkerUnreadable,
            possible_leftovers: Vec::new(),
        },
    };
    // Removes a link of that name, never what it points to. A folder of that name stays, and
    // then no export can write a marker.
    let _ = std::fs::remove_file(&path);
    Some(found)
}

/// Regular files with the generated temporary-name shape and that process id, last written after
/// that export started and before this start. Only names are collected; nothing is opened.
fn look_for_leftovers(
    mark: &RunningMark,
    since: std::time::SystemTime,
    app_started: std::time::SystemTime,
) -> (Checked, Vec<String>) {
    let Ok(entries) = std::fs::read_dir(&mark.dest) else {
        return (Checked::FolderUnavailable, Vec::new());
    };
    let prefix = format!(".pm-export-{}-", mark.pid);
    let mut checked = Checked::Done;
    let mut names = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            checked = Checked::Partly;
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_temp_name(&name) || !name.starts_with(&prefix) {
            continue;
        }
        let Ok(modified) =
            std::fs::symlink_metadata(entry.path()).and_then(|m| Ok((m.is_file(), m.modified()?)))
        else {
            checked = Checked::Partly;
            continue;
        };
        if modified.0 && modified.1 >= since && modified.1 < app_started {
            names.push(name);
        }
    }
    names.sort();
    (checked, names)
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
        Self::create_mode(dest, false)
    }

    /// With `private`, the file is created readable and writable by its owner only (Unix mode
    /// 0600, whatever the umask), so bytes written to it are never briefly visible to others.
    pub(crate) fn create_mode(dest: &Path, private: bool) -> std::io::Result<Temp> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        Self::create_with_mode(
            dest,
            |_| {
                let n = NEXT.fetch_add(1, Ordering::Relaxed);
                format!(".pm-export-{}-{nanos}-{n}.part", std::process::id())
            },
            private,
        )
    }

    /// Writes `bytes` through the handle this file was created with and flushes them to disk, so
    /// nothing reaches a path another program may have put at the name since.
    pub(crate) fn write_synced(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| std::io::Error::other("the temporary file is no longer open"))?;
        file.write_all(bytes)?;
        file.sync_all()
    }

    /// Gives this file the ordinary permission bits of the file at `target` (Unix mode without
    /// setuid, setgid and sticky; the read-only flag on Windows), set through the open handle and
    /// never by path, so a link put at this name since cannot redirect the change.
    pub(crate) fn take_permissions_of(&self, target: &Path) -> std::io::Result<()> {
        let permissions = std::fs::symlink_metadata(target)?.permissions();
        #[cfg(unix)]
        let permissions = {
            let mut permissions = permissions;
            use std::os::unix::fs::PermissionsExt;
            permissions.set_mode(permissions.mode() & 0o777);
            permissions
        };
        self.file
            .as_ref()
            .ok_or_else(|| std::io::Error::other("the file is no longer open"))?
            .set_permissions(permissions)
    }

    /// Closes the open handle, keeping the (still owned) file, so another writer can fill it.
    pub(crate) fn release(&mut self) {
        self.file = None;
    }

    /// Closes the handle and removes this exact file, so a failed operation leaves nothing behind.
    /// Returns its base name when the file may still be in the folder (`NotFound` counts as
    /// gone). Never retried on drop: the caller reports it.
    pub(crate) fn discard(
        &mut self,
        remove: &dyn Fn(&Path) -> std::io::Result<()>,
    ) -> Option<String> {
        self.file = None;
        self.armed = false;
        match remove(&self.path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Some(self.name()),
            _ => None,
        }
    }

    pub(crate) fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }

    /// Tries names from `name_for(attempt)` until one can be created exclusively.
    #[cfg(test)]
    fn create_with(dest: &Path, name_for: impl Fn(u32) -> String) -> std::io::Result<Temp> {
        Self::create_with_mode(dest, name_for, false)
    }

    fn create_with_mode(
        dest: &Path,
        name_for: impl Fn(u32) -> String,
        private: bool,
    ) -> std::io::Result<Temp> {
        for attempt in 0..100 {
            let path = dest.join(name_for(attempt));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            if private {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            #[cfg(not(unix))]
            let _ = private;
            match options.open(&path) {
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

fn remove_file(path: &Path) -> std::io::Result<()> {
    std::fs::remove_file(path)
}

fn rename_file(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

enum Copy {
    Done(Temp),
    /// Nothing was accepted. `temp_left` names a partial copy that could not be removed.
    Failed {
        outcome: Outcome,
        temp_left: Option<String>,
    },
}

fn failed(outcome: Outcome) -> Copy {
    Copy::Failed {
        outcome,
        temp_left: None,
    }
}

/// Streams `input` into `out`, accepting only the recorded size and hash.
fn fill(
    input: &mut impl Read,
    out: &mut impl Write,
    size: u64,
    expected: &str,
) -> Result<(), Outcome> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return Err(Outcome::SourceUnavailable),
        };
        total += n as u64;
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|_| Outcome::WriteFailed)?;
    }
    if total != size || sha_hex(hasher.finalize()) != expected {
        return Err(Outcome::SourceChanged);
    }
    out.flush().map_err(|_| Outcome::WriteFailed)
}

/// Copies `source` into a new temporary file, hashing the bytes read, and accepts only a copy
/// whose size and hash match the import. The source must be a regular file of the recorded size,
/// and at most one byte more than that is read from it.
/// Copies `source` into a new temporary file; a failed partial copy is removed with `remove`.
fn copy_verified(
    source: &Path,
    dest: &Path,
    size: u64,
    expected: &str,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    private: bool,
) -> Copy {
    copy_verified_between(source, dest, size, expected, remove, private, &|| {})
}

/// `copy_verified` with a hook that runs between the hashing pass and the copying pass, so a test
/// can change the file or its path at exactly that point.
fn copy_verified_between(
    source: &Path,
    dest: &Path,
    size: u64,
    expected: &str,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    private: bool,
    between_passes: &dyn Fn(),
) -> Copy {
    let Ok(input) = File::open(source) else {
        return failed(Outcome::SourceUnavailable);
    };
    match input.metadata() {
        Ok(m) if m.is_file() => {
            if m.len() != size {
                return failed(Outcome::SourceChanged);
            }
        }
        _ => return failed(Outcome::SourceUnavailable),
    }
    // The list was resolved when the person confirmed, possibly minutes ago, and the open follows
    // links, so the path may now lead anywhere. Nothing is written until everything this handle
    // holds has been read and hashed and equals the recorded content; the copy then reads the same
    // handle again and is checked again. Bytes from any other file never reach the temporary file.
    if let Err(outcome) = fill(
        &mut (&input).take(size + 1),
        &mut std::io::sink(),
        size,
        expected,
    ) {
        return failed(outcome);
    }
    if (&input).seek(SeekFrom::Start(0)).is_err() {
        return failed(Outcome::SourceUnavailable);
    }
    between_passes();
    let mut input = (&input).take(size + 1);
    let Ok(mut temp) = Temp::create_mode(dest, private) else {
        return failed(Outcome::WriteFailed);
    };
    let Some(mut out) = temp.file.take() else {
        return failed(Outcome::WriteFailed);
    };
    let verdict = fill(&mut input, &mut out, size, expected)
        .and_then(|()| out.sync_all().map_err(|_| Outcome::WriteFailed));
    match verdict {
        Ok(()) => {
            // A private copy keeps its handle so the caller can set its final permissions through
            // it, never by path, which could have been substituted since.
            if private {
                temp.file = Some(out);
            }
            Copy::Done(temp)
        }
        Err(outcome) => {
            // The handle must be closed before the file can be removed on Windows.
            drop(out);
            let temp_left = temp.discard(remove);
            Copy::Failed { outcome, temp_left }
        }
    }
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
    match temp.discard(remove) {
        Some(name) => format!(
            "{message} A temporary file named {name} may remain in the folder; it can hold the \
             same private data, so delete it."
        ),
        None => message,
    }
}

/// Gives the temporary file its final name without ever replacing anything: a hard link fails if
/// the name exists, so the check and the creation are one atomic step. A file system that cannot
/// make hard links is not exported to; there is no check-then-rename fallback, because another
/// program could create the name in between and the rename would replace it. Returns whether the
/// temporary name could also be removed; `remove` is injectable to test a failed cleanup.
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
#[cfg(test)]
pub fn run(
    items: &[Item],
    dest: &Path,
    policy: OnConflict,
    cancel: &AtomicBool,
    progress: impl FnMut(usize, usize),
) -> Result<Report, String> {
    run_with(items, dest, policy, &HashMap::new(), cancel, progress)
}

/// `run` with the previewed stamps that `OnConflict::Replace` is allowed to act on.
pub fn run_with(
    items: &[Item],
    dest: &Path,
    policy: OnConflict,
    approved: &HashMap<i64, Stamp>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
) -> Result<Report, String> {
    if !dest.is_dir() {
        return Err("The export folder does not exist.".into());
    }
    let mut report = Report {
        leftover_temps: find_stale_temps(dest, std::time::SystemTime::now()),
        ..Report::default()
    };
    // Before the first file is touched, so a window can show the running state and Cancel while a
    // large first file is still copying.
    progress(0, items.len());
    let mut claimed = HashSet::new();
    for (i, item) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            for rest in &items[i..] {
                report.not_started += 1;
                report.results.push(FileResult {
                    id: rest.id,
                    outcome: Outcome::NotStarted,
                    saved_as: None,
                    temp_left: None,
                });
            }
            break;
        }
        // A later photo with the same name as an earlier one never replaces it.
        // Same rule as the preview: only photos that can be written claim a name.
        let first = item.source.is_none() || claimed.insert(collision_key(&safe_name(&item.name)));
        let chosen = policy;
        let (policy, stamp) = match policy {
            OnConflict::Replace if !first => (OnConflict::Rename, None),
            OnConflict::Replace => (OnConflict::Replace, approved.get(&item.id).cloned()),
            other => (other, None),
        };
        // The preview counts these as sharing a name, so the copy must too, whatever the
        // destination's file system thinks: NTFS keeps "café" (NFC) and "café" (NFD) apart.
        // Only Skip and Keep both, as the person chose them, change here; Replace is as before.
        // A later photo sharing a name never takes the plain spelling, even where the file
        // system would keep the two apart: Skip leaves it out and Keep both numbers it, so the
        // result matches the preview.
        if !first && chosen == OnConflict::Skip {
            report.skipped += 1;
            report.results.push(FileResult {
                id: item.id,
                outcome: Outcome::SkippedExists,
                saved_as: None,
                temp_left: None,
            });
            progress(i + 1, items.len());
            continue;
        }
        let start = if !first && chosen == OnConflict::Rename {
            2
        } else {
            1
        };
        let result = export_one_from(item, dest, policy, stamp, &remove_file, start);
        match result.outcome {
            Outcome::Copied => report.copied += 1,
            Outcome::Replaced => report.replaced += 1,
            Outcome::SkippedExists | Outcome::SkippedChanged => report.skipped += 1,
            _ => report.failed += 1,
        }
        report.results.push(result);
        progress(i + 1, items.len());
    }
    Ok(report)
}

#[cfg(test)]
fn export_one_with(
    item: &Item,
    dest: &Path,
    policy: OnConflict,
    stamp: Option<Stamp>,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> FileResult {
    export_one_from(item, dest, policy, stamp, remove, 1)
}

/// `start` is the first name tried: 1 is the plain name, 2 begins at "name (2)".
fn export_one_from(
    item: &Item,
    dest: &Path,
    policy: OnConflict,
    stamp: Option<Stamp>,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    start: u32,
) -> FileResult {
    let fail = |outcome| FileResult {
        id: item.id,
        outcome,
        saved_as: None,
        temp_left: None,
    };
    let Some(source) = &item.source else {
        return fail(Outcome::SourceUnavailable);
    };
    let name = safe_name(&item.name);
    let policy = match (policy, stamp) {
        (OnConflict::Replace, Some(stamp)) => {
            return replace_one(item, source, dest, &name, &stamp, remove, &rename_file);
        }
        // Not previewed as a different regular file: it is never overwritten.
        (OnConflict::Replace, None) => OnConflict::Skip,
        (other, _) => other,
    };
    if policy == OnConflict::Skip && dest.join(&name).symlink_metadata().is_ok() {
        return fail(Outcome::SkippedExists);
    }
    let temp = match copy_verified(source, dest, item.size, &item.hash, remove, false) {
        Copy::Done(temp) => temp,
        Copy::Failed { outcome, temp_left } => {
            return FileResult {
                temp_left,
                ..fail(outcome)
            }
        }
    };
    publish_from(item, dest, &name, policy, temp, hard_link, remove, start)
}

pub(crate) fn is_read_only(path: &Path) -> bool {
    path.symlink_metadata()
        .map(|m| m.permissions().readonly())
        .unwrap_or(true)
}

/// Replaces the previewed file at `name` with a verified copy. The copy is written and verified
/// first; the target is checked against its previewed stamp before and right before the swap,
/// and the swap is one rename within the folder, so the name holds either the old or the new
/// complete file. A change between the last check and the rename cannot be excluded by the file
/// system; this is why replacing is an explicit choice.
fn replace_one(
    item: &Item,
    source: &Path,
    dest: &Path,
    name: &str,
    stamp: &Stamp,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> FileResult {
    replace_one_hooked(item, source, dest, name, stamp, remove, rename, &|_| {})
}

/// `replace_one` with a hook that runs on the temporary file's path once the copy is verified,
/// so a test can substitute that path before the final permissions are set.
#[allow(clippy::too_many_arguments)]
fn replace_one_hooked(
    item: &Item,
    source: &Path,
    dest: &Path,
    name: &str,
    stamp: &Stamp,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    after_copy: &dyn Fn(&Path),
) -> FileResult {
    let result = |outcome, saved_as: Option<String>, temp_left: Option<String>| FileResult {
        id: item.id,
        outcome,
        saved_as,
        temp_left,
    };
    let target = dest.join(name);
    if stamp_of(&target).as_ref() != Some(stamp) {
        return result(Outcome::SkippedChanged, None, None);
    }
    let mut temp = match copy_verified(source, dest, item.size, &item.hash, remove, true) {
        Copy::Done(temp) => temp,
        Copy::Failed { outcome, temp_left } => return result(outcome, None, temp_left),
    };
    if stamp_of(&target).as_ref() != Some(stamp) {
        return result(Outcome::SkippedChanged, None, temp.discard(remove));
    }
    // Rename ignores a file's read-only flag on Unix but fails on Windows; refuse everywhere.
    if is_read_only(&target) {
        return result(Outcome::WriteFailed, None, temp.discard(remove));
    }
    // The copy was written private (owner only), because it is a new file that would otherwise get
    // the folder's default permissions while holding the new bytes. Now that it is verified, give
    // it the old file's ordinary permission bits (Unix mode without setuid, setgid and sticky; the
    // read-only flag on Windows), so replacing does not leave a private file more open. Owner,
    // group, ACLs and extended attributes are not copied; see docs/export-limits.md.
    after_copy(&temp.path);
    // Set through the handle that wrote the copy, not by path: the folder is writable by others,
    // and a path set_permissions follows a link put there since, changing an unrelated file.
    if temp.take_permissions_of(&target).is_err() {
        return result(Outcome::WriteFailed, None, temp.discard(remove));
    }
    // Windows cannot rename a file that is still open.
    temp.release();
    match rename(&temp.path, &target) {
        Ok(()) => {
            temp.armed = false;
            result(Outcome::Replaced, Some(name.to_string()), None)
        }
        Err(_) => result(Outcome::WriteFailed, None, temp.discard(remove)),
    }
}

/// A result with no file in place; the temporary copy is removed and reported if it stays.
fn gave_up(
    item: &Item,
    outcome: Outcome,
    temp: &mut Temp,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> FileResult {
    FileResult {
        id: item.id,
        outcome,
        saved_as: None,
        temp_left: temp.discard(remove),
    }
}

/// Tries the final name (and, when renaming, the next free numbered ones) until one is created.
#[cfg(test)]
fn publish(
    item: &Item,
    dest: &Path,
    name: &str,
    policy: OnConflict,
    temp: Temp,
    link: impl Fn(&Path, &Path) -> std::io::Result<()>,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> FileResult {
    publish_from(item, dest, name, policy, temp, link, remove, 1)
}

#[allow(clippy::too_many_arguments)]
fn publish_from(
    item: &Item,
    dest: &Path,
    name: &str,
    policy: OnConflict,
    mut temp: Temp,
    link: impl Fn(&Path, &Path) -> std::io::Result<()>,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    start: u32,
) -> FileResult {
    let mut n = start;
    loop {
        let candidate = if n == 1 {
            name.to_string()
        } else {
            numbered(name, n)
        };
        match place_with(&temp.path, &dest.join(&candidate), &link, remove) {
            Ok(removed) => {
                // The copy is in place; the temporary name is only dropped if it was removed.
                temp.armed = false;
                return FileResult {
                    id: item.id,
                    outcome: Outcome::Copied,
                    saved_as: Some(candidate),
                    temp_left: (!removed).then(|| temp.name()),
                };
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if policy == OnConflict::Skip || n >= 9999 {
                    return gave_up(item, Outcome::SkippedExists, &mut temp, remove);
                }
                n += 1;
            }
            Err(_) => return gave_up(item, Outcome::WriteFailed, &mut temp, remove),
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
        let temp = copy_verified(&source, dst.path(), a.size, &a.hash, &remove_file, false);
        let Copy::Done(temp) = temp else {
            panic!("copy should verify")
        };
        // Another program creates the name after our "does it exist" check but before placement.
        std::fs::write(dst.path().join("a.jpg"), b"theirs").unwrap();
        let r = publish(
            &a,
            dst.path(),
            "a.jpg",
            OnConflict::Skip,
            temp,
            hard_link,
            &remove_file,
        );
        assert_eq!(r.outcome, Outcome::SkippedExists);
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"theirs");
        assert_eq!(
            files_in(dst.path()),
            ["a.jpg"],
            "our temporary file is removed"
        );

        // A file system without hard links: fail, do not fall back to a replacing rename.
        let Copy::Done(temp) =
            copy_verified(&source, dst.path(), a.size, &a.hash, &remove_file, false)
        else {
            panic!("copy should verify")
        };
        let no_links = |_: &Path, _: &Path| Err(std::io::Error::from(ErrorKind::Unsupported));
        let r = publish(
            &a,
            dst.path(),
            "b.jpg",
            OnConflict::Rename,
            temp,
            no_links,
            &remove_file,
        );
        assert_eq!(r.outcome, Outcome::WriteFailed);
        assert_eq!(files_in(dst.path()), ["a.jpg"]);
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"theirs");
    }

    fn deny(_: &Path) -> std::io::Result<()> {
        Err(std::io::Error::from(ErrorKind::PermissionDenied))
    }

    fn no_rename(_: &Path, _: &Path) -> std::io::Result<()> {
        Err(std::io::Error::from(ErrorKind::PermissionDenied))
    }

    fn only_file(dir: &Path) -> String {
        let files = files_in(dir);
        assert_eq!(files.len(), 1, "{files:?}");
        files[0].clone()
    }

    struct FailingWriter;
    impl Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(ErrorKind::StorageFull))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_write_failure_while_copying_is_reported_as_a_write_failure() {
        let mut input: &[u8] = b"some bytes";
        let r = fill(&mut input, &mut FailingWriter, 10, "unused");
        assert_eq!(r, Err(Outcome::WriteFailed));
    }

    #[test]
    fn a_failed_copy_removes_its_partial_file_and_names_one_that_stays() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        // The original changed after import: it is rejected by the hashing pass, before anything
        // is written, so no temporary file exists to leave behind.
        let a = item(1, src.path(), "a.jpg", b"original");
        std::fs::write(a.source.as_ref().unwrap(), b"EDITED!!").unwrap();
        for policy in [OnConflict::Rename, OnConflict::Skip] {
            let r = export_one_with(&a, dst.path(), policy, None, &deny);
            assert_eq!(r.outcome, Outcome::SourceChanged);
            assert_eq!(r.temp_left, None);
            assert!(files_in(dst.path()).is_empty());
        }
        // Changed between the hashing and the copying pass: the partial copy is removed.
        std::fs::write(a.source.as_ref().unwrap(), b"original").unwrap();
        let source = a.source.clone().unwrap();
        let rewrite = || std::fs::write(&source, b"EDITED!!").unwrap();
        let removed = copy_verified_between(
            &source,
            dst.path(),
            a.size,
            &a.hash,
            &remove_file,
            false,
            &rewrite,
        );
        assert!(matches!(
            removed,
            Copy::Failed {
                outcome: Outcome::SourceChanged,
                temp_left: None
            }
        ));
        assert!(files_in(dst.path()).is_empty());
        // Removal denied: the outcome is unchanged and the leftover's base name is reported.
        std::fs::write(&source, b"original").unwrap();
        let Copy::Failed { outcome, temp_left } =
            copy_verified_between(&source, dst.path(), a.size, &a.hash, &deny, false, &rewrite)
        else {
            panic!("a changed original is rejected")
        };
        assert_eq!(outcome, Outcome::SourceChanged);
        assert_eq!(temp_left, Some(only_file(dst.path())));
        assert!(!temp_left.unwrap().contains(std::path::MAIN_SEPARATOR));
    }

    #[test]
    fn a_published_copy_with_a_failed_unlink_names_the_temporary_file() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        let r = export_one_with(&a, dst.path(), OnConflict::Rename, None, &deny);
        assert_eq!(r.outcome, Outcome::Copied);
        let left = r.temp_left.expect("the temporary name is reported");
        assert!(left.starts_with(".pm-export-") && left.ends_with(".part"));
        assert_eq!(files_in(dst.path()), [left, "a.jpg".to_string()]);
    }

    #[test]
    fn failed_placement_and_failed_replace_name_a_leftover_temporary_file() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        let source = a.source.clone().unwrap();
        let no_links = |_: &Path, _: &Path| Err(std::io::Error::from(ErrorKind::Unsupported));
        let Copy::Done(temp) =
            copy_verified(&source, dst.path(), a.size, &a.hash, &remove_file, false)
        else {
            panic!("copy should verify")
        };
        let r = publish(
            &a,
            dst.path(),
            "a.jpg",
            OnConflict::Rename,
            temp,
            no_links,
            &deny,
        );
        assert_eq!(r.outcome, Outcome::WriteFailed);
        assert_eq!(r.temp_left, Some(only_file(dst.path())));
        std::fs::remove_file(dst.path().join(only_file(dst.path()))).unwrap();

        // A target that is replaceable, but whose swap fails after the copy was verified.
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"old").unwrap();
        let stamp = stamp_of(&target).unwrap();
        let go = |remove: &dyn Fn(&Path) -> std::io::Result<()>| {
            replace_one(&a, &source, dst.path(), "a.jpg", &stamp, remove, &no_rename)
        };
        let r = go(&remove_file);
        assert_eq!((r.outcome, r.temp_left), (Outcome::WriteFailed, None));
        assert_eq!(files_in(dst.path()), ["a.jpg"]);
        let r = go(&deny);
        assert_eq!(r.outcome, Outcome::WriteFailed);
        let left = r.temp_left.expect("named");
        assert_eq!(files_in(dst.path()), [left.clone(), "a.jpg".to_string()]);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        std::fs::remove_file(dst.path().join(left)).unwrap();

        // A read-only target refuses the swap after the copy was verified.
        let mut perm = std::fs::metadata(&target).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&target, perm).unwrap();
        let stamp = stamp_of(&target).unwrap();
        let r = replace_one(
            &a,
            &source,
            dst.path(),
            "a.jpg",
            &stamp,
            &deny,
            &rename_file,
        );
        assert_eq!(r.outcome, Outcome::WriteFailed);
        assert!(r.temp_left.is_some());
        let mut perm = std::fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&target, perm).unwrap();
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

    /// The export list is resolved when the person confirms, and each file is opened minutes later.
    /// The open follows links, so the path may lead to another file by then.
    #[cfg(unix)]
    #[test]
    fn bytes_of_a_file_swapped_in_after_resolution_are_never_copied() {
        let area = Scratch::new("exp-area");
        let outside_root = Scratch::new("exp-outside");
        let dst = Scratch::new("exp-dst");
        let a = item(1, area.path(), "a.jpg", b"the real photo!");
        let source = a.source.clone().unwrap();
        let sentinel = outside_root.path().join("secret.jpg");
        // Same size, different bytes, in a different root: what the swap points at.
        std::fs::write(&sentinel, b"SECRET OUTSIDE!").unwrap();
        let point_at_sentinel = |source: &Path| {
            std::fs::remove_file(source).unwrap();
            std::os::unix::fs::symlink(&sentinel, source).unwrap();
        };

        // Swapped before the open: refused, and no temporary file is even created, so there is
        // nothing to leave behind when the removal would be denied.
        point_at_sentinel(&source);
        for remove in [&remove_file as &dyn Fn(&Path) -> std::io::Result<()>, &deny] {
            let r = export_one_with(&a, dst.path(), OnConflict::Rename, None, remove);
            assert_eq!((r.outcome, r.temp_left), (Outcome::SourceChanged, None));
            assert!(files_in(dst.path()).is_empty());
        }

        // A link to a file whose content is the recorded content exports those bytes: nothing else.
        std::fs::write(&sentinel, b"the real photo!").unwrap();
        let r = go(std::slice::from_ref(&a), dst.path(), OnConflict::Rename);
        assert_eq!(r.results[0].outcome, Outcome::Copied);
        assert_eq!(
            std::fs::read(dst.path().join("a.jpg")).unwrap(),
            b"the real photo!"
        );
        std::fs::remove_file(dst.path().join("a.jpg")).unwrap();

        // Swapped between the hashing pass and the copying pass: the open handle still names the
        // file that was hashed, so the copy is that file's bytes and the sentinel is never read.
        std::fs::remove_file(&source).unwrap();
        std::fs::write(&source, b"the real photo!").unwrap();
        std::fs::write(&sentinel, b"SECRET OUTSIDE!").unwrap();
        let Copy::Done(mut temp) = copy_verified_between(
            &source,
            dst.path(),
            a.size,
            &a.hash,
            &remove_file,
            false,
            &|| point_at_sentinel(&source),
        ) else {
            panic!("the handle opened before the swap is still the verified file")
        };
        assert_eq!(std::fs::read(&temp.path).unwrap(), b"the real photo!");
        temp.discard(&remove_file);

        // Written in place between the passes: the second pass rejects it. These bytes are the
        // person's own file changed under the export, not another file, and they are reported
        // like any partial copy when they cannot be removed.
        std::fs::remove_file(&source).unwrap();
        std::fs::write(&source, b"the real photo!").unwrap();
        let rewrite = || std::fs::write(&source, b"REWRITTEN BYTES").unwrap();
        let Copy::Failed { outcome, temp_left } =
            copy_verified_between(&source, dst.path(), a.size, &a.hash, &deny, false, &rewrite)
        else {
            panic!("a changed file must be rejected")
        };
        assert_eq!(outcome, Outcome::SourceChanged);
        assert!(temp_left.is_some());

        // Residual risk, documented: a linked outside file that matches at the first read and is
        // written in place before the second has its changed bytes in the temporary file until
        // the second check rejects them. They are reported by name when removal is denied.
        std::fs::remove_file(&source).unwrap();
        std::fs::write(&sentinel, b"the real photo!").unwrap();
        std::os::unix::fs::symlink(&sentinel, &source).unwrap();
        let rewrite_outside = || std::fs::write(&sentinel, b"SECRET OUTSIDE!").unwrap();
        let Copy::Failed { outcome, temp_left } = copy_verified_between(
            &source,
            dst.path(),
            a.size,
            &a.hash,
            &deny,
            false,
            &rewrite_outside,
        ) else {
            panic!("a changed file must be rejected")
        };
        assert_eq!(outcome, Outcome::SourceChanged);
        let left = temp_left.expect("reported by name");
        assert_eq!(
            std::fs::read(dst.path().join(left)).unwrap(),
            b"SECRET OUTSIDE!"
        );
    }

    #[test]
    fn old_leftover_temporary_files_are_reported_and_never_deleted() {
        let dst = Scratch::new("exp-dst");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        let mk = |name: &str, aged: bool| {
            let f = std::fs::File::create(dst.path().join(name)).unwrap();
            if aged {
                f.set_modified(old).unwrap();
            }
        };
        mk(".pm-export-1-2-3.part", true); // looks like ours and old: reported
        mk(".pm-export-4-5-6.part", false); // recent: may be a running export
        mk(".pm-export-sentinel.part", true); // not the generated shape
        mk("keep.part", true);
        let r = go(&[], dst.path(), OnConflict::Skip);
        assert_eq!(r.failed, 0);
        assert_eq!(r.leftover_temps, [".pm-export-1-2-3.part"]);
        let mut left = files_in(dst.path());
        left.sort();
        assert_eq!(
            left,
            [
                ".pm-export-1-2-3.part",
                ".pm-export-4-5-6.part",
                ".pm-export-sentinel.part",
                "keep.part"
            ]
        );
    }

    /// Writes the marker a stopped export would have left behind, for `pid`, started `ago`.
    fn stopped_export(library: &Path, dest: &Path, pid: u32, ago: u64) {
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            - ago;
        let mark = RunningMark {
            dest: dest.to_path_buf(),
            pid,
            started,
        };
        std::fs::write(library.join(RUNNING), serde_json::to_vec(&mark).unwrap()).unwrap();
    }

    #[test]
    fn a_running_marker_is_kept_only_while_an_export_runs() {
        let lib = Scratch::new("exp-lib");
        let dst = Scratch::new("exp-dst");
        let running = Running::begin(lib.path(), dst.path()).expect("marker written");
        assert_eq!(files_in(lib.path()), [RUNNING]);
        drop(running);
        assert!(files_in(lib.path()).is_empty());
        assert_eq!(
            recover_interrupted(lib.path(), std::time::SystemTime::now()),
            None
        );
    }

    #[test]
    fn an_existing_file_or_link_at_the_marker_name_is_never_written_through() {
        let lib = Scratch::new("exp-lib");
        let dst = Scratch::new("exp-dst");
        std::fs::write(lib.path().join(RUNNING), b"someone else's").unwrap();
        assert!(Running::begin(lib.path(), dst.path()).is_none());
        assert_eq!(
            std::fs::read(lib.path().join(RUNNING)).unwrap(),
            b"someone else's"
        );

        #[cfg(unix)]
        {
            let lib = Scratch::new("exp-lib");
            let outside = dst.path().join("unrelated.txt");
            std::fs::write(&outside, b"keep me").unwrap();
            std::os::unix::fs::symlink(&outside, lib.path().join(RUNNING)).unwrap();
            assert!(Running::begin(lib.path(), dst.path()).is_none());
            assert_eq!(std::fs::read(&outside).unwrap(), b"keep me");
            // Read back as unreadable: a link is never followed, and only the link is removed.
            let found = recover_interrupted(lib.path(), std::time::SystemTime::now()).unwrap();
            assert_eq!(found.checked, Checked::MarkerUnreadable);
            assert_eq!(found.folder, None);
            assert!(files_in(lib.path()).is_empty());
            assert_eq!(std::fs::read(&outside).unwrap(), b"keep me");
        }
    }

    #[test]
    fn a_stopped_export_is_reported_and_nothing_in_its_folder_is_deleted() {
        let lib = Scratch::new("exp-lib");
        let dst = Scratch::new("exp-dst");
        let now = std::time::SystemTime::now();
        let before_start = now - std::time::Duration::from_secs(7200);
        let during = now - std::time::Duration::from_secs(60);
        let after_start = now + std::time::Duration::from_secs(60);
        let mk = |name: &str, when: std::time::SystemTime| {
            let f = std::fs::File::create(dst.path().join(name)).unwrap();
            f.set_modified(when).unwrap();
        };
        stopped_export(lib.path(), dst.path(), 4242, 600);
        mk(".pm-export-4242-17-0.part", during); // listed
        mk(".pm-export-4242-17-1.part", during); // listed
        mk(".pm-export-4242-9-0.part", before_start); // same id, older than that export
        mk(".pm-export-4242-17-2.part", after_start); // written after this start
        mk(".pm-export-42420-1-0.part", during); // another process id
        mk(".pm-export-77-1-0.part", during); // another export
        mk(".pm-export-4242-x.part", during); // not the generated shape
        mk("photo.jpg", during);
        std::fs::create_dir(dst.path().join(".pm-export-4242-1-1.part")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            dst.path().join("photo.jpg"),
            dst.path().join(".pm-export-4242-3-3.part"),
        )
        .unwrap();
        let before = files_in(dst.path());

        let found = recover_interrupted(lib.path(), now).expect("stopped export found");
        assert_eq!(found.folder, Some(dst.path().display().to_string()));
        assert_eq!(found.checked, Checked::Done);
        assert_eq!(
            found.possible_leftovers,
            [".pm-export-4242-17-0.part", ".pm-export-4242-17-1.part"]
        );
        assert_eq!(files_in(dst.path()), before, "nothing deleted");
        assert!(files_in(lib.path()).is_empty(), "marker removed");
        // Shown once: the next start finds nothing.
        assert_eq!(recover_interrupted(lib.path(), now), None);
    }

    #[test]
    fn a_marker_that_cannot_be_read_still_reports_a_stopped_export() {
        let now = std::time::SystemTime::now();
        let lib = Scratch::new("exp-lib");
        std::fs::write(lib.path().join(RUNNING), b"not json").unwrap();
        let found = recover_interrupted(lib.path(), now).unwrap();
        assert_eq!(
            (found.folder, found.checked),
            (None, Checked::MarkerUnreadable)
        );
        assert!(files_in(lib.path()).is_empty());

        let lib = Scratch::new("exp-lib");
        std::fs::write(
            lib.path().join(RUNNING),
            vec![b' '; RUNNING_MAX as usize + 1],
        )
        .unwrap();
        assert_eq!(
            recover_interrupted(lib.path(), now).unwrap().checked,
            Checked::MarkerUnreadable
        );

        // A folder of that name is reported each start and kept; no export can write a marker.
        let lib = Scratch::new("exp-lib");
        std::fs::create_dir(lib.path().join(RUNNING)).unwrap();
        assert_eq!(
            recover_interrupted(lib.path(), now).unwrap().checked,
            Checked::MarkerUnreadable
        );
        assert!(lib.path().join(RUNNING).is_dir());
        assert!(Running::begin(lib.path(), lib.path()).is_none());
    }

    #[test]
    fn a_start_time_out_of_range_or_after_this_start_is_an_unreadable_marker() {
        let dst = Scratch::new("exp-dst");
        std::fs::write(dst.path().join(".pm-export-7-1-0.part"), b"x").unwrap();
        let before = files_in(dst.path());
        let now = std::time::SystemTime::now();
        let later = now.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 3600;
        for started in [u64::MAX, later] {
            let lib = Scratch::new("exp-lib");
            let mark = RunningMark {
                dest: dst.path().to_path_buf(),
                pid: 7,
                started,
            };
            std::fs::write(lib.path().join(RUNNING), serde_json::to_vec(&mark).unwrap()).unwrap();
            let found = recover_interrupted(lib.path(), now).expect("still reported");
            assert_eq!(
                found.checked,
                Checked::MarkerUnreadable,
                "started {started}"
            );
            assert_eq!(found.folder, None);
            assert!(files_in(lib.path()).is_empty());
        }
        assert_eq!(files_in(dst.path()), before);
    }

    #[test]
    fn a_missing_export_folder_is_reported_as_unavailable() {
        let lib = Scratch::new("exp-lib");
        let gone = lib.path().join("unplugged-drive");
        stopped_export(lib.path(), &gone, 7, 60);
        let found = recover_interrupted(lib.path(), std::time::SystemTime::now()).unwrap();
        assert_eq!(found.folder, Some(gone.display().to_string()));
        assert_eq!(found.checked, Checked::FolderUnavailable);
        assert!(found.possible_leftovers.is_empty());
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
        let long = safe_name(&format!("{}.JPG", "é".repeat(300)));
        assert!(long.len() <= 200 && long.ends_with(".JPG"));
        let long = safe_name(&format!("{}.jpeg", "a".repeat(300)));
        assert_eq!(long.len(), 200);
        assert!(long.ends_with(".jpeg"));
        assert!(safe_name(&format!("a.{}", "b".repeat(300))).len() <= 200);
        let cut = safe_name(&format!("{} . {}", "a".repeat(198), "b".repeat(100)));
        assert!(!cut.ends_with(' ') && !cut.ends_with('.') && cut.len() <= 200);
        assert_eq!(numbered("a.tar.gz", 2), "a.tar (2).gz");
        assert_eq!(numbered("noext", 2), "noext (2)");
    }

    fn replace_run(items: &[Item], dest: &Path, pv: &Preview) -> Report {
        run_with(
            items,
            dest,
            OnConflict::Replace,
            &pv.approved(),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap()
    }

    #[test]
    fn preview_classifies_conflicts_and_writes_nothing() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let same = item(1, src.path(), "same.jpg", b"same bytes");
        let diff = item(2, src.path(), "diff.jpg", b"new bytes");
        let fresh = item(3, src.path(), "fresh.jpg", b"fresh");
        let dup = item(4, src.path(), "DIFF.jpg", b"other");
        std::fs::write(dst.path().join("same.jpg"), b"same bytes").unwrap();
        std::fs::write(dst.path().join("diff.jpg"), b"old").unwrap();
        let before = files_in(dst.path());
        let pv = preview(&[same, diff, fresh, dup], dst.path()).unwrap();
        assert_eq!((pv.total, pv.shared_names), (4, 1));
        let kinds: Vec<_> = pv.conflicts.iter().map(|c| (c.id, c.kind)).collect();
        assert_eq!(
            kinds,
            [(1, ConflictKind::Identical), (2, ConflictKind::Different)]
        );
        assert_eq!(pv.approved().len(), 1);
        assert_eq!(files_in(dst.path()), before);
    }

    #[test]
    fn replace_swaps_only_a_previewed_different_file() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let diff = item(1, src.path(), "d.jpg", b"new bytes");
        let same = item(2, src.path(), "s.jpg", b"same");
        std::fs::write(dst.path().join("d.jpg"), b"old").unwrap();
        std::fs::write(dst.path().join("s.jpg"), b"same").unwrap();
        // Created after the preview: must not be replaced.
        let late = item(3, src.path(), "late.jpg", b"late new");
        let items = [diff, same, late];
        let pv = preview(&items, dst.path()).unwrap();
        std::fs::write(dst.path().join("late.jpg"), b"theirs").unwrap();
        let r = replace_run(&items, dst.path(), &pv);
        assert_eq!((r.replaced, r.copied, r.skipped), (1, 0, 2));
        assert_eq!(r.results[0].outcome, Outcome::Replaced);
        assert_eq!(
            std::fs::read(dst.path().join("d.jpg")).unwrap(),
            b"new bytes"
        );
        assert_eq!(std::fs::read(dst.path().join("s.jpg")).unwrap(), b"same");
        assert_eq!(
            std::fs::read(dst.path().join("late.jpg")).unwrap(),
            b"theirs"
        );
        assert_eq!(files_in(dst.path()), ["d.jpg", "late.jpg", "s.jpg"]);
    }

    #[test]
    fn a_file_changed_after_the_preview_is_left_alone() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        std::fs::write(dst.path().join("a.jpg"), b"old").unwrap();
        let pv = preview(std::slice::from_ref(&a), dst.path()).unwrap();
        std::fs::write(dst.path().join("a.jpg"), b"edited meanwhile!").unwrap();
        let r = replace_run(std::slice::from_ref(&a), dst.path(), &pv);
        assert_eq!(r.results[0].outcome, Outcome::SkippedChanged);
        assert_eq!(
            std::fs::read(dst.path().join("a.jpg")).unwrap(),
            b"edited meanwhile!"
        );
        std::fs::remove_file(dst.path().join("a.jpg")).unwrap();
        let r = replace_run(std::slice::from_ref(&a), dst.path(), &pv);
        assert_eq!(r.results[0].outcome, Outcome::SkippedChanged);
        assert!(files_in(dst.path()).is_empty());
    }

    #[test]
    fn a_changed_original_leaves_the_existing_file_and_no_temporary_file() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"original");
        std::fs::write(dst.path().join("a.jpg"), b"old").unwrap();
        let pv = preview(std::slice::from_ref(&a), dst.path()).unwrap();
        std::fs::write(a.source.as_ref().unwrap(), b"edited later").unwrap();
        let r = replace_run(std::slice::from_ref(&a), dst.path(), &pv);
        assert_eq!(r.results[0].outcome, Outcome::SourceChanged);
        assert_eq!(files_in(dst.path()), ["a.jpg"]);
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"old");
    }

    #[test]
    fn same_name_in_one_batch_never_replaces_the_earlier_copy() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"first");
        let b = item(2, src.path(), "a.jpg", b"second");
        std::fs::write(dst.path().join("a.jpg"), b"old").unwrap();
        let items = [a, b];
        let pv = preview(&items, dst.path()).unwrap();
        let r = replace_run(&items, dst.path(), &pv);
        assert_eq!((r.replaced, r.copied), (1, 1));
        assert_eq!(r.results[1].saved_as.as_deref(), Some("a (2).jpg"));
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"first");
        assert_eq!(
            std::fs::read(dst.path().join("a (2).jpg")).unwrap(),
            b"second"
        );
    }

    #[test]
    fn names_the_destination_treats_as_one_are_shared() {
        // "e" + combining accent (NFD) against the single character (NFC), and ß against SS.
        for (x, y) in [
            ("cafe\u{301}.jpg", "caf\u{e9}.jpg"),
            ("stra\u{df}e.jpg", "STRASSE.JPG"),
        ] {
            let src = Scratch::new("exp-src");
            let dst = Scratch::new("exp-dst");
            let a = item(1, src.path(), x, b"first");
            let b = item(2, src.path(), y, b"second");
            let items = [a, b];
            let pv = preview(&items, dst.path()).unwrap();
            assert_eq!(pv.shared_names, 1);
            let r = replace_run(&items, dst.path(), &pv);
            assert_eq!((r.copied, r.skipped), (2, 0));
            assert_eq!(files_in(dst.path()).len(), 2);
        }
    }

    #[test]
    fn skip_and_keep_both_follow_the_preview_for_names_that_may_be_one_file() {
        let pairs = [
            ("cafe\u{301}.jpg", "caf\u{e9}.jpg"),
            ("stra\u{df}e.jpg", "STRASSE.JPG"),
            ("Photo.jpg", "PHOTO.JPG"),
        ];
        for (x, y) in pairs {
            for policy in [OnConflict::Skip, OnConflict::Rename] {
                let src = Scratch::new("exp-src");
                let dst = Scratch::new("exp-dst");
                let items = [
                    item(1, src.path(), x, b"first"),
                    item(2, src.path(), y, b"second"),
                ];
                let pv = preview(&items, dst.path()).unwrap();
                assert_eq!(pv.shared_names, 1, "{x} / {y}");
                let r = go(&items, dst.path(), policy);
                let on_disk = files_in(dst.path());
                if policy == OnConflict::Skip {
                    assert_eq!((r.copied, r.skipped), (1, 1), "{x} / {y}");
                    assert_eq!(r.results[1].outcome, Outcome::SkippedExists);
                    assert_eq!(on_disk.len(), 1);
                } else {
                    assert_eq!((r.copied, r.skipped), (2, 0), "{x} / {y}");
                    let second = r.results[1].saved_as.clone().unwrap();
                    assert!(second.contains(" (2)."), "{second}");
                    assert_eq!(on_disk.len(), 2);
                    assert_eq!(std::fs::read(dst.path().join(&second)).unwrap(), b"second");
                }
            }
        }
    }

    #[test]
    fn keep_both_numbers_within_the_name_limit_and_continues_the_sequence() {
        // Case-only twins at the limit: the second spelling must still get its " (2)".
        let long = "a".repeat(196);
        let (x, y) = (
            format!("{long}.jpg"),
            format!("{}.JPG", long.to_uppercase()),
        );
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let items = [
            item(1, src.path(), &x, b"first"),
            item(2, src.path(), &y, b"second"),
        ];
        let r = go(&items, dst.path(), OnConflict::Rename);
        let second = r.results[1].saved_as.clone().unwrap();
        assert!(second.ends_with(" (2).JPG"), "{second}");
        assert!(second.len() <= MAX_NAME, "{} bytes", second.len());
        assert_eq!(files_in(dst.path()).len(), 2);

        // An occupied "name (2)" moves on to "name (3)", never "name (2) (2)".
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        std::fs::write(dst.path().join("cafe\u{301} (2).jpg"), b"old").unwrap();
        let items = [
            item(1, src.path(), "caf\u{e9}.jpg", b"first"),
            item(2, src.path(), "cafe\u{301}.jpg", b"second"),
        ];
        let r = go(&items, dst.path(), OnConflict::Rename);
        assert_eq!(
            r.results[1].saved_as.as_deref(),
            Some("cafe\u{301} (3).jpg")
        );
    }

    // macOS folds NFC and NFD into one file, so the second name is taken there.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn replace_still_tries_a_later_shared_name_under_its_own_spelling_first() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let items = [
            item(1, src.path(), "caf\u{e9}.jpg", b"first"),
            item(2, src.path(), "cafe\u{301}.jpg", b"second"),
        ];
        let pv = preview(&items, dst.path()).unwrap();
        let r = replace_run(&items, dst.path(), &pv);
        // The file system keeps the two spellings apart, so the second keeps its own name.
        assert_eq!(r.results[1].saved_as.as_deref(), Some("cafe\u{301}.jpg"));
    }

    #[test]
    fn a_read_only_file_is_not_offered_for_replacing_and_is_never_replaced() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new");
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"old").unwrap();
        let pv = preview(std::slice::from_ref(&a), dst.path()).unwrap();
        assert_eq!(pv.conflicts[0].kind, ConflictKind::Different);
        let mut perm = std::fs::metadata(&target).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&target, perm).unwrap();
        // Previewed before the flag was set: the run itself still refuses.
        let r = replace_run(std::slice::from_ref(&a), dst.path(), &pv);
        assert_eq!(r.replaced, 0);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(files_in(dst.path()), ["a.jpg"]);
        // A new preview lists it as not replaceable.
        let pv = preview(std::slice::from_ref(&a), dst.path()).unwrap();
        assert_eq!(pv.conflicts[0].kind, ConflictKind::Unverifiable);
        assert!(pv.approved().is_empty());
        let mut perm = std::fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&target, perm).unwrap();
    }

    /// Replacing keeps the old file's permission bits instead of giving the copy the folder's
    /// defaults, so a private file never becomes more open.
    #[cfg(unix)]
    #[test]
    fn replace_keeps_the_old_files_permission_bits() {
        use std::os::unix::fs::PermissionsExt;
        for mode in [0o600, 0o640, 0o664] {
            let src = Scratch::new("exp-src");
            let dst = Scratch::new("exp-dst");
            let a = item(1, src.path(), "a.jpg", b"new bytes");
            let target = dst.path().join("a.jpg");
            std::fs::write(&target, b"old").unwrap();
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode)).unwrap();
            let stamp = stamp_of(&target).unwrap();
            let source = a.source.clone().unwrap();
            let r = replace_one(
                &a,
                &source,
                dst.path(),
                "a.jpg",
                &stamp,
                &remove_file,
                &rename_file,
            );
            assert_eq!(r.outcome, Outcome::Replaced);
            assert_eq!(std::fs::read(&target).unwrap(), b"new bytes");
            let got = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
            assert_eq!(got, mode, "mode {mode:o}");
            assert_eq!(files_in(dst.path()), ["a.jpg"]);
        }
    }

    /// The replacement is private from its creation until its permissions are set, so a private
    /// file's new bytes are never readable by others, including in a temporary file that stays.
    #[cfg(unix)]
    #[test]
    fn the_replacement_is_private_while_it_is_written_and_if_it_stays() {
        use std::os::unix::fs::PermissionsExt;
        let mode_of = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
        let dst = Scratch::new("exp-dst");
        let temp = Temp::create_mode(dst.path(), true).unwrap();
        assert_eq!(mode_of(&temp.path), 0o600, "private from creation");
        drop(temp);

        // A changed original is rejected after the copy was written: the temporary file that stays
        // (removal denied) was never readable by others.
        let src = Scratch::new("exp-src");
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        let source = a.source.clone().unwrap();
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"old").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).unwrap();
        let stamp = stamp_of(&target).unwrap();
        let rewrite = || std::fs::write(&source, b"REWRITTEN").unwrap();
        let Copy::Failed { temp_left, .. } =
            copy_verified_between(&source, dst.path(), a.size, &a.hash, &deny, true, &rewrite)
        else {
            panic!("a changed original is rejected")
        };
        assert_eq!(mode_of(&dst.path().join(temp_left.unwrap())), 0o600);
        std::fs::write(&source, b"new bytes").unwrap();

        // Replace that fails after the copy (the swap is refused) with removal denied.
        let r = replace_one(&a, &source, dst.path(), "a.jpg", &stamp, &deny, &no_rename);
        assert_eq!(r.outcome, Outcome::WriteFailed);
        let left = dst.path().join(r.temp_left.unwrap());
        assert_eq!(
            mode_of(&left),
            0o644,
            "set from the old file only once verified"
        );
    }

    /// The final permissions are set through the open handle, not by path: a link substituted at
    /// the temporary name after the copy is verified must not lead to another file being changed.
    #[cfg(unix)]
    #[test]
    fn a_path_substituted_after_the_copy_never_changes_another_files_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let mode_of = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let outside = Scratch::new("exp-outside");
        let sentinel = outside.path().join("sentinel.txt");
        std::fs::write(&sentinel, b"not ours").unwrap();
        std::fs::set_permissions(&sentinel, std::fs::Permissions::from_mode(0o666)).unwrap();
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        let source = a.source.clone().unwrap();
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"old").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        let stamp = stamp_of(&target).unwrap();
        let swap = |temp: &Path| {
            std::fs::remove_file(temp).unwrap();
            std::os::unix::fs::symlink(&sentinel, temp).unwrap();
        };
        // The rename is refused so the substituted name is not published; only the permission
        // step is under test.
        let r = replace_one_hooked(
            &a,
            &source,
            dst.path(),
            "a.jpg",
            &stamp,
            &remove_file,
            &no_rename,
            &swap,
        );
        assert_eq!(r.outcome, Outcome::WriteFailed);
        assert_eq!(mode_of(&sentinel), 0o666, "another file's mode was changed");
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"not ours");
    }

    /// Setuid, setgid and sticky bits of the old file are not carried to the new one.
    #[cfg(unix)]
    #[test]
    fn replace_does_not_carry_special_mode_bits() {
        use std::os::unix::fs::PermissionsExt;
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"old").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o4755)).unwrap();
        let stamp = stamp_of(&target).unwrap();
        let source = a.source.clone().unwrap();
        let r = replace_one(
            &a,
            &source,
            dst.path(),
            "a.jpg",
            &stamp,
            &remove_file,
            &rename_file,
        );
        assert_eq!(r.outcome, Outcome::Replaced);
        let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode, 0o755);
    }

    #[test]
    fn replace_one_refuses_a_read_only_target_even_with_a_matching_stamp() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new");
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"old").unwrap();
        let mut perm = std::fs::metadata(&target).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&target, perm).unwrap();
        // Taken after the flag change (it alters the change time), so the stamp matches the
        // target both times replace_one checks it: only the read-only guard stands in the way.
        let stamp = stamp_of(&target).unwrap();
        let source = a.source.clone().unwrap();
        let r = replace_one(
            &a,
            &source,
            dst.path(),
            "a.jpg",
            &stamp,
            &remove_file,
            &rename_file,
        );
        assert_eq!(r.outcome, Outcome::WriteFailed);
        assert_eq!(r.temp_left, None);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(files_in(dst.path()), ["a.jpg"]);
        let mut perm = std::fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&target, perm).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_or_folder_at_the_name_is_never_replaced() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let outside = Scratch::new("exp-out");
        std::fs::write(outside.path().join("t"), b"target").unwrap();
        std::os::unix::fs::symlink(outside.path().join("t"), dst.path().join("l.jpg")).unwrap();
        std::fs::create_dir(dst.path().join("d.jpg")).unwrap();
        let l = item(1, src.path(), "l.jpg", b"x");
        let d = item(2, src.path(), "d.jpg", b"y");
        let items = [l, d];
        let pv = preview(&items, dst.path()).unwrap();
        assert!(pv
            .conflicts
            .iter()
            .all(|c| c.kind == ConflictKind::NotAFile));
        let r = replace_run(&items, dst.path(), &pv);
        assert_eq!(r.skipped, 2);
        assert_eq!(std::fs::read(outside.path().join("t")).unwrap(), b"target");
        assert!(dst.path().join("d.jpg").is_dir());
    }

    #[test]
    fn replace_without_a_preview_behaves_like_skip() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new");
        std::fs::write(dst.path().join("a.jpg"), b"old").unwrap();
        let r = go(std::slice::from_ref(&a), dst.path(), OnConflict::Replace);
        assert_eq!(r.results[0].outcome, Outcome::SkippedExists);
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"old");
    }

    #[test]
    fn a_same_size_file_with_a_preserved_time_is_not_replaced() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"old bytes").unwrap();
        let pv = preview(std::slice::from_ref(&a), dst.path()).unwrap();
        assert_eq!(pv.conflicts[0].kind, ConflictKind::Different);
        let mtime = std::fs::metadata(&target).unwrap().modified().unwrap();
        // Another program swaps in different bytes of the same length and restores the time.
        std::fs::write(&target, b"other byte").unwrap();
        std::fs::write(&target, b"theirs!!!").unwrap();
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(&target)
            .unwrap();
        f.set_modified(mtime).unwrap();
        drop(f);
        assert_eq!(std::fs::metadata(&target).unwrap().len(), 9);
        let r = replace_run(std::slice::from_ref(&a), dst.path(), &pv);
        assert_eq!(r.results[0].outcome, Outcome::SkippedChanged);
        assert_eq!(std::fs::read(&target).unwrap(), b"theirs!!!");
        assert_eq!(files_in(dst.path()), ["a.jpg"]);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_approved() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new");
        std::fs::write(dst.path().join("a.jpg"), b"old").unwrap();
        let mut pv = preview(std::slice::from_ref(&a), dst.path()).unwrap();
        pv.conflicts[0].stamp = None;
        assert!(pv.approved().is_empty());
        let r = replace_run(std::slice::from_ref(&a), dst.path(), &pv);
        assert_eq!(r.results[0].outcome, Outcome::SkippedExists);
        assert_eq!(std::fs::read(dst.path().join("a.jpg")).unwrap(), b"old");
    }

    #[test]
    fn a_file_swapped_in_at_the_name_while_it_is_read_gets_no_stamp() {
        let dst = Scratch::new("exp-dst");
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"approved bytes").unwrap();
        assert!(stamp_of(&target).is_some());
        // Another program moves the file away and creates a new one at the name mid-read.
        let stamp = stamp_of_with(&target, || {
            std::fs::rename(&target, dst.path().join("moved.jpg")).unwrap();
            std::fs::write(&target, b"approved bytes").unwrap();
        });
        assert!(stamp.is_none());
    }

    #[test]
    fn replace_leaves_a_file_swapped_in_after_the_preview_alone() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let a = item(1, src.path(), "a.jpg", b"new bytes");
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"old bytes").unwrap();
        let pv = preview(std::slice::from_ref(&a), dst.path()).unwrap();
        // A different file with identical contents and size takes the name after the preview.
        std::fs::rename(&target, dst.path().join("moved.jpg")).unwrap();
        std::fs::write(&target, b"old bytes").unwrap();
        let r = replace_run(std::slice::from_ref(&a), dst.path(), &pv);
        assert_eq!(r.results[0].outcome, Outcome::SkippedChanged);
        assert_eq!(std::fs::read(&target).unwrap(), b"old bytes");
    }

    #[test]
    fn an_in_place_write_with_a_restored_time_during_the_read_gets_no_stamp() {
        let dst = Scratch::new("exp-dst");
        let target = dst.path().join("a.jpg");
        std::fs::write(&target, b"approved bytes").unwrap();
        let mtime = std::fs::metadata(&target).unwrap().modified().unwrap();
        // Another program rewrites the same-length bytes in place and sets the time back, after
        // they were hashed. Length, identity and modified time all still match.
        let stamp = stamp_of_with(&target, || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(&target)
                .unwrap();
            (&f).write_all(b"changed  bytes").unwrap();
            f.set_modified(mtime).unwrap();
        });
        assert!(stamp.is_none());
    }

    #[test]
    fn an_unreadable_photo_does_not_claim_the_name_the_preview_gave_to_the_next() {
        let src = Scratch::new("exp-src");
        let dst = Scratch::new("exp-dst");
        let mut gone = item(1, src.path(), "a.jpg", b"x");
        gone.source = None;
        let b = item(2, src.path(), "a.jpg", b"new bytes");
        std::fs::write(dst.path().join("a.jpg"), b"old").unwrap();
        let items = [gone, b];
        let pv = preview(&items, dst.path()).unwrap();
        assert_eq!(pv.conflicts.len(), 1);
        let r = replace_run(&items, dst.path(), &pv);
        assert_eq!(r.results[0].outcome, Outcome::SourceUnavailable);
        assert_eq!(r.results[1].outcome, Outcome::Replaced);
        assert_eq!(
            std::fs::read(dst.path().join("a.jpg")).unwrap(),
            b"new bytes"
        );
    }
}
