# Windows V1 checks, rerun on main 2cde7f3 (2026-12-18)

Follow-up to [v1-checks-windows-2026-12.md](v1-checks-windows-2026-12.md): the Windows rows that failed
or were not run there, redone on current main after #204, #205, #207 and #215. One developer
machine, synthetic photos only (the shared generator, `docs/test-photos.md`), isolated profiles
(`PHOTO_MAPPER_PROFILE` under `<temp>`), online maps on only where a row needs them.

Environment: Windows 11 build 26300, x64, 2560x1440 at 100 percent, WebView2 159.0.4402.55,
app 0.8.1 built from main 2cde7f3 (release exe, SHA-256 `68CD0D32EA7858524110E61362379A45B0770F05C392E6639E4C7D6B426CFF50`).
The #214 row was repeated on the head of PR #220 (3c4a8fc, exe SHA-256 `B32339A3EFEA4B2E4D94CFCD52AB2913F4F483B6B87310F71C88EAA55FB65E61`).

Method: the app was driven through its WebView2 debugging port for in-page steps and through the
native file dialogs for pickers; screenshots came from the page itself. Two generator sets were
added for this run (`antimeridian`, `truncated`); see `docs/test-photos.md`.

## Results

| Check | Result | Evidence |
| --- | --- | --- |
| Google satellite embed draws; marker aligned | PASS | Show on map on a Paris photo at zoom 16: the marker sits on the Tour Eiffel label. After a far jump the map is covered by a flat panel for about 5 to 13 s before tiles show, at Paris and at the seam alike (see the 180 degree row). |
| Credit row, map under 724 px (704, 722 and 723.5 px wide) | PASS | Layers thumbnail bottom left and camera button bottom right both visible, no blur patch, logo and links row (Keyboard shortcuts, Map data, Terms) visible; at 723.5 px "Terms" ends just inside the edge. |
| Credit row, map 780 px or wider (784 to 836 px) | PASS | Layers button cut off, logo and the whole links row visible, blur patch over the camera button. |
| Map widths from 724 to 779 px | BLOCKED | Not reachable by window size: the side panel layout jumps from a 723.5 px map to a 784 px map. |
| Own "Google" pill hidden, status messages still show | PASS | No pill over the map; the import banner still shows over it. |
| One-row, multi-credit printed page (#204) | FAIL | Printed over Google at an area view (key page and sheet pages of a 2-area set): the foot of the map shows the same line "Map data ©2026 Google" about nine times side by side, and at the zoomed-in area the full provider line repeats in tiny type, with the camera button visible at the bottom right. Already tracked in #221; confirmed on Windows. |
| Print over Google satellite at default window (1296x839) | PASS | Paris at eight zoom levels (16 down to 9): "The page shows 1 photo. 735 to 953 KB PDF." Not refused at any level. |
| Print over Google street map at default window | PASS | Four previews at different zooms: 500 to 574 KB PDF, not refused. |
| Key page over Google satellite | PASS | Set of 2 areas with key page, imagery ticked: preview of 3 pages, 2.5 MB; saved PDF has 3 pages. Not refused. |
| Blank tiles near 180 degrees (#218) | PASS (explained) | `antimeridian` set. Satellite at zoom 16 on Taveuni (+179.95 and -179.95): cover for 3 to 6 s, then imagery on both sides with the marker at the centre. Equator +/-179.999: Google serves a plain light grey open-ocean picture at zoom 16 on both sides, with the app's 180 degree grid line beside the marker. OpenStreetMap and the 2016 satellite draw there; the aerial layer says it covers the US only. The blank is the page-swap delay plus Google's empty ocean, not a tile failure at the seam. |
| Import manifest on main (#214) | FAIL (reproduced) | `truncated` set (5 whole, 5 cut-off with EXIF, 1 text file named `.jpg`): "Import finished for 11 selected files. 10 new photos added. 1 file could not be imported." Expected 5 added, 6 not imported. |
| Import manifest on #220 head | PASS | Same set: "5 new photos added. 6 files could not be imported." |
| Export, `names` set, empty folder | PASS | "13 new files will be copied." then "Export finished: 13 of 13 originals copied."; names and SHA-256 equal the originals. |
| Export, same folder, Skip | PASS | Preview "0 new files will be copied ... 13 already there with identical contents, left alone."; result "0 of 13 originals copied. 13 photos skipped ..."; folder still 13 files. |
| Export, same folder, Keep both | PASS | Preview "13 photos already there with identical contents saved again as “name (2)”."; result 13 of 13; 26 files, all 13 "(2)" copies equal their originals, longest name 153 bytes. The read-only original stays read-only; its copy is not. |
| #149 close and lock release (see below) | PASS | Four trials. |
| #101 restore on schema 12 | PASS | Backup of a 3-photo library ("Saved ... (3 photos, 152 KiB) and checked it."), staged twice; each restart reported "Restored a backup with 3 photos when the app started" and kept `previous-<timestamp>`. |

Not covered: the generator has no NFC/NFD same-name pair and no name near 200 bytes, so the exact #213 and #212 shapes were not exercised by the shared sets (the earlier rerun used renamed `import-60` files for them). Esri and MapTiler need the owner's free keys and were skipped. The 500-file import, 1,000 real images and 10,000-file timing rows were not rerun.

## #149 restore-close retest (0.8.1)

Close was a real mouse click on the title-bar X (not an accessibility invoke); Alt+F4 was the standard
shortcut. An observer polled the process and tried an exclusive open of `library.lock` every 10 ms.
Times run from a timestamp taken just before the input call, so they include tool latency.

| Order | Restore staged | Input | Process gone (s) | Lock free (s) | Next start |
| --- | --- | --- | ---: | ---: | --- |
| 1 | No | Mouse Close | 0.7 | 0.7 | opened normally |
| 2 | Yes | Alt+F4 | 0.4 | 0.4 | restore applied, previous library kept |
| 3 | Yes | Mouse Close | 0.4 | 0.3 | restore applied, previous library kept |
| 4 | No | Alt+F4 | 0.3 | 0.2 | opened normally |

No process was killed. The earlier ten-second persistence did not recur. One trial per case cannot rule out intermittent delays. A first attempt at row 2 had an unusable timestamp (about ten seconds of tool delay before the key press) and was repeated.

## Cleanup

Temporary profiles, fixture folders, export folders and builds were deleted after the run.
