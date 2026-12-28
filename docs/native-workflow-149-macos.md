# macOS native full-workflow check (issue #149, macOS part)

Measurement only: no app code was changed. Synthetic data only. The Windows part is reported separately.

## What was tested

- `main` at `14ff7295163c8164ff23690887f9e9d8b545423b`, clean tree, lockfiles unchanged after the build.
- Built as [b4-build-procedure.md](b4-build-procedure.md) says for macOS: `npm ci`, `npx tauri build --bundles app -- --locked` (Tauri CLI 2.13.0). The `.app` is ad-hoc signed and `codesign --verify --deep --strict` passed. App version shown in Settings: 0.4.0 (schema 9).
- SHA-256 of `Photo Mapper.app/Contents/MacOS/photo-mapper`: `951ec753cb4d1ef88902e6def3c511cdad1a8517a8d3bc87655a7fa4305114a0`.
- macOS 27.0.1 (26A434), Apple M5. Node 22.23.5, npm 10.9.9, rustc and cargo 1.100.1.
- `PHOTO_MAPPER_PROFILE` was a new empty folder in the OS temporary directory. Settings showed "Isolated temporary profile". The "Show the OpenStreetMap street map" box stayed off throughout, and no online-map request was made on purpose.
- The window was driven with computer-use (clicks and the native file pickers). Quit timing was recorded by a separate poller.
- Fixtures (all fabricated, 9 files): three JPEGs with a hand-written GPS EXIF block (two top-level, one in a subfolder), one JPEG without GPS, two PNGs, one byte-identical copy of a JPEG under another name (a duplicate), one deliberately broken JPEG (24 bytes, valid start marker only) and one small synthetic ASCII DXF (a closed polyline and a circle).

An earlier attempt drove a different, older build of the app that was still running with the same bundle ID and the normal library. Its results are discarded and are not in this report; the fabricated rows it added were removed afterwards. Everything below is from the isolated build above, confirmed through the profile line in Settings.

## Originals

SHA-256 of all 9 fixture files was taken before the run and again after it (the source folder was renamed once for the relink step, so the after-hash was taken at the new location). All 9 hashes are identical. Nothing was written into the source folders by the app.

## Results

| Step | Result | Notes |
| --- | --- | --- |
| Launch | PASS | One window, empty library, fixture points shown only while the library was empty. |
| Import | PASS | First pick of 5 files: 4 added, 1 could not be imported (the broken JPEG, listed under "Files not imported"). Second pick of 3 files: 2 added, 1 duplicate skipped. Library: 6 photos, 3 with a location. |
| Preview | PASS | Selecting a photo shows its preview, name and Flag button. |
| Pan | PASS | Dragging the map moved the marker; zoom buttons present. |
| Filter | PASS (scope), INCONCLUSIVE (camera, date) | "In current view" correctly narrowed the list from 6 to 1 after panning, and "All" restored 6. The fixtures carry no camera make or capture date, so the camera and date controls had nothing to filter and were not exercised. |
| Export | PASS | All 6 photos copied into an empty folder; each copy is byte-identical to its original (`cmp`). The result panel blocks Import and Add a drawing until it is dismissed; that follows `canStartImport` in the code. |
| CAD import | PASS | The DXF was accepted and listed with a card, not placed on the map. Placement was not exercised. The card read "2 lines, in metres"; the geometry was not otherwise checked. |
| Print to PDF (prepare and save) | PASS | Preview was drawn ("The page shows 1 photo", the one photo in the current view, 1.4 KB). Save PDF wrote a file that starts with `%PDF-` (1404 bytes). No drawing was placed, so none was on the page. The PDF was not opened in a viewer. |
| Backup | PASS | A checked backup of 6 photos (112 KiB) was written; the copy opens and `PRAGMA integrity_check` returns ok. |
| Restore and restart | PASS | Restore staged ("Quit and reopen the app to restore it"), app quit, reopened: Settings reported a restored backup of 6 photos and the previous library kept in a `previous-…` folder inside the profile. 6 photos present. |
| Relink | PASS | After the source folder was renamed, a restart showed "6 photos have a missing original". Relinking the top folder reported 4 photos found with identical content; relinking its subfolder reported 2. Originals were not touched. |

## Quit

Process exit and library lock were polled every ~0.1 s. "Window gone" is when the app's window disappeared from the screen. The lock was tested by taking an exclusive non-blocking `flock` on `library.lock`; it was not obtainable while the app ran. No process was killed.

| Quit method | Restore staged | Exit relative to window gone | Lock free |
| --- | --- | --- | --- |
| Cmd-Q | no | within the 0.1 s polling step | at exit |
| Close button (mouse click) | no | within the 0.1 s polling step | at exit |
| Cmd-Q | yes | about 0.1 s after | at exit |
| Close button (mouse click) | yes | within the 0.1 s polling step | at exit |

All four exited promptly; closing the last window quits the app on this build. The Cmd-Q with a restore staged was followed by a restart that applied it (see above). After the staged restore followed by a Close click the app was not restarted, so a second restore application was not checked.

## Not covered

- Camera and date filtering, CAD placement and a drawing on the printed page.
- A real PDF viewer check, a large library, and any real photo or CAD data.
- Running the same steps through VoiceOver, or with the window hidden.
- Other macOS versions.

## Cleanup

The temporary profile (including its staged-restore leftovers), export, backup and PDF folders, the fixtures, the clone and build outputs, and the per-profile WebKit store for this profile were deleted afterwards. No other WebKit store was touched.
