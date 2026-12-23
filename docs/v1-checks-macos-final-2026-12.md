# macOS final V1 checks (2026-12)

Run from `main` at 9777935 (includes #227–#232, #241, #242, #243) on macOS 27.0.1, Apple M5,
WebKit 22625, app 0.8.1, MapLibre 6.21.0. Isolated profiles under `<temp>`; fixtures from the shared
generator under `<fixtures>`; every set verified with 0 mismatches. Only the Mac block was run.

## Build identity (step 0)

| Item | Result |
|---|---|
| `npm run check` | PASS (50 files, 524 tests) |
| `cargo test` | PASS (581 + 12 + 8 + 1 passed; 1 ignored) |
| `npx tauri build --bundles app,dmg -- --locked` | PASS |
| Executable SHA-256 | `221b1919ff6047fbf174d2cc1c64711ea812b6e8b331d60f760fa95a9578d559` |
| `.dmg` SHA-256 | `b2cb2660a64e642441e79ee816e9d8cd63ee8270c7f43886a3fe04dbf2cd92b0` |

Other file hashes are in the macOS row of `docs/build/reproducibility.md`.

## Results

| § | Check | Result | Note |
|---|---|---|---|
| 1 | Windows backup restore | PASS | Run later on a build of `407a189` (0.8.1), not the build above, with a made-up Windows backup and fixtures. 40 photos (30 located, 1 flagged), 1 project, 1 tag, 1 drawing with 3 controls. Relink found 40 photos and 1 drawing with identical content. Fixtures unchanged. Online maps came back off, as designed. Minor: the drawings folder row says "(0 photos)" and its chooser says "these photos". |
| 2 | Google maps at default size (satellite, street): camera greyed with tooltip, logo and links whole | PASS | |
| 2 | Google full screen, links row incl. "Report a map error" | PASS | |
| 2 | Show on map up to closest zoom (Paris) | PASS | Page fills the map |
| 2 | Narrow map widths 700–723 px | INCONCLUSIVE | Reached about 692 and 720 px by scripted resize, not the exact widths. After a resize the camera button stayed live (white, no tooltip) until the next map move; see finding B. Not tried by hand-dragging the edge. |
| 2 | Sheet sets (#230) | PASS | |
| 3 | 1000 px wide, dark: More filters dates whole and stacked | PASS | |
| 3 | Import banner beside + and − at 1000 px, dark | PASS | |
| 3 | Typed dates | INCONCLUSIVE | Date picker opened; the typed value did not take |
| 3 | 960×600, Light, Export, Publish panels | NOT RUN | |
| 4 | Map usable after import of 1000 photos | PASS | 420 ms after the map started; 1122 ms on a fresh library. Pan during import was INCONCLUSIVE. |
| 5 | 180° meridian (Taveuni ±179.95): Google satellite, Google street, plain street | PASS | Markers on the correct sides of the line, no blank periods seen. Pan at 3 zoom levels on the plain street map; Google maps checked at the photo only. |
| 6 | Unfinished-export notice (#101) at default size | FAIL | Text cut off mid-sentence at first view; the rest is reachable by scrolling inside a small area |
| 6 | Same notice at 960×600 | FAIL | Shrinks to a thin sliver above the photo list |
| 6 | Workflow, hashing, backup/restore/relink | NOT RUN | |
| 7 | Publish to PDF, plain street map | PASS | Preview refuses while the map moves, as designed; after it stops the preview shows the map and the PDF saved (766 KB, 3 photos) |
| 7 | Google credit, cancel partway, network off, preview vs PDF comparison | NOT RUN | |
| 8 | Notices/licences in `.app` and `.dmg` match checkout | PASS | |
| 9 | CAD: metric LandXML (EPSG:32610), US-survey-feet LandXML (EPSG:2227), DXF in feet (EPSG:2227) | PASS | All placed; smooth alignments; datum-shift warning shown for NAD83. The DXF shows the property outline, diagonal, arc centreline and small manhole marks. |
| 9 | Layer toggle, take off the map and put back | PASS | Contour layer off and DXF off/on verified. |
| 9 | Unit change on the metric file and back | NOT RUN | Control not found in the Placement panel |
| 9b | MapTiler/Esri maps with the owner's keys, Google terrain | PASS | Run later on a newer build; see below |
| 9c | Rebuild comparison | Different | See below |

## 9b: keyed maps and Google terrain

Run on 2026-12-22 on a build of `f7652c9` (0.8.1, `npx tauri build --bundles app -- --locked`,
executable SHA-256 `62d4df979cf8a5c2c44a8178999f07c305bd9e5dc3eb12d8758227025fa5b288`), macOS 27.0.1,
Apple M5. The executable ran in a throwaway `.app` with its own bundle id, on an isolated profile with
the "places" fixtures (6 photos, 0 mismatches). The owner typed both keys into the app. The map was
switched by changing the app's stored choice while it was closed, not through the dropdown.

Each keyed map was checked over Paris at zoom 3, 12, 17 and 19 (topo and outdoor also over Yosemite at
12). None showed blank tiles or a "turned down your key" note, and the Paris photo's point sat on its
place (at zoom 3, inside the Paris cluster).

| Map | Result | Note |
|---|---|---|
| Esri imagery with labels | PASS | Labels sit on a clear background over the imagery; road names on the roads at 17 |
| Esri outdoor | PASS | Roads and labels sit where the imagery map shows them |
| MapTiler hybrid | PASS | MapTiler logo shown. Zoom 17 took more than a few seconds to fill in |
| MapTiler topo | PASS | MapTiler logo shown |
| MapTiler outdoor | PASS | MapTiler logo shown |
| Google terrain (embedded), Yosemite 8, 10, 12 | PASS | Shaded relief, clear at 8 and 10, very faint at 12; no contour lines. + stops at 12; point on its place, page fills the map |
| PDF over Esri imagery with labels (Letter) | PASS | Map under the photos, labels printed over the imagery (small on paper), one credit |
| PDF over Esri outdoor (Letter) | PASS | Map under the photos, one credit |
| PDF over Google terrain (Letter) | PASS | Map under the photo, Google's own credit once |
| Publish over MapTiler topo, printing box not ticked | PASS | Refused: "MapTiler's Free plan does not include printing its maps. If your MapTiler plan includes map printing (Flex or Custom), tick that box and make the page again; otherwise pick another map to print over." |

Credits, word for word:

- Esri imagery with labels: "Powered by Esri | Esri, Vantor, Earthstar Geographics, and the GIS User Community; labels: Esri, TomTom, Garmin, FAO, NOAA, USGS, © OpenStreetMap contributors, and the GIS User Community"
- Esri outdoor: "Powered by Esri | Sources: Esri, TomTom, Garmin, FAO, NOAA, USGS, © OpenStreetMap contributors, and the GIS User Community"
- MapTiler hybrid, topo and outdoor: "© MapTiler © OpenStreetMap contributors"
- Google terrain: Google's logo and "Map data ©2026 Google" (on screen, also "Keyboard shortcuts", "Terms" and "Report a map error")

## 9c: rebuild comparison

`compare_builds.py` on the two `.app` bundles: only `Contents/MacOS/photo-mapper` differs, in 48 bytes
(offsets 2184, 16 B; 7708668, 32 B). Everything else is identical. The `.dmg` also differs
(4170542 vs 4170471 bytes).

| | First build | Second build (other checkout path) |
|---|---|---|
| `LC_UUID` | B2D7E6B1-D09C-34AC-AD34-CCFA1F3C16A2 | 1974D2C0-81BC-3B87-AE46-832358A72F71 |
| CDHash | 34c78004ea2ae28e13a9753f6f1e36ac93496e44 | 0ebf752e836a92fd4570dcfc64abd18da976628a |

`codesign -dvvv` is otherwise identical: ad-hoc, flags 0x10002 (adhoc, runtime), 471+3 hashes,
CodeDirectory size 15288, 15 Info.plist entries, 13 resource rules and 3 files.

The 48 bytes are exactly: range 1 is the 16 `LC_UUID` bytes; range 2 is the 32-byte SHA-256 of the first
16 KiB page of the executable, stored in the CodeDirectory, which differs only because that page
contains the UUID. The CDHash differs as a consequence. No other difference exists in the executable.
Why the linker UUID changed is not determined (hypothesis: it depends on build path or inputs).

## Findings

All three were addressed on `main` after this run by #246; none has been re-checked on macOS.

- A. The unfinished-export notice is cut off at default size and nearly invisible at 960×600.
- B. After a window resize the Google camera-button cover is not re-applied until the next map move.
- C. The two builds differ in `LC_UUID`, so builds are not byte-reproducible on macOS.
