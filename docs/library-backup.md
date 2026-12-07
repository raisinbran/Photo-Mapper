# Library backup

Settings > Library > Back up library... writes a copy of the catalog database to a folder the person chooses.

- Made by SQLite (`VACUUM INTO`) inside one consistent read, so it is safe while the library is open and other work continues afterwards.
- One backup runs at a time (guarded natively, and the window keeps the running state and result while you move between screens).
- Written under an owned temporary name, then reopened read-only and checked (`integrity_check`, schema version, photo count equal to the library) before it gets its final name `photo-mapper-library-<UTC time>.sqlite3` by hard link, so an existing file is never replaced. If the temporary copy cannot be removed afterwards, or after a failure the removal fails for any reason other than the file already being gone, the result names the exact `.pm-export-…part` file that may remain, because it holds the same private data. The name only, never a full path. A name clash adds " (2)" and so on.
- Holds photo records, locations, capture data, flags, settings and the source folder paths. It does not hold original photos or the preview cache (previews are rebuilt). It is as sensitive as the library: locations and local folder paths.
- Needs a destination that supports hard links (see export-limits.md); otherwise it fails with a message. It normally leaves nothing behind; if removing its own temporary copy also fails, the message names that file.
- Restoring is described below. Moving a library to another computer and relinking source folders is not built yet. Do not copy a backup over a library by hand: that loses the current database and WAL state.
- The library is locked for the duration of the copy, which is short for catalogs of thousands of photos; large catalogs have not been timed.

## Restore

Settings > Library > Restore > Choose a backup... restores in two steps, because the library is open while the app runs.

**One copy per library.** The app takes an exclusive lock on the library folder (`library.lock`) before it restores, moves or opens anything, and keeps it while it runs; a second copy is refused with a message. The operating system drops the lock if the process dies. This also protects backups and restores from another instance writing at the same time.

1. **Stage (now).** The chosen file is opened read-only and checked (integrity, a library from this or an older app, has a photo table). SQLite rewrites it into a temporary file, which is then opened with the app's own library code (older schemas are brought up to date in this copy, never in the backup), read the way the app reads a library, and settled into a single file. Only then is it published as `restore-pending.sqlite3`, without replacing anything. A file that is merely SQLite with a photo table is rejected. The backup file and the running library are not changed. One restore can wait at a time; "Cancel the restore" removes it. A temporary copy that cannot be removed is reported by name.
2. **Apply (next start).** After the lock is taken and before the library is opened, a journalled swap runs. The journal (`restore-journal`, synced to disk) names the new `previous-<UTC time>` folder before the first move. The database, then its `-wal`, then its `-shm` file are moved into that folder, then the staged copy becomes `library.sqlite3`, then the journal is removed. If the app is stopped at any point, the next start finds the journal and resumes the same swap, so the old database never ends up separated from its WAL. A state it cannot explain (a file present both in the library folder and in the previous folder, an unreadable journal, a failed existence check) stops the start with a message and changes nothing. Nothing is deleted: the previous library, WAL included, stays in its folder until the person removes it.

What a restore does and does not bring back: photo records, locations, flags, settings and source folder paths. Original photos and previews are not in a backup, so on another computer photos show as missing until their folders are available (relinking source folders is not built yet). Previews are rebuilt.

Tested on Linux: the swap interrupted after every step and resumed with every old file kept byte for byte and the old rows readable with their WAL, a crash-image library (database plus WAL copied from a live one), a second real process refused by the lock, a fabricated database rejected, an older schema migrated, cleanup failure reporting. Not verified: native Windows/macOS behaviour (moving open-database side files, hard links on removable drives, durability across power loss, directory sync is only done on Unix), and a restore across operating systems.
