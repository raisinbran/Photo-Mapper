//! Restoring a library from a backup, without ever discarding the current one.
//!
//! Restoring happens in two steps because the library is open while the app runs. Choosing a
//! backup only *stages* it: the backup is opened read-only, checked, rewritten by SQLite into a
//! temporary file, brought up to the current schema and read through the app's own catalog code,
//! and only then published as `restore-pending.sqlite3`. The next time the app starts, after it
//! took the library's exclusive lock and before the library is opened, `apply_pending` runs a
//! journalled swap: the current database and its WAL and shared-memory files are moved together
//! into a new `previous-<time>` folder and the staged copy is put in place. The journal records
//! the folder before the first move, so a start after an interruption resumes the same swap and
//! the old database never ends up separated from its WAL. Nothing is deleted. If anything about
//! the file state is uncertain, the start stops with a message and the next start tries again.

use crate::db::Store;
use crate::export::{failure_message, hard_link, place_with, Temp};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::io::{ErrorKind, Write};
use std::path::Path;

pub const PENDING: &str = "restore-pending.sqlite3";
pub const JOURNAL: &str = "restore-journal";
const LIBRARY: &str = "library.sqlite3";
/// The database and the side files SQLite keeps for it while it is open.
const FILES: [&str; 4] = [
    "library.sqlite3",
    "library.sqlite3-wal",
    "library.sqlite3-shm",
    "library.sqlite3-journal",
];

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    pub photos: i64,
    /// Base name of a temporary copy of the backup that could not be removed from the folder.
    pub temp_left: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub photos: i64,
    /// Name of the folder (inside the library folder) that now holds the previous library.
    pub previous: Option<String>,
}

/// The current UTC time as `YYYYMMDDTHHMMSSZ`, from SQLite so no date library is needed.
pub fn now_stamp() -> String {
    Connection::open_in_memory()
        .and_then(|c| c.query_row("SELECT strftime('%Y%m%dT%H%M%SZ', 'now')", [], |r| r.get(0)))
        .unwrap_or_else(|_| "unknown-time".to_string())
}

/// What the Settings screen shows about restoring.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreState {
    /// A backup waiting to replace the library at the next start.
    pub staged: Option<Staged>,
    /// A restore that was applied at this start.
    pub applied: Option<Applied>,
}

const NOT_A_BACKUP: &str = "That file is not a Photo Mapper library backup.";

/// Quick read-only look at a chosen file: a sound SQLite file from this or an older app version
/// that has a photo table. Says nothing about whether its contents are usable; see `validate`.
fn look(path: &Path) -> Result<(), String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| NOT_A_BACKUP.to_string())?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|_| NOT_A_BACKUP.to_string())?;
    if check != "ok" {
        return Err("That backup failed its integrity check and was not used.".into());
    }
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if version > crate::db::SCHEMA_VERSION {
        return Err("That backup was made by a newer version of the app.".into());
    }
    if version < 2 {
        return Err("That file is not a Photo Mapper library backup with photos.".into());
    }
    conn.query_row("SELECT count(*) FROM photo", [], |r| r.get::<_, i64>(0))
        .map_err(|_| NOT_A_BACKUP.to_string())?;
    Ok(())
}

/// The tables and indexes of a library with whitespace normalised, for exact comparison.
fn schema_of(conn: &Connection) -> rusqlite::Result<Vec<(String, String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT type, name, coalesce(sql, '') FROM sqlite_master
         WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name",
    )?;
    let rows = stmt.query_map([], |r| {
        let sql: String = r.get(2)?;
        Ok((
            r.get(0)?,
            r.get(1)?,
            sql.split_whitespace().collect::<Vec<_>>().join(" "),
        ))
    })?;
    rows.collect()
}

/// What a library at the current version looks like, built from the app's own migrations.
fn current_schema() -> rusqlite::Result<Vec<(String, String, String)>> {
    let conn = Connection::open_in_memory()?;
    for step in crate::db::MIGRATIONS {
        conn.execute_batch(step)?;
    }
    schema_of(&conn)
}

/// Opens `path` with the app's own library code, which brings an older schema up to date, and
/// reads everything the app reads at start. Only for files this app owns (the staged copy): it
/// may write the migration. Returns the photo count.
fn validate(path: &Path) -> Result<i64, String> {
    let store = Store::open(path)
        .map_err(|_| "That backup could not be opened as a library.".to_string())?;
    let bad = |_| "That backup is not a usable Photo Mapper library.".to_string();
    let counts = store.catalog_counts().map_err(bad)?;
    let photos = store.all_photos().map_err(bad)?;
    let files = store.photo_files().map_err(bad)?;
    store.online_maps().map_err(bad)?;
    store.groups().map_err(|_| {
        "That backup's projects or tags are unreadable and it was not used.".to_string()
    })?;
    store
        .check_drawings()
        .map_err(|_| "That backup's drawings are unreadable and it was not used.".to_string())?;
    store
        .print_sets()
        .map_err(|_| "That backup's sheet sets are unreadable and it was not used.".to_string())?;
    // Every table the app needs, and no photo pointing at a source folder that is not there.
    let bad_sql =
        |_: rusqlite::Error| "That backup is not a usable Photo Mapper library.".to_string();
    let conn = store.conn();
    for table in ["meta", "anchor", "source_root", "photo", "setting"] {
        let found: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .map_err(bad_sql)?;
        if found != 1 {
            return Err("That backup is missing parts of a Photo Mapper library.".into());
        }
    }
    let broken: i64 = conn
        .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
            r.get(0)
        })
        .map_err(bad_sql)?;
    if broken != 0 {
        return Err(
            "That backup links to photos or source folders it does not have and was not used."
                .into(),
        );
    }
    // The migrated copy is checked again, including CHECK and NOT NULL constraints, and its
    // schema must be exactly the current one (so unique keys and constraints the app relies on exist).
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(bad_sql)?;
    if integrity != "ok" {
        return Err("That backup failed its integrity check and was not used.".into());
    }
    if schema_of(conn).map_err(bad_sql)? != current_schema().map_err(bad_sql)? {
        return Err(
            "That backup's database layout does not match this app's and was not used.".into(),
        );
    }
    let total = counts.total;
    if photos.len() as i64 != total || files.len() as i64 != total {
        return Err("That backup's photo records are inconsistent and it was not used.".into());
    }
    Ok(total)
}

/// Removes the WAL and shared-memory files SQLite may have left beside one of our own files.
fn remove_side_files(path: &Path) {
    for suffix in ["-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        let _ = std::fs::remove_file(std::path::PathBuf::from(name));
    }
}

/// Leaves one of our own staged files as a single self-contained file: no WAL mode, no side
/// files, so merely looking at it later creates nothing in the library folder.
fn settle(path: &Path) -> Result<(), String> {
    {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.pragma_update(None, "journal_mode", "DELETE")
            .map_err(|e| e.to_string())?;
    }
    remove_side_files(path);
    Ok(())
}

/// Present from just before a restore's journal is removed until online maps have been turned off
/// in the restored library.
const CONSENT_MARKER: &str = "restore-consent-reset";

fn write_consent_marker(dir: &Path) -> Result<(), String> {
    let path = dir.join(CONSENT_MARKER);
    if present(&path)? {
        return Ok(());
    }
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("Could not write the restore marker: {e}"))?;
    file.sync_all().map_err(|e| e.to_string())?;
    sync_dir(dir)
}

/// Turns online maps off in the restored library, then removes the marker. Safe to repeat.
fn finish_consent_reset(dir: &Path) -> Result<(), String> {
    let library = dir.join(LIBRARY);
    withdraw_consent(&library)?;
    settle(&library)?;
    std::fs::remove_file(dir.join(CONSENT_MARKER))
        .map_err(|e| format!("Could not remove the restore marker: {e}"))?;
    sync_dir(dir)
}

/// A backup carries the consent of the library it came from, perhaps another person's or machine's.
/// The staged copy comes back with online maps off, so the person must opt in again here. Its file
/// stamps are cleared too: they describe the files of the profile that made the backup, and a
/// restored library must re-read and re-hash each original rather than trust a stamp on trust.
/// Done on the copy, before it is published; the backup file itself is never modified.
fn withdraw_consent(path: &Path) -> Result<(), String> {
    Store::open(path)
        .and_then(|store| {
            store.set_online_scope(crate::tiles::Scope::Off)?;
            store.clear_file_stamps()
        })
        .map_err(|_| "That backup could not be prepared for restore.".to_string())
}

/// The backup staged in `dir`, if any, with its photo count.
pub fn staged(dir: &Path) -> Option<Staged> {
    let path = dir.join(PENDING);
    if !path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let photos = conn
        .query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
        .ok()?;
    Some(Staged {
        photos,
        temp_left: None,
    })
}

/// Verifies `backup` and stages it for the next start. Refuses if a restore is already staged.
pub fn stage(dir: &Path, backup: &Path) -> Result<Staged, String> {
    stage_with(dir, backup, &|p| std::fs::remove_file(p))
}

