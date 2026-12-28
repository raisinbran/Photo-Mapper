# macOS V1 checks (2026-12)

All photos, folders and DXF files used were synthetic, made for this run. Every app launch used an
isolated library (`PHOTO_MAPPER_PROFILE` pointing at a new empty folder under `<temp>`), through a
throwaway `.app` wrapper holding a copy of the release binary (ad-hoc re-signed, so its hash differs
from the one below). Fixtures lived in `<fixtures>`; libraries in `<profile>`. No app code was
changed. Results: PASS, FAIL, INCONCLUSIVE or NOT RUN.

## 0. Build identity

| Item | Value |
| --- | --- |
| Commit | a30cd7f927f3e311226061678106b1e071f33864 (main after PRs #198, #199, #200) |
| App version | 0.8.1 (+23 changes) |
| macOS / hardware | 27.0.1, Apple M5 |
| Web view | system WebKit 22625 |
| MapLibre GL JS | 6.21.0 |
| Release binary SHA-256 | 336c8f155c213b23198aff6141cd35721308771fb025a55313b7e1821b8cc89d |
| `npm ci` | 0 vulnerabilities |
| `npm run check` | 49 test files, 494 tests passed |
| `cargo test` | 567 passed, 0 failed, 1 ignored (plus 1 other passing test) |
| Privacy hook | installed and passing |

## 1. Restore a Windows backup

| Check | Result | Note |
| --- | --- | --- |
| Restore a Windows test backup | NOT RUN | No Windows backup or fixture folder was brought. |

## 2. Upgrade from an older schema (R11)

Old build: the commit before the schema change (schema 9 per its commit), fresh library.

| Check | Result | Note |
| --- | --- | --- |
| Old build library: 40 photos (30 with a location, 10 without, two PNG), a unitless DXF with a US survey feet override and two control points, two flagged photos | PASS | Set up as planned. |
| Current build opens it with no message | PASS | No notice at launch. |
| Counts after upgrade | PASS | 40 photos, 30 with a location; schema shown as Version 12. |
| Flags, unit override and control points kept | PASS | Identical to before. |
| Backup | PASS | "Saved photo-mapper-library-<timestamp>.sqlite3 (40 photos, 164 KB) and checked it. Your original photos are not in it." |
| Fixture files unchanged (SHA-256) | PASS | 0 mismatches. |

The schema number before the upgrade was not read from the database; the commit history says 9.

## 3. Export safety on APFS (#101, R09)

Eight photos, each in its own folder: NFC and NFD "café", "ß", "SS", a long extension, two read-only
originals (0444) and a plain file.

| Check | Result | Note |
| --- | --- | --- |
| Export to an empty folder, "Keep both" | PASS | "8 of 8 originals copied". NFD café saved as "café (2).jpg" and SS as "SS (2).jpg": APFS folds ß/SS and NFC/NFD into one name, and the app's dialog named both. |
| Copies match originals (SHA-256); originals unchanged | PASS | Originals still 0444. Copies are 0644 (the read-only bit is not carried over). |
| Existing read-only file with a clashing name is never replaced | PASS | Dialog: "1 match a folder, link, read-only or unreadable file; skipped and never replaced." Result "5 of 8 originals copied", per-photo "Skipped" reason shown, decoy hash unchanged. |
| Replace option | NOT OFFERED | Only "Keep what is in the folder and skip those photos" and "Keep both" exist. |
| Kill during a 2,000-photo export, then relaunch | PASS | Map page notice: the last export did not finish because the app stopped; export again, review name conflicts, check skipped and failed photos. |
| Leftover temporary file from a real kill | INCONCLUSIVE | Two kills (about 1 s after the first copy, and 0.15 s after a temporary file appeared) left no temporary file behind, so the real wording could not be produced. |
| Stale temporary file in the destination (synthetic, 2 hours old) | PASS | Export of 2,000 finished ("2000 of 2000 originals copied"), then "Possible leftover files (1)… the app has not touched it… delete it yourself." File untouched. |
| Fixture files unchanged (SHA-256) | PASS | 0 mismatches. |

## 4. 1,000 full-size photos (R12, #169)

1,000 synthetic JPEGs, 4000×3000, about 2.5 MB each, GPS inside about 3 km, three cameras. Online maps off.

| Check | Result | Note |
| --- | --- | --- |
| Import | PASS | About 26.6 s; "1000 new photos added… 1000 with a location." |
| Pan/zoom 5-second test, 3 runs | PASS | 299 frames, median 17.0 ms, p95 18.0 ms, slowest 21.0 / 20.0 / 20.0 ms. |
| "Time pictures here", 3 runs | PASS | "No new preview requests" median 33–34 ms, p95 49–50 ms; 0 not ready within 3 s. |
| Filters (camera, date "To") | PASS | Camera change updated the list within about 1 s; date change in under about 0.3 s (read from still captures, not a recording). The button read "More filters (N on)". |
| "Map usable after" | INCONCLUSIVE | 58.8 s and 58.6 s in the session that did the import (unexpected); 725 ms on a cold relaunch of the same library. Not investigated. |
| Hover cards (42 distinct photos, about 1 s dwell, two passes) | PASS | "Picture already in memory: median 34.0 ms, 95th percentile 37.0 ms, slowest 68.0 ms, over 48 cards" (needs 150 ms or less over 30 or more). Picture read when the card opened: median 33.0 ms, p95 98.0 ms, over 34 cards. 0 closed early, 0 with no picture. |
| Memory (`footprint`, app plus its web-view helpers) | RECORDED | After import about 366 MB (app 81, web content 259, GPU 21, network 6). After diagnostics about 405 MB (app 44, web content 310, GPU 43, network 8). |
| Fixture files unchanged (SHA-256) | PASS | 0 mismatches. |

## 5. Printing (#103, #192, #196)

Online map on, in the test library only. Three synthetic photos in central Washington DC.

| Check | Result | Note |
| --- | --- | --- |
| Set of two areas over the USGS aerial layer, key page plus two sheets (3 pages, 1.6 MB), rendered and viewed | PASS | On the key page the blue frames sit on a white edge and "1 Area 1" / "2 Area 2" read clearly on their white tags. Photos shown as red dots with "3 photos" in the legend; scale bar and north arrow present. |
| USGS credit on the page | PASS | "USDA, USGS The National Map: Orthoimagery. Map services and data available from U.S. Geological Survey, National Geospatial Program." |
| Save, then replace the saved set with a new publish | PASS | The system asked to replace, then the app asked again; notice: "Replaced Print set 1.pdf with the new file." (says "file", not "page"). |
| Google satellite, one Letter page, network off after the map drew | PASS | The window showed "Capturing Google's map, picture 1 of 4. Keep this window open." Then the panel showed: "Google's map did not finish loading. Check the connection, or untick "Print the map imagery" and make the page again." No page was made and the app stayed usable. Network turned back on afterwards and confirmed. |

The two areas were made from the current view at two zoom levels, so one frame sits inside the other.

## 6. Layout (#185, R13)

Window sizes tried: about two thirds of the screen (1140×740 points), 1280×720 and 960×600, in Dark and Light.

| Check | Result | Note |
| --- | --- | --- |
| Photo list in reach with filters folded behind "More filters" | PASS | All six combinations (three sizes, two themes). |
| Unfold and refold | PASS | Unfolded at every size; the list stays reachable. At 1280×720 and 960×600 the open filter block scrolls inside its panel (the sort control or "Use map view as area" is partly cut off until scrolled). Refold returns the list. Unfolded was looked at in Dark at two thirds and 960×600, and in Light at 1280×720; the other combinations were checked folded only. |
| Button names hidden filters on | PASS | With the "No date" filter set to "Only these" the button read "More filters (1 on)" and the panel said "0 of 3 match…". Checked in Dark at two thirds. A date filter was not tested: typing into the date fields did not set a value (the fields stayed on their placeholder), so the "No date" filter was used instead. |
| Tab order from the file-name search | PASS | File-name search, More filters, Clear, All, In current view, Sort, then the photo list. |

## 7. Notes for follow-up

- The "Map usable after" reading of about 58 s after a large import in the same session is unexplained.
- Exported copies are 0644 even when the original was read-only.
- On APFS, "ß" and "SS", and NFC and NFD "café", collide and are saved as "name (2)".
- One synthetic fixture photo had GPS seconds rounding to 60.0 and imported as "No location"; this is a fixture quirk.
