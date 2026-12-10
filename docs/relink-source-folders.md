# Relinking a source folder

When a library is moved to another computer, or a drive letter or mount point changes, the originals stay where they were and the catalog keeps pointing at the old location. Relinking points one source folder at the new location, once, instead of per file (dev-plan 05).

What the backend does (`relink.rs`, commands `list_roots` and `relink_root`):

- The person chooses the new folder with the native folder picker, opened by Rust. The renderer gets no dialog permission.
- Every photo and every CAD drawing file of that source folder is looked up by its recorded relative path in the chosen folder, through the same link-refusing resolver the app uses for originals, and accepted only if its size and SHA-256 equal what was imported or last read.
- A file with the same name but different content refuses the whole relink and changes nothing. A folder where none of the photos or drawings is found also changes nothing.
- Otherwise the new path and the verified present/missing state of every photo of that folder are committed in one transaction (no second whole-library hash pass); if the commit fails, the old path and states stay. Photos not found at the new location stay missing. Choosing the folder's current location rechecks it the same way without redirecting, which is how to pick up files copied there later.
- A location already used by another source folder is refused. Merging two source folders is not done.
- Nothing is copied, moved or deleted.

The check reads every matching file once, so a large folder takes as long as the startup file check does when files have changed. It takes the same file-job lock as import and export, so it waits for a running one and a running export waits for it (the lock is in the command layer and has no automated overlap test). It cannot be cancelled.

Settings > Source folders lists each folder with its photo and missing counts and a "Choose new folder…" button; the app reloads the map afterwards, and import, export, backup, restore and relink pickers block each other in the UI (both directions), and every folder-list read is sequenced so an older answer cannot overwrite a newer one. Not verified: the screen in the real app and the native folder picker on Windows/macOS.

Verification opens each file once and takes its stamp from that handle before and after hashing; if the stamp changes while it is read, the photo is not verified and nothing is cached for it. A file replaced through its path after the open is not followed: the handle keeps reading the original bytes, and the stamp recorded is that handle's, never the replacement's (on Unix the rename itself changes the old file's change time, so that case ends as not verified; elsewhere it may verify the original bytes with their own stamp). A replacement can never inherit a stamp for bytes that were not hashed. The same check now backs the startup file check.
