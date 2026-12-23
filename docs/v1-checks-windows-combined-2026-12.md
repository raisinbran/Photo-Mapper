# Windows combined check of the finished app changes (2026-12-23)

Native run on Windows 11, 150% display, app 0.8.1, main `54a7d04`, isolated profiles, made-up photos. Run in two sittings on the same build. Driven through the WebView debug port and window messages.

| Build item | Value |
| --- | --- |
| `photo-mapper.exe` SHA-256 | `49e1beb14a96175b7e77a8e847a3711b3f88d020b0b64a081a3735cff38ba3bf` |
| NSIS setup SHA-256 | `50c1a6e1902593e075373b1d586b9d38c292dc96a35c778d8f94ee0820f5c3de` |
| MSI SHA-256 | `f8adf797b1c8fbb23ad49d55abeeb0244de35bb76d0932a29500bd7c604a45d9` |

| Check | Result | Note |
| --- | --- | --- |
| `npm run check` | PASS | 533 tests |
| `cargo test --locked` | PASS | 574 + 1 + 13 + 7, one ignored |
| Google satellite and street, default window size (#256) | PASS | No camera or layers button; logo, credit and "Terms" whole. Show on map reached the Paris photo. |
| Blue theme and title-bar icon, dark and light (#257) | PASS | Map and publish screens seen. |
| Typed date; empty date box stays faint after a screen switch (#261) | PASS | Dark theme. |
| Publish to PDF live preview over Google street (#259) | PASS | Follows paper and orientation. |
| Saved A4 PDF over Google street | PASS | One page, one Google credit. |
| 500-file import into a fresh library | PASS | 480 added (448 located), 10 duplicates, 10 not imported. |
| 500-file import cancelled, imported again, relaunched, imported a third time | PASS | "Import cancelled after 20 of 500 files. Finished files were kept." Then 480 and 448; the third import added nothing. |
| Google map at widths 700, 705, 711, 716, 720 and 723 px (satellite, Paris) | PASS | Logo and "Terms" whole, no grey square or camera button. |
| Google map in a 2400×1350 client area, after zooming | PASS | Not true full screen. |
| Dark Projects and Publish screens (#257, #258) | PASS | |
| World-view publish over Google | PASS | Refused with "Publish an area nearer the equator." |
| Publish over Google satellite with Wi-Fi off, then on | PASS | Offline: "Google's map did not load for page 1, so no PDF was made." Online again: Try again made the preview. |
| Import banner and stopped-export note at the minimum window (960×600 CSS) (#252) | PASS | Short note, photo panel reachable. |
| Same notes forced to 640×400 CSS by script | OBSERVATION | Narrow column with overlapping Dismiss. Below the app's minimum size, so a user cannot drag to it. |
| Four synthetic drawings: units, placement | PASS | EPSG 32610 for the metric file, 2227 for the feet files. Map view seen for the 2227 drawings. |
| Unitless DXF: override on, off (asks first), on again | PASS | |
| Wrong zone (EPSG:2226) | PASS | Refused: the drawing lands outside the region given. |
| 10,000-photo catalog | PASS | 10,000 added and located. Relaunch: map usable 535 ms after the map started; pan and zoom median 8.3 ms, 95th percentile 9.6 ms; name filter 21 ms. |
| Workflow (#149), online maps as off by default: import, preview, export, publish, back up, restore, relink | PASS | 40 added, cut-off file refused; 40 exported copies match the originals; a flag set after the backup was gone after restore; 40 relinked; originals unchanged by hash. |
| Close with and without a restore staged | PASS | Process gone within 2 s both times. Closed by window message, not a mouse click or Alt+F4. |

## Added later the same day

| Check | Result | Notes |
|---|---|---|
| Zoom to drawing with Google satellite selected | **FAIL**, fixed in PR 264 | The camera did not move. The street map zoomed correctly. |
| The same, on the PR 264 build (54a7d04 plus the fix), Google satellite and street | PASS | Window resizing still reloads Google's map. |
| Maximized window, Google satellite | PASS | Logo, credit and "Terms" whole. |
| Drawing hide and show, layers off and on, remove, add again and place | PASS | Seen on the Google map, PR 264 build. |
| Close with a restore staged, by the close-button message and by the Alt+F4 message | PASS | Posted to the app's window, not real mouse or keyboard input. Gone within 2 s each time. |

Also seen: the import banner covers the map picker until dismissed.

## Not run

Full screen without a title bar (maximized was checked); closing by real mouse click or keypress; installers, installed notices and the rebuild comparison (candidate-package stage). The frozen commit for packages must include PR 264.
