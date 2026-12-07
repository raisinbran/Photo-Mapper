# Library backup

Settings > Library > Back up library... writes a copy of the catalog database to a folder the person chooses.

- Made by SQLite (`VACUUM INTO`) inside one consistent read, so it is safe while the library is open and other work continues afterwards.
- Written under an owned temporary name, then reopened read-only and checked (`integrity_check`, schema version, photo count equal to the library) before it gets its final name `photo-mapper-library-<UTC time>.sqlite3` by hard link, so an existing file is never replaced. A name clash adds " (2)" and so on.
- Holds photo records, locations, capture data, flags, settings and the source folder paths. It does not hold original photos or the preview cache (previews are rebuilt). It is as sensitive as the library: locations and local folder paths.
- Needs a destination that supports hard links (see export-limits.md); otherwise it fails with a message and leaves nothing behind.
- Not yet built: restoring or moving a library to another computer and relinking source folders, and a restore test on a second OS. Opening a backup today means copying it over a closed library by hand.
- The library is locked for the duration of the copy, which is short for catalogs of thousands of photos; large catalogs have not been timed.
