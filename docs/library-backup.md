# Library backup

Settings > Library > Back up library... writes a copy of the catalog database to a folder the person chooses.

- Made by SQLite (`VACUUM INTO`) inside one consistent read, so it is safe while the library is open and other work continues afterwards.
- One backup runs at a time (guarded natively, and the window keeps the running state and result while you move between screens).
- Written under an owned temporary name, then reopened read-only and checked (`integrity_check`, schema version, photo count equal to the library) before it gets its final name `photo-mapper-library-<UTC time>.sqlite3` by hard link, so an existing file is never replaced. If the temporary copy cannot be removed afterwards, or after a failure the removal fails for any reason other than the file already being gone, the result names the exact `.pm-export-…part` file that may remain, because it holds the same private data. The name only, never a full path. A name clash adds " (2)" and so on.
- Holds photo records, locations, capture data, flags, settings and the source folder paths. It does not hold original photos or the preview cache (previews are rebuilt). It is as sensitive as the library: locations and local folder paths.
- Needs a destination that supports hard links (see export-limits.md); otherwise it fails with a message. It normally leaves nothing behind; if removing its own temporary copy also fails, the message names that file.
- Not yet built: restoring a backup, moving a library to another computer and relinking source folders. There is no supported restore yet; do not copy a backup over a library by hand (that would lose the current database and WAL state). A safe, tested restore comes first in a follow-up.
- The library is locked for the duration of the copy, which is short for catalogs of thousands of photos; large catalogs have not been timed.
