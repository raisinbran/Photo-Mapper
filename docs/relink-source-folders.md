# Relinking a source folder

When a library is moved to another computer, or a drive letter or mount point changes, the originals stay where they were and the catalog keeps pointing at the old location. Relinking points one source folder at the new location, once, instead of per file (dev-plan 05).

What the backend does (`relink.rs`, commands `list_roots` and `relink_root`):

- The person chooses the new folder with the native folder picker, opened by Rust. The renderer gets no dialog permission.
- Every photo of that source folder is looked up by its recorded relative path in the chosen folder, through the same link-refusing resolver the app uses for originals, and accepted only if its size and SHA-256 equal what was imported.
- A file with the same name but different content refuses the whole relink and changes nothing. A folder where none of the photos is found also changes nothing.
- Otherwise the folder's path is updated and every photo's present/missing state is rechecked. Photos not found at the new location stay missing; the person can relink again after copying the rest.
- A location already used by another source folder is refused. Merging two source folders is not done.
- Nothing is copied, moved or deleted.

The check reads every matching file once, so a large folder takes as long as the startup file check does when files have changed. It waits for any running import or export and cannot be cancelled.

Settings > Library > Source folders lists each folder with its photo and missing counts and a "Choose new folder…" button; the app reloads the map afterwards. Not verified: the native folder picker on Windows/macOS.
