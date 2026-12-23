# macOS combined check of the finished app changes (2026-12-23)

Native run of what was still unchecked on macOS: the live Google map (#256), the blue theme and icon
(#257), the shorter text (#258), the live preview in Publish to PDF (#259), and what the
[final run](v1-checks-macos-final-2026-12.md) left over. macOS 27.0.1, Apple M5, app 0.8.1.
Isolated profiles under `<temp>`, synthetic photos and drawings from the shared generators (0
mismatches). After the run all 1,611 fixture files still had their first SHA-256.

## Builds

| Build | Used for | Executable SHA-256 |
| --- | --- | --- |
| main `5ca7098` | Rebuild comparison | `691b409ca4187b871e9f06676083557a783a91a91509397e070ee04b84736cf4` |
| main `95315e6` (adds #260) | Google, theme, text, PDF, small window, dates, 500-file import | `3b14215e24f4ab9cf249ce71af6e98c16716e3b5b8bccdabf1cb35551eb1a562` |
| `95315e6` plus the date box fix (#261) | That fix, stopped export, drawings | `dcd43018545713cf654ca46c82c980738d506f51c06df543ba8b31b10cd20126` |

The window checks ran in a copy with another bundle identifier, so the owner's app and library were
not touched.

| Check | Result | Note |
| --- | --- | --- |
| `npm run check` on `95315e6` | PASS | 533 tests |
| `cargo test --locked` | PASS | On `5ca7098`: 592 + 1 + 13 + 8. On `95315e6` plus #261, which has the same Rust code as `95315e6`: 593 + 1 + 13 + 8. One ignored in each. |
| Rebuild from a second clone in another folder, `5ca7098` | PASS | `RESULT: identical` for the whole `.app`, same `LC_UUID`. Closes finding C of the final run (#246). Hashes in the [record](build/reproducibility.md). The `.dmg` was not built. |
| Licence and notice files in the `.app` match the repository | PASS | |

## Google maps (#256, #249)

| Check | Result | Note |
| --- | --- | --- |
| Satellite, street and terrain at the default size, and zoomed to the closest | PASS | No camera or layers button, no gray patches; logo, credit and "Terms" whole, also after pan and zoom. |
| Dragging the window edge, 1280 to about 1200 px wide, then to 960×600 | PASS | The map fills its space and the credit stays whole. Closes finding B. The exact 700 to 723 px map widths were not measured. |
| Full screen | NOT RUN | |

Seen, not a failure: **Show on map** to a far place leaves the map white for about 6 s during the
flight, and a blank strip can show at the right and bottom for a moment until Google's page reloads.
It settles with the photo on its place.

## Publish to PDF (#259, #250, #253)

| Check | Result | Note |
| --- | --- | --- |
| Preview appears in the menu, over Google satellite | PASS | About 12 s for the first one. A new title reused the pictures and showed in about 1 s; Portrait took new ones. |
| Saved Google PDF, Letter | PASS | One page, 948 KB. Sharp, no visible seams, the photo on its place, one Google credit. |
| 960×600, Light: all settings, preview and Save in view, paper names whole | PASS | |
| Refusal when Google's map did not load | NOT RUN | Needs the network off, which would have cut the remote run. Passed on Windows with a simulated loss. |

## Theme and text (#257, #258)

| Check | Result | Note |
| --- | --- | --- |
| Icon in the app file and in the Dock | PASS | |
| Light: Map, Settings, Publish, Projects, Drawings | PASS | White text on the blue buttons is readable. |
| Dark: Map, Settings, import and export messages, Drawings | PASS | |
| Dark: Publish and Projects | NOT RUN | |
| Settings: short text, each button next to its own field | PASS | |

## Small window and dates (section 3)

| Check | Result | Note |
| --- | --- | --- |
| 960×600, Light, More filters open | PASS | From and To stacked and whole; + and − not covered. |
| Typed From and To dates | PASS | Tab or an arrow key moves between month, day and year, as in every macOS date box. 6 photos of 2024-06-01: From 01/15/2024 lists 6, To 05/31/2024 lists none. |
| Empty date boxes after a screen switch | FAIL, fixed in #261 | Both boxes showed today's date in the full text colour, as if set, while no filter was on. Every screen switch did it. With #261 they stay faint in Light; Dark was not looked at. |

Seen, minor: a typed date that does not exist (06/31/2024) is ignored, but stays in the box after **Clear** until More filters is closed and opened.

## 500-file import (section 4)

| Check | Result | Note |
| --- | --- | --- |
| Fresh library, not cancelled | PASS | 480 added, 10 duplicates skipped, 10 could not be imported. |
| Cancelled part-way | PASS | "Import cancelled after 122 of 500 files. Finished files were kept." 112 photos. |
| Imported again, then relaunched | PASS | 368 added, 112 already in the library. 480 photos, 448 located, before and after the relaunch. |
| Imported a third time | PASS | Nothing added. |

## Stopped export (#252)

The app was killed after about 126 of 1,000 copies. On the next start the list shows "The last export
did not finish. 1 leftover file may hold private photo data." with **Show details** and **Dismiss**.

| Check | Result | Note |
| --- | --- | --- |
| Note short and whole at the default size and at 960×600, filters in reach | PASS | |
| Details name the folder and the leftover file | PASS | The app left the file alone, as designed. |

## Drawings (section 9)

`c3d-site-unitless.dxf`, dark theme, 960×600.

| Check | Result | Note |
| --- | --- | --- |
| No unit: a coordinate system cannot be used yet | PASS | "Choose a DXF unit override above first, or use control points." |
| Override to International feet | PASS | "9 lines, in international feet." |
| Wrong zone (EPSG:2226) with a region around the site | PASS | Refused: "With that system the drawing lands outside the region you gave. The zone or the system is probably wrong." |
| Right zone (EPSG:2227) | PASS | Placed and drawn: property outline, road with its arc, structures, contour line. The datum note shows. |
| Back to No override | PARTLY | Asks first: "Changing to no unit declared removes this placement." Cancel kept the unit and the placement. The change itself, and setting the unit again, NOT RUN. |

## Not run

The items marked above, the `.dmg`, and the Playwright suite (its browser is not on this Mac; CI runs
it). The leftover window steps were stopped when screen control ended.
