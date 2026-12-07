# Library backup

Settings > Library > Back up library... writes a copy of the catalog database to a folder the person chooses.

- Made by SQLite (`VACUUM INTO`) inside one consistent read, so it is safe while the library is open and other work continues afterwards.
- One backup runs at a time (guarded natively, and the window keeps the running state and result while you move between screens).
- Written under an owned temporary name, then reopened read-only and checked (`integrity_check`, schema version, photo count equal to the library) before it gets its final name `photo-mapper-library-<UTC time>.sqlite3` by hard link, so an existing file is never replaced. If the temporary copy cannot be removed afterwards, or after a failure the removal fails for any reason other than the file already being gone, the result names the exact `.pm-export-…part` file that may remain, because it holds the same private data. The name only, never a full path. A name clash adds " (2)" and so on.
- Holds photo records, locations, capture data, flags, settings and the source folder paths. It does not hold original photos or the preview cache (previews are rebuilt). It is as sensitive as the library: locations and local folder paths.
- Needs a destination that supports hard links (see export-limits.md); otherwise it fails with a message. It normally leaves nothing behind; if removing its own temporary copy also fails, the message names that file.
- Not yet built: restoring a backup, moving a library to another computer and relinking source folders. There is no supported restore yet; do not copy a backup over a library by hand (that would lose the current database and WAL state). A safe, tested restore comes first in a follow-up.
- The library is locked for the duration of the copy, which is short for catalogs of thousands of photos; large catalogs have not been timed.

## Restore

Settings > Library > Restore > Choose a backup... restores in two steps, because the library is open while the app runs.

1. **Stage (now).** The chosen file is opened read-only and checked (integrity, a library from this or an older app, has photos). SQLite rewrites it into `restore-pending.sqlite3` in the library folder, which is checked again and published without replacing anything. The backup file and the running library are not changed. One restore can wait at a time; "Cancel the restore" removes it.
2. **Apply (next start).** Before the library is opened, the current `library.sqlite3` and its `-wal` and `-shm` files are moved into a new `previous-<UTC time>` folder (a name that already exists is never reused; a numbered one is made), and the staged copy becomes the library. Nothing is deleted: the previous library, WAL included, stays in that folder until the person removes it. If a step fails, files already moved are put back and the app stops with a message instead of creating an empty library; a staged file that no longer verifies stops the start with the library untouched.

What a restore does and does not bring back: photo records, locations, flags, settings and source folder paths. Original photos and previews are not in a backup, so on another computer photos show as missing until their folders are available (relinking source folders is not built yet). Previews are rebuilt.

Not verified: native Windows/macOS behaviour (moving open-database side files, hard links on removable drives), and a restore across operating systems. Tested on Linux: staging rules, applying with a live WAL present, undo, no reuse of a previous folder.
