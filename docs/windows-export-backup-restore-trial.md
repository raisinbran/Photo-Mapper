# Windows trial: export, library backup and restore

One run on a developer Windows machine, driving a locally built release exe with synthetic photos. Evidence is observations from one session, not a security audit.

## Scope and limits

- Commit under test: `d1726bb` (origin/main, includes #56 backup and #57 restore).
- Windows 11 Pro for Workstations, build 26300, x64. WebView2 runtime 158.0.4370.61. Node v26.13.0, Cargo 1.99.1.
- The only file system on this machine was NTFS on one fixed drive (C:). **Not tested:** a destination on another drive, a removable drive, exFAT/FAT, a network share, or a cloud-synced folder. The "hard links are refused on FAT/exFAT" claim in `export-limits.md` is therefore still unverified on Windows.
- Not tested: macOS, power loss, a restore across operating systems, relinking source folders.
- Synthetic data only: small JPEGs with generated EXIF (GPS and capture time), plus padded files for the cancel test. A temporary library profile (`PHOTO_MAPPER_PROFILE`) was used. No real photos or real library were touched. Test destinations were reached through a directory junction so the native folder picker could open them; it was removed afterwards.
- The windows were driven by mouse and keyboard through the native Windows pickers; the keyboard could only type into the picker's file-name box, so folders were chosen by double-clicking.
- Not exercised: a hard kill during the middle of an export, a `.part` cleanup failure, a backup whose temporary copy cannot be removed.

## Automated checks

| Check | Result |
| --- | --- |
| `cargo test --locked` | 121 passed, 0 failed, 1 ignored |
| `npm test` | 84 tests in 15 files passed |
| `npx tauri build --no-bundle` | succeeded, 2m 41s |

## Import

- Selecting files in the native picker imported 3 + 3 + 21 + 8 + 1 photos with GPS; counts shown in the result card matched ("N photos in the library, N with a location").
- A file larger than 512 MB was refused with "Larger than 512 MB" (three 1 GB test files). Smaller padded files (40 MB, 480 MB) imported.
- The picker opens in Documents, then remembers the last folder.

## Export originals

All on NTFS, destination in the same drive as the sources.

| Case | Observed |
| --- | --- |
| Two photos named `IMG_0001.jpg` from different folders, plus an existing different `IMG_0002.jpg` in the destination, "keep both" unticked | "Export finished: 4 of 6 originals copied. 2 photos skipped because a file with that name was already there." The existing file was byte-for-byte unchanged. Copies matched the source (SHA-256). |
| Same destination again with "keep both" ticked | "6 of 6 originals copied." Names `IMG_0001 (2).jpg`, `IMG_0001 (3).jpg`, `IMG_0002 (2).jpg`, and so on. Nothing replaced. |
| Cancel while exporting 35 photos (about 4 GB, with 480 MB files) | Click on Cancel changed the button to "Cancelling" while the current file finished, then "Export cancelled. 30 originals copied before it stopped. 1 photo skipped because a file with that name was already there. 4 photos not started." Files that were copied were intact (compared with `cmp`); no `.pm-export-*.part` file remained. |
| First cancel attempt with 40 MB files | The export finished in about 5 seconds before the click landed, so it was not a cancel test; repeated with larger files above. |

Hard links on NTFS: every final file shows a link count of 1 afterwards (`fsutil hardlink list`), so the temporary name is removed after the hard link is made. No `.part` file remained in any destination after any run. The skip and rename results show the "never replace an existing name" rule works on NTFS.

## Library backup

- Settings > Library > Back up library... to an empty folder: "Saved photo-mapper-library-20261207T032808Z.sqlite3 (35 photos, 96 KiB) and checked it." One file in the folder, no temporary leftovers.
- The window stayed responsive. The size is small because the library holds records, not photos.

## Restore: staging

| Case | Message |
| --- | --- |
| A text file named `.sqlite3` | "That file is not a Photo Mapper library backup." |
| A real SQLite file with a one-column `photo` table and nothing else | "That file is not a Photo Mapper library backup with photos." |
| The real backup | Staged as `restore-pending.sqlite3`; the card shows "A backup with 35 photos is ready. Quit and reopen the app to restore it. Your current library will be kept aside, not deleted." and a "Cancel the restore" button. The running library showed no change. |

After the real backup was staged, a 36th photo had been imported after the backup was taken, so the live library (36) and the backup (35) could be told apart.

## Restore: apply, and interruptions

1. **Kill between stage and restart.** I stopped the app with a forced kill (no clean shutdown) after staging. The profile kept `library.sqlite3`, `-wal`, `-shm` and `restore-pending.sqlite3`. On the next start the swap ran: the app showed 35 photos and Settings said "Restored a backup with 35 photos when the app started. Your previous library was kept in the folder previous-<time> inside the library folder." The previous folder held the old database, WAL and shared-memory file; opening a copy of it showed 36 photos, so the crash-image WAL was preserved with the old database.
2. **Kill while the app was starting.** With a restore staged again, I started the app and force-killed it after delays of 20, 40, 60, 80 and 100 ms, restarting after each kill. This hit real in-progress states:
   - 20 ms: nothing had changed.
   - 40 ms and 60 ms: the staged copy briefly had SQLite side files (`restore-pending.sqlite3-wal`, `-shm`, `-journal`) next to it, from the start-up re-check.
   - 80 ms: the `previous-<time>` folder and `restore-journal` existed, and the old files were still in place.
   - 100 ms: the swap had finished, the journal and staged file were gone, but a `library.sqlite3-journal` (a hot SQLite journal) was left next to the new library.
   The next normal start opened the library with 35 photos, the hot journal was gone, and the previous folder held the old library files. No kill left the app unable to start.
3. **Second copy of the app.** While the app was running, a second launch with the same profile exited within seconds with exit code `0xC0000409`. No window or dialog appeared. Run from a console, the message was printed only on stderr, as a Rust panic: "Another Photo Mapper window is already using this library. Close it and try again." The lock works and nothing was damaged, but a person double-clicking the exe would see nothing happen.
4. **Previous libraries.** After two restores there were two `previous-<time>` folders. Nothing was deleted, as documented.

## Findings and follow-ups

1. **Second instance fails silently on Windows** (see 3 above). The message exists but is only a panic on stderr, which a GUI exe on Windows does not show. Suggest showing it in a native message box (or any visible way) before exiting.
2. Not yet verifiable here: hard-link failure on FAT/exFAT or a network share; message shown there; behaviour of "keep both" on those. Needs another drive.
3. Cancel on a large file waits for that file to finish copying. With files up to the 512 MB import limit that was a few seconds.
4. A hot `library.sqlite3-journal` after a kill at the moment of first opening the restored library was handled correctly, but worth a test that leaves such a journal beside a freshly swapped-in library.
5. Still outstanding: macOS trial, power loss, cross-OS restore, relinking source folders.

## Follow-up: startup error dialog (2026-12-07)

Retest of finding 1 on the same Windows machine, at `2ac27e5` (includes #60), built with `npx tauri build --no-bundle`. Two copies of the release exe were started by a script against one temporary, isolated profile holding only the synthetic fixture points. The dialog was seen in a screenshot and dismissed with a mouse click.

| Check | Observed |
| --- | --- |
| Second copy | A dialog titled "Photo Mapper cannot open the library" with an error icon, the text "Another Photo Mapper window is already using this library. Close it and try again." and an OK button. It appeared about 0.3 s after launch, in front of the first window. |
| Window flash | None observed. Polling the second process's visible top-level windows (roughly every 16 ms at first) found only the dialog and the toolkit's small internal event-target window, which the first copy also has. No main window was seen. A window shorter-lived than the polling interval could be missed. |
| Dismissing with OK | The second process ended with exit code 1, and the same message was on its redirected stderr. |
| First copy | Still running and responding; its map zoomed on a click afterwards. It later closed normally with exit code 0. |

Finding 1 is resolved for the second-window case on Windows. Not exercised: dismissing with the title-bar close button or the keyboard, a launch by double-click, the other startup failures that use the same dialog (unresumable restore, database error, directory failures), and macOS.