pub fn stage_with(
    dir: &Path,
    backup: &Path,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<Staged, String> {
    if dir.join(PENDING).symlink_metadata().is_ok() {
        return Err("A restore is already waiting for the next start. Discard it first.".into());
    }
    look(backup)?;
    let mut temp =
        Temp::create(dir).map_err(|e| format!("Could not write to the library folder: {e}"))?;
    temp.release();
    match stage_copy(dir, backup, &mut temp, remove) {
        Ok(staged) => Ok(staged),
        Err(message) => {
            remove_side_files(&temp.path);
            Err(failure_message(&mut temp, remove, message))
        }
    }
}

fn stage_copy(
    dir: &Path,
    backup: &Path,
    temp: &mut Temp,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<Staged, String> {
    {
        // SQLite writes a clean single-file copy; the backup file itself is never modified.
        let source = Connection::open_with_flags(backup, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        let target = temp
            .path
            .to_str()
            .ok_or("The library folder name cannot be used.")?;
        source
            .execute("VACUUM INTO ?1", [target])
            .map_err(|e| format!("The backup could not be copied: {e}"))?;
    }
    // Brought up to the current schema and read like the app reads a library, before publishing.
    let photos = validate(&temp.path)?;
    withdraw_consent(&temp.path)?;
    settle(&temp.path)?;
    match place_with(&temp.path, &dir.join(PENDING), hard_link, remove) {
        Ok(removed) => {
            temp.armed = false;
            Ok(Staged {
                photos,
                temp_left: (!removed).then(|| {
                    temp.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
            })
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            Err("A restore is already waiting for the next start. Discard it first.".into())
        }
        Err(_) => Err("The library folder's file system cannot hold the restore safely.".into()),
    }
}

/// Removes a staged restore. The current library is not touched.
pub fn discard(dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(dir.join(PENDING)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("The staged restore could not be removed: {e}")),
    }
}

/// Counts file system steps so a test can stop the swap after any one of them.
pub struct Fault {
    stop_after: Option<usize>,
    done: usize,
}

impl Fault {
    pub fn none() -> Fault {
        Fault {
            stop_after: None,
            done: 0,
        }
    }

    #[cfg(test)]
    fn after(n: usize) -> Fault {
        Fault {
            stop_after: Some(n),
            done: 0,
        }
    }

    fn step(&mut self) -> Result<(), String> {
        if self.stop_after == Some(self.done) {
            return Err("interrupted".into());
        }
        self.done += 1;
        Ok(())
    }
}

/// Whether a regular file is at `path`. A link, a folder or anything else there is an error, and
/// so is a failed check: neither is treated as "absent", and nothing is opened or moved through it.
fn present(path: &Path) -> Result<bool, String> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(true),
        Ok(_) => Err(format!("{name} is not a regular file.")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("Could not check {name}: {e}")),
    }
}

/// A real folder: not a link to one.
fn real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

/// Flushes a directory's entries to disk where the platform supports it (Unix). Failures are
/// reported, not ignored. On other platforms this does nothing; see the docs for what is verified.
fn sync_dir(dir: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        std::fs::File::open(dir)
            .and_then(|f| f.sync_all())
            .map_err(|e| format!("Could not flush the library folder to disk: {e}"))
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

fn sha256_of(path: &Path) -> Result<String, String> {
    let read_err = |e: std::io::Error| format!("Could not read a file for checking: {e}");
    let file = std::fs::File::open(path).map_err(read_err)?;
    crate::metadata::content_hash(file)
        .map(|(hex, _)| hex)
        .map_err(read_err)
}

/// What the journal records before anything moves: where the old library goes, which of its files
/// exist, and the identity of the staged copy that will replace it.
#[derive(Debug, PartialEq)]
struct Journal {
    holder: String,
    originals: Vec<String>,
    staged_sha256: String,
}

const JOURNAL_HEADER: &str = "photo-mapper-restore-journal 1";

impl Journal {
    fn to_text(&self) -> String {
        let mut t = format!("{JOURNAL_HEADER}\nholder={}\n", self.holder);
        for name in &self.originals {
            t.push_str(&format!("original={name}\n"));
        }
        t.push_str(&format!("staged-sha256={}\n", self.staged_sha256));
        t
    }

    #[allow(clippy::question_mark)] // the early returns here are the strict-format checks
    fn parse(text: &str) -> Option<Journal> {
        let mut lines = text.lines();
        if lines.next()? != JOURNAL_HEADER {
            return None;
        }
        let holder = lines.next()?.strip_prefix("holder=")?.to_string();
        let plain = holder.starts_with("previous-")
            && !holder.contains(['/', '\\'])
            && !holder.contains("..");
        let mut originals: Vec<String> = Vec::new();
        let mut sha = None;
        for line in lines {
            if let Some(name) = line.strip_prefix("original=") {
                if !FILES.contains(&name) || originals.iter().any(|o| o == name) {
                    return None;
                }
                originals.push(name.to_string());
            } else if let Some(hex) = line.strip_prefix("staged-sha256=") {
                let hex_ok = hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit());
                if sha.is_some() || !hex_ok {
                    return None;
                }
                sha = Some(hex.to_string());
            } else {
                return None;
            }
        }
        plain.then_some(Journal {
            holder,
            originals,
            staged_sha256: sha?,
        })
    }
}

/// `path` is a regular file, not a link or a folder. A failed check is an error, not "no".
fn is_regular_file(path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(m) => Ok(m.file_type().is_file()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("Could not check a file: {e}")),
    }
}

/// The previous-library folder holds only files the journal recorded, each a regular file if
/// present. Anything else means the state is not the one that was journalled.
fn check_holder(holder: &Path, holder_name: &str, originals: &[String]) -> Result<(), String> {
    let entries =
        std::fs::read_dir(holder).map_err(|e| format!("Could not read {holder_name}: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Could not read {holder_name}: {e}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !originals.contains(&name) {
            return Err(format!(
                "{holder_name} holds {name}, which the journal did not record."
            ));
        }
        if !is_regular_file(&entry.path())? {
            return Err(format!("{name} in {holder_name} is not a regular file."));
        }
    }
    Ok(())
}

/// Run at start, with the library lock held and before the library is opened. With a staged
/// restore (or a journalled swap that an earlier start did not finish) moves the current library
/// aside and puts the staged one in its place; with neither, does nothing. Errors stop the start;
/// the journal stays so the next start resumes, and no file is ever deleted.
pub fn apply_pending(dir: &Path, stamp: &str) -> Result<Option<Applied>, String> {
    apply_with(dir, stamp, &mut Fault::none())
}

fn apply_with(dir: &Path, stamp: &str, fault: &mut Fault) -> Result<Option<Applied>, String> {
    let journal_path = dir.join(JOURNAL);
    let pending = dir.join(PENDING);
    if !present(&journal_path)? && present(&dir.join(CONSENT_MARKER))? {
        // A restore finished its swap but stopped before turning online maps off.
        finish_consent_reset(dir)?;
    }
    let journal = if present(&journal_path)? {
        let text = std::fs::read_to_string(&journal_path)
            .map_err(|e| format!("Could not read the restore journal: {e}"))?;
        Journal::parse(&text)
            .ok_or("The restore journal is not understood; nothing was changed.")?
    } else {
        if !present(&pending)? {
            return Ok(None);
        }
        validate(&pending)?;
        // A copy staged by an older version may still carry consent; reset it before the journal
        // records the checksum, so a resume sees the same bytes.
        withdraw_consent(&pending)?;
        settle(&pending)?;
        let mut originals = Vec::new();
        for name in FILES {
            if present(&dir.join(name))? {
                originals.push(name.to_string());
            }
        }
        let journal = Journal {
            holder: new_holder(dir, stamp, fault)?,
            originals,
            staged_sha256: sha256_of(&pending)?,
        };
        write_journal(dir, &journal_path, &journal)?;
        fault.step()?;
        journal
    };
    let holder_name = journal.holder.clone();
    let holder = dir.join(&holder_name);
    let finish = |e: String| {
        format!(
            "{e} Nothing was deleted by the restore. It will resume at the next start; look in the \
             library folder and in {holder_name} for the previous library's files."
        )
    };
    // The folder was created before the journal existed; it is never recreated here.
    if !real_dir(&holder) {
        return Err(finish(format!(
            "The previous-library folder {holder_name} is missing."
        )));
    }
    let library = dir.join(LIBRARY);
    check_holder(&holder, &holder_name, &journal.originals).map_err(finish)?;

    if present(&pending).map_err(finish)? {
        // Not installed yet: the staged file must be the one that was journalled.
        if sha256_of(&pending).map_err(finish)? != journal.staged_sha256 {
            return Err(finish(
                "The staged restore is not the one that was journalled.".into(),
            ));
        }
        // Each original file is in exactly one place; database, WAL and shared memory move
        // together, in this order, resuming where an earlier start stopped.
        for name in FILES {
            let (from, to) = (dir.join(name), holder.join(name));
            let in_dir = present(&from).map_err(finish)?;
            let in_holder = present(&to).map_err(finish)?;
            let expected = journal.originals.iter().any(|o| o == name);
            match (expected, in_dir, in_holder) {
                (true, true, false) => {
                    std::fs::rename(&from, &to)
                        .map_err(|e| finish(format!("Could not move {name} aside: {e}")))?;
                    sync_dir(dir)
                        .and_then(|_| sync_dir(&holder))
                        .map_err(finish)?;
                    fault.step().map_err(finish)?;
                }
                (true, false, true) | (false, false, false) => {}
                (true, true, true) => {
                    return Err(finish(format!(
                        "{name} exists both in the library folder and in {holder_name}."
                    )))
                }
                (true, false, false) => {
                    return Err(finish(format!(
                        "{name} is missing from both the library folder and {holder_name}."
                    )))
                }
                (false, _, _) => {
                    return Err(finish(format!(
                        "{name} appeared that the journal did not expect."
                    )))
                }
            }
        }
        std::fs::rename(&pending, &library)
            .map_err(|e| finish(format!("Could not put the restored library in place: {e}")))?;
        sync_dir(dir)
            .and_then(|_| sync_dir(&holder))
            .map_err(finish)?;
        fault.step().map_err(finish)?;
    } else {
        // Installed by an earlier start; verified below, like a swap finished just now.
    }
    // Both ways in: the restored library is a regular file with the journalled checksum, has no
    // WAL or shared-memory file beside it, every recorded old file is a regular file in the
    // previous folder, nothing else is there, and both folders are flushed.
    let in_place = present(&library).map_err(finish)?
        && sha256_of(&library).map_err(finish)? == journal.staged_sha256;
    if !in_place {
        return Err(finish(
            "The staged restore is gone but the restored library is not in place.".into(),
        ));
    }
    for side in FILES.iter().skip(1) {
        if present(&dir.join(side)).map_err(finish)? {
            return Err(finish(format!(
                "{side} appeared next to the restored library, which nothing has opened yet."
            )));
        }
    }
    for name in &journal.originals {
        if !present(&holder.join(name)).map_err(finish)? {
            return Err(finish(format!("{name} is missing from {holder_name}.")));
        }
    }
    check_holder(&holder, &holder_name, &journal.originals).map_err(finish)?;
    sync_dir(dir)
        .and_then(|_| sync_dir(&holder))
        .map_err(finish)?;
    // Consent never comes across a restore. The staged copy was reset before it was journalled,
    // but one journalled by an older version still says "on", and the checks above pin the
    // library to those exact bytes. So the reset follows them, and this marker, synced before the
    // journal goes, makes it a recoverable step: whatever happens next, a later start sees either
    // the journal or the marker, and the reset is repeated until it has been done.
    write_consent_marker(dir).map_err(finish)?;
    std::fs::remove_file(&journal_path)
        .map_err(|e| finish(format!("Could not finish the restore journal: {e}")))?;
    sync_dir(dir).map_err(finish)?;
    fault.step().map_err(finish)?;

    finish_consent_reset(dir).map_err(|e| {
        format!("The restore finished, but online maps could not be turned off in the restored library: {e}")
    })?;

    let photos = {
        let conn = Connection::open_with_flags(&library, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        conn.query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
            .map_err(|e| e.to_string())?
    };
    let kept = match std::fs::remove_dir(&holder) {
        Ok(()) => None, // empty: there was no previous library
        Err(_) => Some(holder_name),
    };
    Ok(Some(Applied {
        photos,
        previous: kept,
    }))
}

/// Creates a fresh `previous-<stamp>` folder; a name that exists is never reused.
fn new_holder(dir: &Path, stamp: &str, fault: &mut Fault) -> Result<String, String> {
    for n in 1..1000 {
        let name = if n == 1 {
            format!("previous-{stamp}")
        } else {
            format!("previous-{stamp}-{n}")
        };
        match std::fs::create_dir(dir.join(&name)) {
            Ok(()) => {
                fault.step()?;
                return Ok(name);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not prepare the restore: {e}")),
        }
    }
    Err("Could not prepare the restore: too many previous libraries.".into())
}

/// Writes the journal to a synced temporary file and publishes it without replacing anything.
fn write_journal(dir: &Path, journal_path: &Path, journal: &Journal) -> Result<(), String> {
    let mut temp =
        Temp::create(dir).map_err(|e| format!("Could not write the restore journal: {e}"))?;
    temp.release();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(&temp.path)
        .map_err(|e| e.to_string())?;
    file.write_all(journal.to_text().as_bytes())
        .map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    let removed = place_with(&temp.path, journal_path, hard_link, |p| {
        std::fs::remove_file(p)
    })
    .map_err(|e| format!("Could not write the restore journal: {e}"))?;
    temp.armed = !removed; // a leftover temporary name is removed on drop; nothing else is touched
    sync_dir(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup;
    use crate::catalog::{Gps, NewPhoto};
    use crate::test_support::Scratch;
    use std::path::PathBuf;
    use std::sync::Mutex;

    fn photo(i: usize) -> NewPhoto {
        NewPhoto {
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
        }
    }

    fn fill(store: &mut Store, n: usize) {
        let root = store.add_root("src", "/tmp/pm-restore-test").unwrap();
        let photos: Vec<NewPhoto> = (0..n).map(photo).collect();
        store.import_batch(root, &photos).unwrap();
    }

    /// A library folder holding `n` photos as a crashed app leaves it: the database file plus a
    /// WAL and shared-memory file that hold the newest rows. Made by copying the files of a live
    /// library, so the copies stay on disk when that library closes cleanly.
    fn crash_image(dir: &Path, n: usize) {
        let live_dir = Scratch::new("rs-live");
        let mut live = Store::open(&live_dir.path().join(LIBRARY)).unwrap();
        fill(&mut live, n);
        for name in FILES {
            if live_dir.path().join(name).exists() {
                std::fs::copy(live_dir.path().join(name), dir.join(name)).unwrap();
            }
        }
        drop(live);
        // The database file alone does not hold the rows; they are in the WAL.
        let alone = Scratch::new("rs-alone");
        std::fs::copy(dir.join(LIBRARY), alone.path().join(LIBRARY)).unwrap();
        let rows = Connection::open(alone.path().join(LIBRARY))
            .and_then(|c| c.query_row("SELECT count(*) FROM photo", [], |r| r.get::<_, i64>(0)))
            .unwrap_or(0);
        assert!(
            rows < n as i64,
            "the rows must live in the WAL for this test to mean anything"
        );
    }

    fn backup_of(n: usize, into: &Path) -> PathBuf {
        let lib = Scratch::new("rs-bk-src");
        let mut store = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut store, n);
        let store = Mutex::new(store);
        let info = backup::create(&store, into).unwrap();
        into.join(info.file_name)
    }

    fn count(path: &Path) -> i64 {
        Store::open(path).unwrap().catalog_counts().unwrap().total
    }

    fn holders(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_dir())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn staging_verifies_copies_and_leaves_the_backup_and_library_untouched() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        let before = std::fs::read(&file).unwrap();
        let mut live = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut live, 1);
        let s = stage(lib.path(), &file).unwrap();
        assert_eq!((s.photos, s.temp_left), (3, None));
        assert_eq!(staged(lib.path()).map(|s| s.photos), Some(3));
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(live.catalog_counts().unwrap().total, 1);
        assert!(stage(lib.path(), &file)
            .unwrap_err()
            .contains("already waiting"));
        assert_eq!(staged(lib.path()).map(|s| s.photos), Some(3));
        // No temporary or side files of the staged copy are left in the library folder.
        let stray: Vec<String> = std::fs::read_dir(lib.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with('.') || n.starts_with("restore-pending.sqlite3-"))
            .collect();
        assert!(stray.is_empty(), "{stray:?}");
        discard(lib.path()).unwrap();
        assert!(staged(lib.path()).is_none());
        discard(lib.path()).unwrap();
    }

    #[test]
    fn bad_files_are_rejected_and_nothing_is_staged() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let junk = bk.path().join("junk.sqlite3");
        std::fs::write(&junk, b"definitely not sqlite").unwrap();
        assert!(stage(lib.path(), &junk).is_err());
        assert!(stage(lib.path(), &bk.path().join("missing.sqlite3")).is_err());
        let other = bk.path().join("other.sqlite3");
        Connection::open(&other)
            .unwrap()
            .execute_batch("CREATE TABLE t (x INTEGER);")
            .unwrap();
        assert!(stage(lib.path(), &other).is_err());
        let newer = bk.path().join("newer.sqlite3");
        let c = Connection::open(&newer).unwrap();
        c.execute_batch("CREATE TABLE photo (x INTEGER);").unwrap();
        c.pragma_update(None, "user_version", crate::db::SCHEMA_VERSION + 1)
            .unwrap();
        drop(c);
        assert!(stage(lib.path(), &newer).unwrap_err().contains("newer"));
        assert!(std::fs::read_dir(lib.path()).unwrap().next().is_none());
    }

    #[test]
    fn a_fabricated_database_with_the_right_version_and_a_photo_table_is_rejected() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let mut live = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut live, 2);
        let fake = bk.path().join("fake.sqlite3");
        let c = Connection::open(&fake).unwrap();
        c.execute_batch("CREATE TABLE photo (x INTEGER);").unwrap();
        c.pragma_update(None, "user_version", crate::db::SCHEMA_VERSION)
            .unwrap();
        drop(c);
        let err = stage(lib.path(), &fake).unwrap_err();
        assert!(
            err.contains("not a usable") || err.contains("could not be opened"),
            "{err}"
        );
        assert!(staged(lib.path()).is_none());
        assert_eq!(live.catalog_counts().unwrap().total, 2);
        let leftovers: Vec<_> = std::fs::read_dir(lib.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with("library.sqlite3"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn a_valid_older_schema_is_migrated_in_the_staged_copy() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let old = bk.path().join("v2.sqlite3");
        let c = Connection::open(&old).unwrap();
        c.execute_batch(crate::db::MIGRATIONS[0]).unwrap();
        c.execute_batch(crate::db::MIGRATIONS[1]).unwrap();
        c.execute(
            "INSERT INTO source_root (label, path) VALUES ('s', '/tmp/x')",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO photo (root_id, rel_path, size_bytes, content_hash, gps_state, lat, lon)
             VALUES (1, 'a.jpg', 10, 'h', 'located', 1.0, 2.0)",
            [],
        )
        .unwrap();
        c.pragma_update(None, "user_version", 2).unwrap();
        drop(c);
        let s = stage(lib.path(), &old).unwrap();
        assert_eq!(s.photos, 1);
        let applied = apply_pending(lib.path(), "t").unwrap().unwrap();
        assert_eq!(applied.photos, 1);
        let store = Store::open(&lib.path().join(LIBRARY)).unwrap();
        assert_eq!(store.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
    }

    #[test]
    fn staging_reports_a_temporary_copy_it_could_not_remove_on_success_and_on_failure() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(2, bk.path());
        let stuck = |_: &Path| Err(std::io::Error::from(ErrorKind::PermissionDenied));
        let s = stage_with(lib.path(), &file, &stuck).unwrap();
        let left = s.temp_left.expect("the leftover is named");
        assert!(left.starts_with(".pm-export-") && lib.path().join(&left).exists());
        discard(lib.path()).unwrap();
        std::fs::remove_file(lib.path().join(&left)).unwrap();

        let fake = bk.path().join("fake.sqlite3");
        let c = Connection::open(&fake).unwrap();
        c.execute_batch("CREATE TABLE photo (x INTEGER);").unwrap();
        c.pragma_update(None, "user_version", crate::db::SCHEMA_VERSION)
            .unwrap();
        drop(c);
        let err = stage_with(lib.path(), &fake, &stuck).unwrap_err();
        let named = std::fs::read_dir(lib.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with(".pm-export-"))
            .expect("the failed attempt left its temporary file");
        assert!(err.contains("may remain") && err.contains(&named), "{err}");
        // Confirmed gone: no warning.
        let gone = |_: &Path| Err(std::io::Error::from(ErrorKind::NotFound));
        assert!(!stage_with(lib.path(), &fake, &gone)
            .unwrap_err()
            .contains("may remain"));
    }

    #[test]
    fn applying_moves_the_database_and_its_wal_aside_together_and_keeps_every_row() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(4, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        let wal_bytes = std::fs::read(lib.path().join("library.sqlite3-wal")).unwrap();
        let applied = apply_pending(lib.path(), "20261207T010203Z")
            .unwrap()
            .unwrap();
        assert_eq!(applied.photos, 4);
        let previous = applied.previous.unwrap();
        assert_eq!(previous, "previous-20261207T010203Z");
        assert_eq!(count(&lib.path().join(LIBRARY)), 4);
        assert!(!lib.path().join(PENDING).exists() && !lib.path().join(JOURNAL).exists());
        let held = lib.path().join(&previous);
        assert_eq!(
            std::fs::read(held.join("library.sqlite3-wal")).unwrap(),
            wal_bytes
        );
        assert_eq!(count(&held.join(LIBRARY)), 2);
    }

    /// A backup carries the setting of the library it came from. Restoring it must not turn online
    /// maps on: the person never agreed to disclose this library's area from this profile.
    #[test]
    fn restoring_a_backup_with_online_maps_on_comes_back_with_them_off() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let src = Scratch::new("rs-bk-src");
        let mut store = Store::open(&src.path().join(LIBRARY)).unwrap();
        fill(&mut store, 2);
        store.set_online_scope(crate::tiles::Scope::All).unwrap();
        let store = Mutex::new(store);
        let file = bk
            .path()
            .join(backup::create(&store, bk.path()).unwrap().file_name);
        assert!(
            Store::open(&file).unwrap().online_maps().unwrap(),
            "fixture must carry consent"
        );
        let before = std::fs::read(&file).unwrap();
        // The restoring profile has its own library, with online maps on or off.
        let live = Store::open(&lib.path().join(LIBRARY)).unwrap();
        live.set_online_scope(crate::tiles::Scope::All).unwrap();
        drop(live);
        stage(lib.path(), &file).unwrap();
        assert!(!Store::open(&lib.path().join(PENDING))
            .unwrap()
            .online_maps()
            .unwrap());
        apply_pending(lib.path(), "20261209T000000Z")
            .unwrap()
            .unwrap();
        let restored = Store::open(&lib.path().join(LIBRARY)).unwrap();
        assert_eq!(restored.catalog_counts().unwrap().total, 2);
        assert!(
            !restored.online_maps().unwrap(),
            "restored library kept consent"
        );
        assert_eq!(
            std::fs::read(&file).unwrap(),
            before,
            "the backup file must stay untouched"
        );
    }

    /// A library with one photo whose recorded stamp matches the file really at its path but whose
    /// recorded content hash does not: an unchecked stamp makes the library trust that file.
    fn stamped_library(lib: &Path, src: &Path) -> (Store, crate::catalog::PhotoFile) {
        let file = src.join("x.jpg");
        std::fs::write(&file, b"AAAA").unwrap();
        let stamp = crate::import::file_stamp(&std::fs::File::open(&file).unwrap());
        assert!(stamp.is_some());
        let mut store = Store::open(&lib.join(LIBRARY)).unwrap();
        let root = store
            .add_root("src", std::fs::canonicalize(src).unwrap().to_str().unwrap())
            .unwrap();
        let mut p = photo(0);
        p.rel_path = "x.jpg".into();
        p.size_bytes = 4;
        p.content_hash = crate::metadata::content_hash(&b"BBBB"[..]).unwrap().0;
        p.stamp = stamp;
        store.import_batch(root, &[p]).unwrap();
        let f = store.photo_files().unwrap().remove(0);
        assert_eq!(f.stamp, stamp);
        (store, f)
    }

    /// Stamps in a backup describe the files of the profile that made it. A restored library must
    /// re-read and re-hash each original, not trust a stamp that happens to match.
    #[test]
    fn a_restored_library_does_not_trust_recorded_file_stamps() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let src = Scratch::new("rs-bk-src");
        let src_lib = Scratch::new("rs-bk-lib");
        let (store, _) = stamped_library(src_lib.path(), src.path());
        // The fixture is meaningful: the library it came from trusts the stamp.
        let store = Mutex::new(store);
        crate::import::check_files(&store).unwrap();
        assert!(store.lock().unwrap().photo_files().unwrap()[0].present);
        let file = bk
            .path()
            .join(backup::create(&store, bk.path()).unwrap().file_name);
        let before = std::fs::read(&file).unwrap();
        stage(lib.path(), &file).unwrap();
        let staged = Store::open(&lib.path().join(PENDING)).unwrap();
        assert_eq!(staged.photo_files().unwrap()[0].stamp, None);
        drop(staged);
        assert_eq!(std::fs::read(&file).unwrap(), before, "backup untouched");
        apply_pending(lib.path(), "20261209T000000Z").unwrap();
        let restored = Mutex::new(Store::open(&lib.path().join(LIBRARY)).unwrap());
        assert_eq!(
            restored.lock().unwrap().photo_files().unwrap()[0].stamp,
            None
        );
        crate::import::check_files(&restored).unwrap();
        assert!(
            !restored.lock().unwrap().photo_files().unwrap()[0].present,
            "the file at the path does not have the recorded content"
        );
    }

    /// A copy staged by an older version, or a swap it journalled, still carries stamps. They are
    /// cleared whichever way it is finished, at any interruption.
    #[test]
    fn legacy_staged_copies_and_journals_lose_their_stamps_too() {
        for stop in (0..8).map(Some).chain([None]) {
            let lib = Scratch::new("rs-lib");
            let bk = Scratch::new("rs-bk");
            let src = Scratch::new("rs-bk-src");
            let src_lib = Scratch::new("rs-bk-lib");
            let (store, _) = stamped_library(src_lib.path(), src.path());
            let store = Mutex::new(store);
            let file = bk
                .path()
                .join(backup::create(&store, bk.path()).unwrap().file_name);
            crash_image(lib.path(), 1);
            stage(lib.path(), &file).unwrap();
            {
                // As an older version left it: stamps still recorded.
                let pending = lib.path().join(PENDING);
                let conn = Connection::open(&pending).unwrap();
                conn.execute("UPDATE photo SET file_stamp = 42", [])
                    .unwrap();
                drop(conn);
                settle(&pending).unwrap();
            }
            if let Some(n) = stop {
                let _ = apply_with(lib.path(), "20261209T000000Z", &mut Fault::after(n));
            }
            apply_pending(lib.path(), "20261209T000000Z").unwrap();
            let restored = Store::open(&lib.path().join(LIBRARY)).unwrap();
            assert_eq!(
                restored.photo_files().unwrap()[0].stamp,
                None,
                "stop {stop:?}"
            );
        }
    }

    /// A copy staged by an older version still says "on". Applying it must come up with maps off,
    /// both on a fresh apply and when an interrupted apply is resumed.
    #[test]
    fn a_legacy_staged_copy_with_consent_on_is_applied_with_maps_off() {
        for stop in (0..8).map(Some).chain([None]) {
            let lib = Scratch::new("rs-lib");
            let bk = Scratch::new("rs-bk");
            let file = backup_of(2, bk.path());
            crash_image(lib.path(), 1);
            stage(lib.path(), &file).unwrap();
            {
                let legacy = Store::open(&lib.path().join(PENDING)).unwrap();
                legacy
                    .set_online_scope(crate::tiles::Scope::Street)
                    .unwrap();
            }
            settle(&lib.path().join(PENDING)).unwrap();
            assert!(Store::open(&lib.path().join(PENDING))
                .unwrap()
                .online_maps()
                .unwrap());
            if let Some(n) = stop {
                let mut fault = Fault::after(n);
                // Later stops are past the last step and simply complete.
                let _ = apply_with(lib.path(), "20261209T000000Z", &mut fault);
            }
            apply_pending(lib.path(), "20261209T000000Z").unwrap();
            let restored = Store::open(&lib.path().join(LIBRARY)).unwrap();
            assert_eq!(restored.catalog_counts().unwrap().total, 2, "stop {stop:?}");
            assert!(
                !restored.online_maps().unwrap(),
                "consent survived, stop {stop:?}"
            );
        }
    }

    /// A swap journalled by an older version names a staged file that still says "on", and the
    /// checksum must keep matching. Whatever step the completion is interrupted at, including the
    /// instant after the journal is removed, the library ends with maps off once a later start
    /// finishes the job, and a failed reset blocks rather than letting the library open with it on.
    #[test]
    fn a_legacy_journal_naming_a_consenting_copy_completes_with_maps_off_after_any_interruption() {
        for stop in 0..9usize {
            let lib = Scratch::new("rs-lib");
            let bk = Scratch::new("rs-bk");
            let file = backup_of(2, bk.path());
            crash_image(lib.path(), 1);
            stage(lib.path(), &file).unwrap();
            let mut fault = Fault::after(2); // journal written, current library partly moved aside
            assert!(apply_with(lib.path(), "20261209T000000Z", &mut fault).is_err());
            // Rewrite history as the older version would have left it: consent on, checksum to match.
            let pending = lib.path().join(PENDING);
            Store::open(&pending)
                .unwrap()
                .set_online_scope(crate::tiles::Scope::Street)
                .unwrap();
            settle(&pending).unwrap();
            let journal_path = lib.path().join(JOURNAL);
            let mut journal =
                Journal::parse(&std::fs::read_to_string(&journal_path).unwrap()).unwrap();
            journal.staged_sha256 = sha256_of(&pending).unwrap();
            std::fs::remove_file(&journal_path).unwrap();
            write_journal(lib.path(), &journal_path, &journal).unwrap();
            // Interrupted at `stop`, then the app is started again, as often as it takes.
            let mut fault = Fault::after(stop);
            let _ = apply_with(lib.path(), "20261209T000001Z", &mut fault);
            let mut starts = 0;
            while lib.path().join(JOURNAL).exists() || lib.path().join(CONSENT_MARKER).exists() {
                apply_pending(lib.path(), "20261209T000002Z").unwrap();
                starts += 1;
                assert!(starts < 3, "stop {stop}: restore never settled");
            }
            let restored = Store::open(&lib.path().join(LIBRARY)).unwrap();
            assert_eq!(restored.catalog_counts().unwrap().total, 2, "stop {stop}");
            assert!(
                !restored.online_maps().unwrap(),
                "consent survived, stop {stop}"
            );
        }
    }

    /// A swap journalled by an older version names a staged copy that still carries stamps. Whatever
    /// step the completion is interrupted at, the library ends with no stamps.
    #[test]
    fn a_legacy_journal_naming_a_stamped_copy_completes_with_no_stamps_after_any_interruption() {
        for stop in 0..9usize {
            let lib = Scratch::new("rs-lib");
            let bk = Scratch::new("rs-bk");
            let src = Scratch::new("rs-bk-src");
            let src_lib = Scratch::new("rs-bk-lib");
            let (store, _) = stamped_library(src_lib.path(), src.path());
            let store = Mutex::new(store);
            let file = bk
                .path()
                .join(backup::create(&store, bk.path()).unwrap().file_name);
            crash_image(lib.path(), 1);
            stage(lib.path(), &file).unwrap();
            let mut fault = Fault::after(2);
            assert!(apply_with(lib.path(), "20261209T000000Z", &mut fault).is_err());
            // As the older version left it: stamps recorded, journal checksum to match.
            let pending = lib.path().join(PENDING);
            Connection::open(&pending)
                .unwrap()
                .execute("UPDATE photo SET file_stamp = 42", [])
                .unwrap();
            settle(&pending).unwrap();
            let journal_path = lib.path().join(JOURNAL);
            let mut journal =
                Journal::parse(&std::fs::read_to_string(&journal_path).unwrap()).unwrap();
            journal.staged_sha256 = sha256_of(&pending).unwrap();
            std::fs::remove_file(&journal_path).unwrap();
            write_journal(lib.path(), &journal_path, &journal).unwrap();
            let _ = apply_with(lib.path(), "20261209T000001Z", &mut Fault::after(stop));
            let mut starts = 0;
            while lib.path().join(JOURNAL).exists() || lib.path().join(CONSENT_MARKER).exists() {
                apply_pending(lib.path(), "20261209T000002Z").unwrap();
                starts += 1;
                assert!(starts < 3, "stop {stop}: restore never settled");
            }
            let restored = Store::open(&lib.path().join(LIBRARY)).unwrap();
            assert_eq!(
                restored.photo_files().unwrap()[0].stamp,
                None,
                "stop {stop}"
            );
        }
    }

    /// A reset that fails after the journal is gone is reported, keeps the marker, and is retried
    /// at the next start; nothing quietly drops the obligation.
    #[test]
    fn a_failed_consent_reset_is_retried_at_the_next_start() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(2, bk.path());
        stage(lib.path(), &file).unwrap();
        // A finished swap, then the state a crash right after the journal's removal leaves: the
        // marker, no journal, and a library that says "on".
        apply_pending(lib.path(), "20261209T000000Z").unwrap();
        std::fs::write(lib.path().join(CONSENT_MARKER), b"").unwrap();
        let _ = std::fs::remove_file(lib.path().join(JOURNAL));
        {
            let on = Store::open(&lib.path().join(LIBRARY)).unwrap();
            on.set_online_scope(crate::tiles::Scope::All).unwrap();
        }
        settle(&lib.path().join(LIBRARY)).unwrap();
        apply_pending(lib.path(), "20261209T000001Z").unwrap();
        assert!(!lib.path().join(CONSENT_MARKER).exists());
        assert!(!Store::open(&lib.path().join(LIBRARY))
            .unwrap()
            .online_maps()
            .unwrap());
    }

    /// An actual reset failure: the marker is there, the library cannot be opened. The start stops
    /// with a clear message, the marker stays, and once the library is readable the next start
    /// finishes the reset.
    #[test]
    fn a_reset_that_really_fails_keeps_the_marker_and_blocks_until_it_works() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(2, bk.path());
        stage(lib.path(), &file).unwrap();
        apply_pending(lib.path(), "20261209T000000Z").unwrap();
        let library = lib.path().join(LIBRARY);
        let good = std::fs::read(&library).unwrap();
        std::fs::write(&library, b"not a database at all").unwrap();
        std::fs::write(lib.path().join(CONSENT_MARKER), b"").unwrap();
        let err = apply_pending(lib.path(), "20261209T000001Z").unwrap_err();
        assert!(!err.is_empty());
        assert!(
            lib.path().join(CONSENT_MARKER).exists(),
            "the obligation must survive"
        );
        std::fs::write(&library, good).unwrap();
        {
            let on = Store::open(&library).unwrap();
            on.set_online_scope(crate::tiles::Scope::All).unwrap();
        }
        settle(&library).unwrap();
        apply_pending(lib.path(), "20261209T000002Z").unwrap();
        assert!(!lib.path().join(CONSENT_MARKER).exists());
        assert!(!Store::open(&library).unwrap().online_maps().unwrap());
    }

    #[test]
    fn nothing_staged_means_nothing_happens_and_a_missing_library_is_fine() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        assert_eq!(apply_pending(lib.path(), "t").unwrap(), None);
        let file = backup_of(2, bk.path());
        stage(lib.path(), &file).unwrap();
        let applied = apply_pending(lib.path(), "t").unwrap().unwrap();
        assert_eq!(
            applied,
            Applied {
                photos: 2,
                previous: None
            }
        );
        assert_eq!(count(&lib.path().join(LIBRARY)), 2);
        assert!(holders(lib.path()).is_empty());
    }

    #[test]
    fn interrupting_the_swap_after_any_step_loses_nothing_and_the_next_start_finishes_it() {
        let mut interrupted_at_least_once = false;
        for stop in 0..12 {
            let lib = Scratch::new("rs-lib");
            let bk = Scratch::new("rs-bk");
            let file = backup_of(4, bk.path());
            crash_image(lib.path(), 2);
            stage(lib.path(), &file).unwrap();

            let originals: Vec<(&str, Vec<u8>)> = FILES
                .iter()
                .filter(|n| lib.path().join(n).exists())
                .map(|n| (*n, std::fs::read(lib.path().join(n)).unwrap()))
                .collect();
            let first = apply_with(lib.path(), "t", &mut Fault::after(stop));
            interrupted_at_least_once |= first.is_err();
            if let Err(message) = &first {
                assert!(message.contains("interrupted"), "{message}");
                // Whatever the state, every file of the old library is still on disk, unchanged,
                // in the library folder or in the previous-library folder: nothing was lost.
                for (name, bytes) in &originals {
                    let homes: Vec<PathBuf> = [lib.path().to_path_buf()]
                        .into_iter()
                        .chain(holders(lib.path()))
                        .map(|d| d.join(name))
                        .filter(|p| p.exists())
                        .collect();
                    // After the staged copy is installed, a new library may sit in the library
                    // folder too; the old file must still be somewhere, byte for byte.
                    let intact = homes
                        .iter()
                        .filter(|p| std::fs::read(p).unwrap() == *bytes)
                        .count();
                    assert_eq!(intact, 1, "stop {stop}: {name} must survive unchanged");
                }
            }
            // The next start resumes (or has nothing left to do) and ends in the same final state.
            let again = apply_pending(lib.path(), "later").unwrap();
            let _ = again; // the final state below is what matters, whichever step was interrupted
            assert_eq!(count(&lib.path().join(LIBRARY)), 4, "stop {stop}");
            let full: Vec<PathBuf> = holders(lib.path())
                .into_iter()
                .filter(|h| std::fs::read_dir(h).unwrap().next().is_some())
                .collect();
            assert_eq!(full.len(), 1, "stop {stop}: exactly one previous library");
            assert_eq!(
                count(&full[0].join(LIBRARY)),
                2,
                "stop {stop}: old rows kept with their WAL"
            );
            assert!(!lib.path().join(JOURNAL).exists() && !lib.path().join(PENDING).exists());
        }
        assert!(interrupted_at_least_once);
    }

    /// Stages a 3-photo backup over a 2-photo crash-image library and interrupts the swap after
    /// `stop` steps (1: journal written, nothing moved; 2: the database moved, WAL and SHM not).
    fn interrupted(stop: usize) -> (Scratch, Scratch) {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        assert!(apply_with(lib.path(), "t", &mut Fault::after(stop)).is_err());
        assert!(lib.path().join(JOURNAL).exists());
        (lib, bk)
    }

    fn assert_unchanged_and_failing(lib: &Scratch, expect: &str) {
        let err = apply_pending(lib.path(), "later").unwrap_err();
        assert!(err.contains(expect), "{err}");
        assert!(
            lib.path().join(JOURNAL).exists(),
            "the journal stays for the next start"
        );
        assert_eq!(
            holders(lib.path()).len(),
            1,
            "no second previous-library folder is made"
        );
    }

    #[test]
    fn a_missing_previous_folder_fails_closed_and_is_not_recreated() {
        let (lib, _bk) = interrupted(2);
        let holder = holders(lib.path()).remove(0);
        let moved_away = lib.path().join("elsewhere-for-the-test");
        std::fs::rename(&holder, &moved_away).unwrap();
        let err = apply_pending(lib.path(), "later").unwrap_err();
        assert!(err.contains("is missing"), "{err}");
        assert!(!holder.exists(), "the folder was not recreated");
        // The WAL was never moved into a new folder, and the staged copy was not installed.
        assert!(lib.path().join("library.sqlite3-wal").exists());
        assert!(lib.path().join(PENDING).exists() && lib.path().join(JOURNAL).exists());
    }

    #[test]
    fn a_file_missing_from_both_places_fails_closed() {
        let (lib, _bk) = interrupted(2);
        std::fs::remove_file(lib.path().join("library.sqlite3-wal")).unwrap();
        assert_unchanged_and_failing(&lib, "missing from both");
        assert!(lib.path().join(PENDING).exists());
        assert!(
            !lib.path().join(LIBRARY).exists(),
            "the staged copy was not installed"
        );
    }

    #[test]
    fn a_file_in_both_places_or_one_the_journal_did_not_expect_fails_closed() {
        let (lib, _bk) = interrupted(2);
        std::fs::write(lib.path().join(LIBRARY), b"another database").unwrap();
        assert_unchanged_and_failing(&lib, "exists both");
        assert_eq!(
            std::fs::read(lib.path().join(LIBRARY)).unwrap(),
            b"another database"
        );

        let lib2 = Scratch::new("rs-lib");
        let bk2 = Scratch::new("rs-bk");
        let file = backup_of(3, bk2.path());
        crash_image(lib2.path(), 2);
        std::fs::remove_file(lib2.path().join("library.sqlite3-shm")).unwrap();
        stage(lib2.path(), &file).unwrap();
        assert!(apply_with(lib2.path(), "t", &mut Fault::after(1)).is_err());
        std::fs::write(lib2.path().join("library.sqlite3-shm"), b"x").unwrap();
        assert_unchanged_and_failing(&lib2, "did not expect");
    }

    #[test]
    fn a_vanished_staged_copy_with_the_old_library_still_in_place_is_not_treated_as_done() {
        let (lib, _bk) = interrupted(1);
        std::fs::remove_file(lib.path().join(PENDING)).unwrap();
        assert_unchanged_and_failing(&lib, "not in place");
        // The old library is untouched.
        assert!(
            lib.path().join(LIBRARY).exists() && lib.path().join("library.sqlite3-wal").exists()
        );
    }

    #[test]
    fn a_staged_copy_that_is_not_the_journalled_one_is_refused() {
        let (lib, bk) = interrupted(1);
        let other = backup_of(5, bk.path());
        std::fs::remove_file(lib.path().join(PENDING)).unwrap();
        stage(lib.path(), &other).unwrap();
        assert_unchanged_and_failing(&lib, "not the one that was journalled");
        assert!(lib.path().join(LIBRARY).exists());
    }

    #[test]
    fn a_journal_that_is_not_understood_is_not_followed() {
        let (lib, _bk) = interrupted(1);
        std::fs::write(lib.path().join(JOURNAL), b"../elsewhere").unwrap();
        assert!(apply_pending(lib.path(), "t")
            .unwrap_err()
            .contains("not understood"));
        std::fs::write(
            lib.path().join(JOURNAL),
            b"photo-mapper-restore-journal 1\nholder=../x\nstaged-sha256=0000000000000000000000000000000000000000000000000000000000000000\n",
        )
        .unwrap();
        assert!(apply_pending(lib.path(), "t")
            .unwrap_err()
            .contains("not understood"));
    }

    #[test]
    fn unexpected_files_after_installation_keep_the_journal_and_the_old_files() {
        // Interrupted right after the staged copy was installed (steps: folder, journal, three moves, install).
        let (lib, _bk) = interrupted(5);
        // Looked at read-only: opening it as the app does would change it (and its checksum).
        let rows: i64 =
            Connection::open_with_flags(lib.path().join(LIBRARY), OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap()
                .query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
                .unwrap();
        assert_eq!(rows, 3, "the restored library is in place");
        let holder = holders(lib.path()).remove(0);
        let old_db = std::fs::read(holder.join(LIBRARY)).unwrap();

        std::fs::write(lib.path().join("library.sqlite3-wal"), b"stray wal").unwrap();
        assert_unchanged_and_failing(&lib, "appeared next to the restored library");
        std::fs::remove_file(lib.path().join("library.sqlite3-wal")).unwrap();

        std::fs::write(holder.join("notes.txt"), b"not ours").unwrap();
        assert_unchanged_and_failing(&lib, "did not record");
        std::fs::remove_file(holder.join("notes.txt")).unwrap();

        std::fs::remove_file(holder.join("library.sqlite3-wal")).unwrap();
        let err = apply_pending(lib.path(), "later").unwrap_err();
        assert!(
            err.contains("missing from") && !err.contains("is safe"),
            "{err}"
        );
        assert!(lib.path().join(JOURNAL).exists());
        assert_eq!(std::fs::read(holder.join(LIBRARY)).unwrap(), old_db);
    }

    #[test]
    fn a_complete_installed_state_finishes_cleanly() {
        let (lib, _bk) = interrupted(5);
        let applied = apply_pending(lib.path(), "later").unwrap().unwrap();
        assert_eq!(applied.photos, 3);
        assert!(!lib.path().join(JOURNAL).exists());
    }

    /// A backup whose rows break a constraint (written with checks switched off).
    #[test]
    fn a_staged_row_that_breaks_a_check_constraint_is_rejected() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(2, bk.path());
        let c = Connection::open(&file).unwrap();
        c.pragma_update(None, "ignore_check_constraints", true)
            .unwrap();
        c.execute("UPDATE photo SET size_bytes = -5 WHERE id = 1", [])
            .unwrap();
        drop(c);
        let mut live = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut live, 1);
        let err = stage(lib.path(), &file).unwrap_err();
        assert!(err.contains("integrity"), "{err}");
        assert!(staged(lib.path()).is_none());
        assert_eq!(live.catalog_counts().unwrap().total, 1);
    }

    #[test]
    fn print_sets_come_back_from_a_backup_and_out_of_order_ones_are_refused() {
        use crate::print::areas::AreaInput;
        use crate::print::{Extent, Paper};
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let src = Scratch::new("rs-bk-src");
        let area = |name: &str, west: f64| AreaInput {
            bearing: 0.0,
            name: name.into(),
            extent: Extent {
                west,
                south: 1.0,
                east: west + 0.1,
                north: 1.1,
            },
            paper: Paper::Letter,
            landscape: true,
            margin: crate::print::areas::DEFAULT_MARGIN,
            scale: None,
            included: true,
        };
        let mut store = Store::open(&src.path().join(LIBRARY)).unwrap();
        let set = store.create_print_set("Sheets", None).unwrap().id;
        let a = store.add_print_area(set, &area("A", 0.0)).unwrap().id;
        let b = store.add_print_area(set, &area("B", 1.0)).unwrap().id;
        let expected = store.print_sets().unwrap();
        let store = Mutex::new(store);
        let file = bk
            .path()
            .join(backup::create(&store, bk.path()).unwrap().file_name);

        // A good backup comes back whole, and its sets take new areas at the end.
        stage(lib.path(), &file).unwrap();
        let mut copy = Store::open(&lib.path().join(PENDING)).unwrap();
        assert_eq!(copy.print_sets().unwrap(), expected);
        let c = copy.add_print_area(set, &area("C", 2.0)).unwrap().id;
        copy.reorder_print_areas(set, &[c, a, b]).unwrap();
        let names: Vec<String> = copy.print_sets().unwrap()[0]
            .areas
            .iter()
            .map(|x| x.name.clone())
            .collect();
        assert_eq!(names, ["C", "A", "B"]);
        drop(copy);
        discard(lib.path()).unwrap();

        // Places with a gap, or two areas in one place: refused, nothing staged.
        for (name, sql) in [
            (
                "gap.sqlite3",
                "UPDATE print_area SET position = 10 WHERE id = ?1",
            ),
            (
                "twice.sqlite3",
                "UPDATE print_area SET position = 0 WHERE id = ?1",
            ),
        ] {
            let broken = bk.path().join(name);
            std::fs::copy(&file, &broken).unwrap();
            let conn = Connection::open(&broken).unwrap();
            conn.execute(sql, [b]).unwrap();
            drop(conn);
            let err = stage(lib.path(), &broken).unwrap_err();
            assert!(err.contains("sheet sets"), "{name}: {err}");
            assert!(staged(lib.path()).is_none());
        }
    }

    #[test]
    fn projects_and_tags_come_back_from_a_backup_and_broken_ones_are_refused() {
        use crate::organize::GroupKind;
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let src = Scratch::new("rs-bk-src");
        let mut store = Store::open(&src.path().join(LIBRARY)).unwrap();
        fill(&mut store, 3);
        let p = store.create_group(GroupKind::Project, "North").unwrap().id;
        let t = store.create_group(GroupKind::Tag, "Damage").unwrap().id;
        store
            .set_group_members(GroupKind::Project, p, &[1, 3], true)
            .unwrap();
        store
            .set_group_members(GroupKind::Tag, t, &[3], true)
            .unwrap();
        let expected = store.groups().unwrap();
        let store = Mutex::new(store);
        let file = bk
            .path()
            .join(backup::create(&store, bk.path()).unwrap().file_name);

        stage(lib.path(), &file).unwrap();
        let copy = Store::open(&lib.path().join(PENDING)).unwrap();
        assert_eq!(copy.groups().unwrap(), expected);
        drop(copy);
        discard(lib.path()).unwrap();

        // A link to a photo that is not there, written with foreign keys off.
        let orphan = bk.path().join("orphan.sqlite3");
        std::fs::copy(&file, &orphan).unwrap();
        let c = Connection::open(&orphan).unwrap();
        c.pragma_update(None, "foreign_keys", false).unwrap();
        c.execute("INSERT INTO photo_group_member VALUES (?1, 99)", [p])
            .unwrap();
        drop(c);
        assert!(stage(lib.path(), &orphan)
            .unwrap_err()
            .contains("links to photos or source folders"));

        // A name the app would never store.
        let named = bk.path().join("named.sqlite3");
        std::fs::copy(&file, &named).unwrap();
        let c = Connection::open(&named).unwrap();
        c.execute("UPDATE photo_group SET name = 'North ' WHERE id = ?1", [p])
            .unwrap();
        drop(c);
        assert!(stage(lib.path(), &named)
            .unwrap_err()
            .contains("projects or tags"));
        assert!(staged(lib.path()).is_none());
    }

    #[test]
    fn a_readable_database_missing_a_required_unique_key_is_rejected() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = bk.path().join("nokey.sqlite3");
        let c = Connection::open(&file).unwrap();
        for step in crate::db::MIGRATIONS {
            c.execute_batch(&step.replace("path TEXT NOT NULL UNIQUE", "path TEXT NOT NULL"))
                .unwrap();
        }
        c.pragma_update(None, "user_version", crate::db::SCHEMA_VERSION)
            .unwrap();
        drop(c);
        let err = stage(lib.path(), &file).unwrap_err();
        assert!(err.contains("layout does not match"), "{err}");
        assert!(std::fs::read_dir(lib.path()).unwrap().next().is_none());
    }

    #[test]
    fn a_staged_copy_with_a_broken_row_is_caught_again_at_start() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        let c = Connection::open(lib.path().join(PENDING)).unwrap();
        c.pragma_update(None, "ignore_check_constraints", true)
            .unwrap();
        c.execute("UPDATE photo SET size_bytes = -5 WHERE id = 1", [])
            .unwrap();
        drop(c);
        assert!(apply_pending(lib.path(), "t")
            .unwrap_err()
            .contains("integrity"));
        assert!(!lib.path().join(JOURNAL).exists() && holders(lib.path()).is_empty());
        assert!(lib.path().join("library.sqlite3-wal").exists());
    }

    /// A backup of a library with two drawings: `d.dxf` (opacity changed, layer hidden, placed
    /// with control points) and `e.xml`, a LandXML file with a coordinate-system hint, placed
    /// with a known coordinate system.
    fn backup_with_drawing(into: &Path) -> PathBuf {
        backup_with_drawings(into, true)
    }

    /// As `backup_with_drawing`, but with `landxml` false the second drawing is `e.dxf`, a DXF,
    /// as in a library from before LandXML import.
    fn backup_with_drawings(into: &Path, landxml: bool) -> PathBuf {
        use crate::cad::crs::Confirmation;
        use crate::cad::register::Control;
        let lib = Scratch::new("rs-dw-src");
        let mut store = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut store, 2);
        let text = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nA\n10\n583960\n20\n4507500\n11\n584960\n21\n4508500\n0\nENDSEC\n0\nEOF\n";
        let xml = r#"<LandXML version="1.2"><Units><Metric linearUnit="meter"/></Units><CoordinateSystem name="Synthetic grid" epsgCode="32618"/><Alignments><Alignment name="A"><CoordGeom><Line><Start>4507500 583960</Start><End>4508500 584960</End></Line></CoordGeom></Alignment></Alignments></LandXML>"#;
        let dxf = crate::cad::dxf::parse(text, 0.01).unwrap();
        let lx = crate::cad::landxml::parse_bytes(xml.as_bytes(), 0.01).unwrap();
        let hint = lx
            .crs_hint
            .as_ref()
            .map(crate::drawing_store::CrsHint::from);
        use crate::drawing_store::DrawingFormat;
        let mut add = |name: &str, n: u64, format, drawing, crs_hint| {
            store
                .add_drawing(&crate::drawing_store::NewDrawing {
                    root_id: 1,
                    rel_path: name,
                    size_bytes: 100,
                    content_hash: &format!("{n:064x}"),
                    format,
                    drawing,
                    crs_hint,
                })
                .unwrap()
                .id
        };
        let d = add("d.dxf", 7, DrawingFormat::Dxf, &dxf, None);
        let e = if landxml {
            add(
                "e.xml",
                8,
                DrawingFormat::LandXml,
                &lx.drawing,
                hint.as_ref(),
            )
        } else {
            add("e.dxf", 8, DrawingFormat::Dxf, &dxf, None)
        };
        let rev = |s: &Store, id: i64| {
            s.drawings()
                .unwrap()
                .into_iter()
                .find(|x| x.id == id)
                .unwrap()
                .revision
        };
        store.set_drawing_opacity(d, 0.5).unwrap();
        store.set_drawing_layer_visible(d, "A", false).unwrap();
        let controls = [
            Control {
                drawing: [0.0, 0.0],
                lon: -73.9,
                lat: 40.7,
            },
            Control {
                drawing: [1000.0, 0.0],
                lon: -73.8882,
                lat: 40.7,
            },
        ];
        store
            .set_drawing_registration(d, &controls, &rev(&store, d))
            .unwrap();
        let region = Confirmation::Region {
            region: [-74.1, 40.6, -73.8, 40.9],
        };
        store
            .set_drawing_known_crs(e, "EPSG:32618", region, &rev(&store, e))
            .unwrap();
        let store = Mutex::new(store);
        let info = backup::create(&store, into).unwrap();
        into.join(info.file_name)
    }

    fn damage(file: &Path, sql: &str) {
        let c = Connection::open(file).unwrap();
        c.execute(sql, []).unwrap();
    }

    /// Changes bytes of the first drawing's geometry without changing its length. `f` gets the
    /// blob and the offset of its first feature record (layer index u32, closed u8, count u32,
    /// then 16 bytes per point).
    fn damage_blob(file: &Path, f: impl Fn(&mut Vec<u8>, usize)) {
        let c = Connection::open(file).unwrap();
        let mut blob: Vec<u8> = c
            .query_row(
                "SELECT geometry FROM drawing ORDER BY id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let n_layers = u32::from_le_bytes(blob[4..8].try_into().unwrap()) as usize;
        let mut at = 8;
        for _ in 0..n_layers {
            let len = u32::from_le_bytes(blob[at..at + 4].try_into().unwrap()) as usize;
            at += 4 + len;
        }
        f(&mut blob, at + 4);
        c.execute("UPDATE drawing SET geometry = ?1 WHERE id = 1", [blob])
            .unwrap();
    }

    #[test]
    fn a_backup_with_a_drawing_restores_its_state() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_with_drawing(bk.path());
        stage(lib.path(), &file).unwrap();
        let staged = Store::open(&lib.path().join(PENDING)).unwrap();
        let d = staged.drawings().unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].opacity, 0.5);
        assert!(!d[0].layers[0].visible);
        assert!(d[0].registration.is_some() && d[0].known_crs.is_none());
        assert!(d[1].registration.is_none() && d[1].known_crs.is_some());
        assert!(d[0].crs_hint.is_none());
        let hint = d[1].crs_hint.as_ref().unwrap();
        assert_eq!(
            (hint.name.as_deref(), hint.epsg),
            (Some("Synthetic grid"), Some(32618))
        );
        let formats: Vec<String> = staged
            .conn()
            .prepare("SELECT format FROM drawing ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(formats, ["dxf", "landxml"]);
        for x in &d {
            assert_eq!(staged.drawing_geometry(x.id).unwrap().unwrap().len(), 1);
        }
    }

    #[test]
    fn a_v7_backup_with_placed_drawings_restores_into_v8() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_with_drawings(bk.path(), false);
        // Turn the backup back into a v7 library: the drawing table as v7 defined it (DXF only,
        // no hint column), with the same rows, and no v10, v12 or v19 tables. Foreign keys are turned off first, so replacing
        // the table leaves the layer rows alone.
        {
            let v8 = crate::db::MIGRATIONS[7];
            let start = v8.find("CREATE TABLE drawing_v8 (").unwrap();
            let len = v8[start..].find(");").unwrap() + 2;
            let v7_table = v8[start..start + len]
                .replace("drawing_v8", "drawing_v7")
                .replace("IN ('dxf', 'landxml')", "IN ('dxf')")
                .replace("crs_hint TEXT,", "");
            assert!(!v7_table.contains("crs_hint") && !v7_table.contains("landxml"));
            let c = Connection::open(&file).unwrap();
            c.pragma_update(None, "foreign_keys", false).unwrap();
            let layers: i64 = c
                .query_row("SELECT count(*) FROM drawing_layer", [], |r| r.get(0))
                .unwrap();
            c.execute_batch(&format!(
                "{v7_table}
                 INSERT INTO drawing_v7 SELECT id, root_id, rel_path, format, size_bytes,
                     content_hash, file_state, stale, units, reader_version, feature_count, bounds,
                     warnings, geometry, visible, opacity, imported_at, controls, registration,
                     known_crs
                 FROM drawing;
                 DROP TABLE drawing;
                 ALTER TABLE drawing_v7 RENAME TO drawing;
                 DROP TABLE project_drawing;
                 DROP TABLE photo_group_member;
                 DROP TABLE photo_group;
                 DROP TABLE print_area;
                 DROP TABLE print_set;
                 PRAGMA user_version = 7;"
            ))
            .unwrap();
            let fk: Vec<String> = c
                .prepare("PRAGMA foreign_key_check")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            assert!(fk.is_empty(), "{fk:?}");
            let kept: i64 = c
                .query_row("SELECT count(*) FROM drawing_layer", [], |r| r.get(0))
                .unwrap();
            assert!(layers > 0 && kept == layers);
        }

        stage(lib.path(), &file).unwrap();
        let staged = Store::open(&lib.path().join(PENDING)).unwrap();
        assert_eq!(staged.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
        let d = staged.drawings().unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].opacity, 0.5);
        assert!(!d[0].layers[0].visible);
        assert!(d[0].registration.is_some() && d[0].known_crs.is_none());
        assert!(d[1].registration.is_none() && d[1].known_crs.is_some());
        assert!(d.iter().all(|x| x.crs_hint.is_none()));
        // The known-system placement still holds for the stored geometry, so the map shows it.
        // (The control-point fixture is placed far from its geometry, so it is not mapped.)
        assert_eq!(
            staged.drawing_map_geometry(d[1].id).unwrap().unwrap().len(),
            1
        );
    }

    #[test]
    fn a_backup_with_an_unreadable_drawing_is_refused_and_nothing_is_staged() {
        type Damage = Box<dyn Fn(&Path)>;
        let sql = |s: &'static str| -> Damage { Box::new(move |f| damage(f, s)) };
        let blob = |f: fn(&mut Vec<u8>, usize)| -> Damage { Box::new(move |p| damage_blob(p, f)) };
        let cases: Vec<(&str, Damage)> = vec![
            ("blob too short", sql("UPDATE drawing SET geometry = x'0102'")),
            (
                "blob truncated",
                sql("UPDATE drawing SET geometry = substr(geometry, 1, length(geometry) - 3)"),
            ),
            ("wrong count", sql("UPDATE drawing SET feature_count = 9")),
            ("units", sql("UPDATE drawing SET units = 'not json'")),
            ("warnings", sql("UPDATE drawing SET warnings = '{'")),
            ("bounds", sql("UPDATE drawing SET bounds = '[1]'")),
            (
                "registration",
                sql("UPDATE drawing SET registration = '{\"bad\":1}' WHERE id = 1"),
            ),
            (
                "well-formed unknown CRS code",
                sql("UPDATE drawing SET known_crs = replace(known_crs, 'EPSG:32618', 'EPSG:99999') WHERE id = 2"),
            ),
            (
                "crs hint",
                sql("UPDATE drawing SET crs_hint = '{\"name\":1}' WHERE id = 2"),
            ),
            // Same length as a good blob, so only a full validation can tell.
            ("layer name not UTF-8", blob(|b, _| b[12] = 0xFF)),
            (
                "layer index out of range",
                blob(|b, f| b[f..f + 4].copy_from_slice(&99u32.to_le_bytes())),
            ),
            ("closed flag not 0 or 1", blob(|b, f| b[f + 4] = 2)),
            (
                "non-finite coordinate",
                blob(|b, f| b[f + 9..f + 17].copy_from_slice(&f64::NAN.to_le_bytes())),
            ),
        ];
        for (name, damage) in cases {
            let lib = Scratch::new("rs-lib");
            let bk = Scratch::new("rs-bk");
            let file = backup_with_drawing(bk.path());
            damage(&file);
            let mut live = Store::open(&lib.path().join(LIBRARY)).unwrap();
            fill(&mut live, 1);
            let err = stage(lib.path(), &file).unwrap_err();
            assert!(err.contains("drawings"), "{name}: {err}");
            assert!(staged(lib.path()).is_none(), "{name}");
            assert_eq!(live.catalog_counts().unwrap().total, 1);
        }
    }

    /// 100,000 features that all name the same 1 MiB layer: about 1.8 MB stored, but decoding
    /// would copy the name per feature (about 100 GB).
    #[test]
    fn a_compact_backup_that_would_explode_when_decoded_is_judged_without_decoding() {
        let name = vec![b'L'; 1 << 20];
        let n = 100_000u32;
        let mut blob = b"PMG1".to_vec();
        blob.extend_from_slice(&1u32.to_le_bytes());
        blob.extend_from_slice(&(name.len() as u32).to_le_bytes());
        blob.extend_from_slice(&name);
        blob.extend_from_slice(&n.to_le_bytes());
        for _ in 0..n {
            blob.extend_from_slice(&0u32.to_le_bytes());
            blob.push(0);
            blob.extend_from_slice(&0u32.to_le_bytes());
        }
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_with_drawing(bk.path());
        let c = Connection::open(&file).unwrap();
        c.execute(
            "UPDATE drawing SET geometry = ?1, feature_count = ?2 WHERE id = 1",
            rusqlite::params![blob, n],
        )
        .unwrap();
        drop(c);
        // Legitimate large drawings are not refused for size, so this is accepted; the point is
        // that it is judged without allocating anything near what decoding would.
        stage(lib.path(), &file).unwrap();
    }

    fn drop_source_roots(path: &Path) {
        let c = Connection::open(path).unwrap();
        c.pragma_update(None, "foreign_keys", false).unwrap();
        c.execute("DELETE FROM source_root", []).unwrap();
    }

    #[test]
    fn a_backup_whose_photos_point_at_a_missing_source_folder_is_rejected() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(2, bk.path());
        drop_source_roots(&file);
        let mut live = Store::open(&lib.path().join(LIBRARY)).unwrap();
        fill(&mut live, 1);
        let err = stage(lib.path(), &file).unwrap_err();
        assert!(err.contains("links to photos or source folders"), "{err}");
        assert!(staged(lib.path()).is_none());
        assert_eq!(live.catalog_counts().unwrap().total, 1);
    }

    #[test]
    fn a_staged_copy_that_becomes_invalid_is_caught_at_start_and_the_library_is_untouched() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        drop_source_roots(&lib.path().join(PENDING));
        let err = apply_pending(lib.path(), "t").unwrap_err();
        assert!(err.contains("links to photos or source folders"), "{err}");
        assert!(!lib.path().join(JOURNAL).exists() && holders(lib.path()).is_empty());
        assert!(
            lib.path().join(LIBRARY).exists() && lib.path().join("library.sqlite3-wal").exists()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_that_cannot_be_flushed_is_an_error_not_ignored() {
        let lib = Scratch::new("rs-lib");
        assert!(sync_dir(lib.path()).is_ok());
        assert!(sync_dir(&lib.path().join("missing")).is_err());
    }

    #[test]
    fn an_existing_previous_folder_is_never_reused() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        std::fs::create_dir(lib.path().join("previous-t")).unwrap();
        std::fs::write(lib.path().join("previous-t").join("keep.txt"), b"keep").unwrap();
        let applied = apply_pending(lib.path(), "t").unwrap().unwrap();
        assert_eq!(applied.previous.as_deref(), Some("previous-t-2"));
        let kept = std::fs::read(lib.path().join("previous-t").join("keep.txt")).unwrap();
        assert_eq!(kept, b"keep");
        assert_eq!(count(&lib.path().join("previous-t-2").join(LIBRARY)), 2);
        assert_eq!(count(&lib.path().join(LIBRARY)), 3);
    }

    #[test]
    fn an_old_rollback_journal_moves_aside_with_its_database() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        let journal_bytes = b"pretend hot rollback journal".to_vec();
        std::fs::write(lib.path().join("library.sqlite3-journal"), &journal_bytes).unwrap();
        stage(lib.path(), &file).unwrap();
        let applied = apply_pending(lib.path(), "t").unwrap().unwrap();
        let held = lib.path().join(applied.previous.unwrap());
        assert_eq!(
            std::fs::read(held.join("library.sqlite3-journal")).unwrap(),
            journal_bytes
        );
        assert!(!lib.path().join("library.sqlite3-journal").exists());
        assert_eq!(count(&lib.path().join(LIBRARY)), 3);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_pending_file_is_refused_and_nothing_outside_or_live_is_touched() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        let outside = std::fs::read(&file).unwrap();
        std::os::unix::fs::symlink(&file, lib.path().join(PENDING)).unwrap();
        let live = std::fs::read(lib.path().join(LIBRARY)).unwrap();
        let err = apply_pending(lib.path(), "t").unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");
        assert_eq!(std::fs::read(&file).unwrap(), outside);
        assert_eq!(std::fs::read(lib.path().join(LIBRARY)).unwrap(), live);
        assert!(!lib.path().join(JOURNAL).exists());
        assert!(holders(lib.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_journal_is_refused() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        let _ = apply_with(lib.path(), "t", &mut Fault::after(3));
        let journal = lib.path().join(JOURNAL);
        let text = std::fs::read(&journal).unwrap();
        let elsewhere = bk.path().join("j");
        std::fs::write(&elsewhere, &text).unwrap();
        std::fs::remove_file(&journal).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &journal).unwrap();
        let err = apply_pending(lib.path(), "later").unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");
        assert_eq!(std::fs::read(&elsewhere).unwrap(), text);
    }

    #[cfg(unix)]
    #[test]
    fn a_holder_folder_replaced_by_a_link_is_not_followed() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        crash_image(lib.path(), 2);
        stage(lib.path(), &file).unwrap();
        let _ = apply_with(lib.path(), "t", &mut Fault::after(2));
        let holder = holders(lib.path()).pop().unwrap();
        let outside = Scratch::new("rs-out");
        for e in std::fs::read_dir(&holder).unwrap() {
            let e = e.unwrap();
            std::fs::rename(e.path(), outside.path().join(e.file_name())).unwrap();
        }
        std::fs::remove_dir(&holder).unwrap();
        std::os::unix::fs::symlink(outside.path(), &holder).unwrap();
        let moved = std::fs::read_dir(outside.path()).unwrap().count();
        assert!(apply_pending(lib.path(), "later").is_err());
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), moved);
    }

    /// A database file plus a genuinely hot rollback journal: a transaction that spilled pages to
    /// the file and was cut off before it committed. The files are copied while it is still open.
    fn hot_journal_image(dir: &Path) {
        let live = Scratch::new("rs-hot");
        let db = live.path().join(LIBRARY);
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=DELETE; PRAGMA cache_size=1;
             CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<50)
             INSERT INTO t(v) SELECT 'old' FROM n;",
        )
        .unwrap();
        conn.execute_batch(
            "BEGIN; UPDATE t SET v = v || hex(randomblob(2000));
             INSERT INTO t(v) SELECT hex(randomblob(2000)) FROM t;",
        )
        .unwrap();
        let journal = live.path().join("library.sqlite3-journal");
        assert!(journal.exists(), "the open transaction must have a journal");
        for name in [LIBRARY, "library.sqlite3-journal"] {
            std::fs::copy(live.path().join(name), dir.join(name)).unwrap();
        }
        drop(conn);
    }

    #[test]
    fn a_genuinely_hot_rollback_journal_is_kept_with_its_database_and_recovers_there() {
        let lib = Scratch::new("rs-lib");
        let bk = Scratch::new("rs-bk");
        let file = backup_of(3, bk.path());
        hot_journal_image(lib.path());
        let journal_bytes = std::fs::read(lib.path().join("library.sqlite3-journal")).unwrap();
        assert!(!journal_bytes.is_empty());
        stage(lib.path(), &file).unwrap();
        let applied = apply_pending(lib.path(), "t").unwrap().unwrap();
        assert_eq!(count(&lib.path().join(LIBRARY)), 3);
        assert!(!lib.path().join("library.sqlite3-journal").exists());
        let held = lib.path().join(applied.previous.unwrap());
        assert_eq!(
            std::fs::read(held.join("library.sqlite3-journal")).unwrap(),
            journal_bytes
        );
        // Opening the preserved database recovers it: the cut-off transaction is rolled back.
        let old = Connection::open(held.join(LIBRARY)).unwrap();
        let (rows, grown): (i64, i64) = old
            .query_row("SELECT count(*), sum(length(v) > 3) FROM t", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((rows, grown), (50, 0));
    }

    #[test]
    fn interrupting_the_swap_with_a_hot_journal_keeps_everything_recoverable() {
        for stop in 0..14 {
            let lib = Scratch::new("rs-lib");
            let bk = Scratch::new("rs-bk");
            let file = backup_of(3, bk.path());
            hot_journal_image(lib.path());
            stage(lib.path(), &file).unwrap();
            let _ = apply_with(lib.path(), "t", &mut Fault::after(stop));
            apply_pending(lib.path(), "later").unwrap();
            assert_eq!(count(&lib.path().join(LIBRARY)), 3, "stop {stop}");
            let full: Vec<PathBuf> = holders(lib.path())
                .into_iter()
                .filter(|h| std::fs::read_dir(h).unwrap().next().is_some())
                .collect();
            assert_eq!(full.len(), 1, "stop {stop}");
            let old = Connection::open(full[0].join(LIBRARY)).unwrap();
            let rows: i64 = old
                .query_row("SELECT count(*) FROM t WHERE length(v) <= 3", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(rows, 50, "stop {stop}: old rows recover");
        }
    }
}
