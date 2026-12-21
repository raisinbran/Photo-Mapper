# Photo Mapper V1 final checks on Windows (December 2026)

Partial run. Sections marked NOT RUN were not reached in this run; none of them is a pass.
All data is synthetic. Paths are written as `<temp>`, `<profile>` and `<fixtures>`.

## Build identity

| Item | Value |
| --- | --- |
| Commit | `97779357165066889bfc45e94418d4128863c666` (main, includes #241) |
| Windows | build 26300 (Windows 10 Pro for Workstations) |
| WebView2 | 159.0.4402.72 |
| Node / rustc | v26.13.0 / 1.99.1 |
| `npm run check` | 50 test files, 524 tests passed |
| `cargo test` | 562 + 1 + 12 + 7 passed, 1 ignored, 0 failed |
| Build | `npx tauri build --bundles nsis,msi -- --locked` |

| File | SHA-256 |
| --- | --- |
| `photo-mapper.exe` (8,359,424 bytes) | `a6e5f22d1fa9418ddb40e8c0d9a736513f178ce7d9c422d4c5c4afe3ecdb0f2e` |
| NSIS setup (0.8.1) | `8970537f77722c99b8c54f5c58a2e5bbba91b7da7c523d6922aa21a909cb6dcb` |
| MSI (0.8.1) | `c137227c2024e207efad5fbcd8679e99894ab0e4e423553b6df404ce191c6d0e` |


Fixture sets written and verified, each "0 mismatches": `places` (6), `import-60` (60), `town-1000` (1000), `workflow-40` (41), and the CAD set (3).

## 2. Google map on screen (#204) — partly run

Test library: `places` set imported (6 photos added, 6 with a location). Online maps on.

| Check | Result | Note |
| --- | --- | --- |
| Google street, maximized: layers button hidden, camera button greyed, logo and links row whole | PASS | |
| Camera button tooltip starts "Nonfunctional:" | PASS | text begins "Nonfunctional: Google's camera ..." |
| Google street at the default size (window client 1280×720, not maximized) | FAIL | layers thumbnail visible at bottom left and camera button not greyed about 8 s after load; may be the page still settling after a resize, not re-checked |
| Google satellite, maximized, world view | FAIL | links row shows "Keyboard shortcuts", map data credit and "Terms"; "Report a map error" is not shown |
| 700–723 px width sweep (#234) | NOT RUN | |
| Pan/zoom covers, rounded centre (#229), "Sheet set" names (#230) | NOT RUN | |

## Follow-up pass (2026-12-21)

Driven with real pointer input on a 150% display. Sizes below are physical pixels unless "CSS" is stated (1920×1080 physical = 1280×720 CSS). Where a check used a map width, it was read from the page, not estimated.

### 2 (follow-up). Google street at 1280×720 CSS, and the 700–723 px map-width sweep (#234)

| Check | Result | Note |
| --- | --- | --- |
| Google street at 1280×720 CSS, world view | PARTIAL | layers button hidden, camera button greyed, logo whole; links row ends at "Terms", "Report a map error" not shown (map about 788 CSS px wide) |
| Sweep at map widths 723, 720, 716, 711, 705, 700 (satellite world view and Google street) | PARTIAL | no layers button and no grey square at any width; links row ends flush at the map's right edge with "Terms" whole; "Nonfunctional:" tooltips confirmed at 711 and 723 |
| Camera button greyed | FAIL | after a live window resize the camera button stayed white at 721, 720, 716, 711, 705 and 700 (still white 11 s later); it is greyed after switching map type; at 723 it was greyed |
| Google logo | FAIL at 700 and 705 | clipped at the left ("oogle"); whole from 711 |

### 3. Narrow window (#227)

| Check | Result | Note |
| --- | --- | --- |
| Client 1000×720 and 960×600 reached (read back) | PASS | read back exactly; the page reports 667×480 and 640×400 CSS; no minimum-size clamp seen |
| More filters: From and To show whole dates | PASS at 1000×720 (Dark); 960×600 and Light NOT RUN | typed 01/15/2024 and 02/20/2024; both boxes inside their panel (no overflow) |
| Import banner and Export originals / Publish panels versus the map's + and − | PASS at 1000×720 (Dark); 960×600 and Light NOT RUN | banner sat in the map's top area; the + and − buttons stayed visible and clickable; the Export panel did not cover them. At 960×600 only the Publish panel was looked at: it opened beside them with a horizontal scrollbar and was cramped (Paper and Orientation labels overlap) |

### 4. Map readiness (#228, #219)

| Check | Result | Note |
| --- | --- | --- |
| "Map usable after" on a fresh library | PASS | "754 ms after the map started, 919 ms from page start" |
| After relaunch on the same library (16 photos) | PASS | "616 ms after the map started, 782 ms from page start"; later "617 ms ... 758 ms" |
| Importing `town-1000` while panning and switching to Settings | NOT RUN | the file dialog in this automation takes at most about 17 names (filename box limit), cannot drag or shift-click, so 1000 files could not be selected; a 60-file import yielded 17. Needs the owner |

### 5. 180° meridian (#218)

Taveuni photo at −16.85, 179.95 (the west-side photo was not separately shown), Show on map, 30 s watch.

| Map | Result | Note |
| --- | --- | --- |
| Google satellite | PASS | map blank for about 6–9 s while the page loaded, then drawn; marker on the island |
| Google street | PASS | map drawn within 3 s (water tint); marker on the island |
| Street map | PASS | drawn in under 3 s; marker on the island |
| Pan across the meridian at three zooms (street map) | PASS | no blank gap; panning eastwards then showed the Samoa side of the dateline normally; the marker side was not separately recorded at each zoom |
| Paris photo on Google satellite for comparison | PASS | drawn after about 6–9 s, same as Taveuni |

### 6. Workflow and restore-close (#149)

| Check | Result | Note |
| --- | --- | --- |
| Full walk-through (workflow-40, export, publish, relink) | NOT RUN | not reached |
| Backup from Settings, then restore and restart | PASS | backup saved (16 photos, 152 KiB) and checked; restore staged, library reopened with 16 of 16 photos, previous library kept as a `previous-…` folder. Note: the folder picker was confirmed with an empty box and wrote the backup into the current folder shown (Documents), not a test folder |
| Restore staged, close by real mouse click | PASS | `photo-mapper.exe` exited by 2 s (and at 10 s); library reopened at once |
| Restore staged, close with Alt+F4 | NOT RUN | |
| No restore staged: click on Close | PASS | exited by 2 s |
| No restore staged: Alt+F4 | PASS | exited by 2 s |
| One earlier launch (no restore staged, a close click on a narrow window) was still running without a window 10 s later and needed a forced stop | OBSERVATION | not reproduced in the four retests above; the click may have missed the Close button, so not claimed as a defect |
| Unfinished-export notice | see below | |

Unfinished-export notice, produced with a synthetic marker file and three synthetic temporary-named files in a test folder (the app was not actually stopped mid-export):

| Size | Result | Note |
| --- | --- | --- |
| Default window (1280×800 CSS) | PASS (text whole) | the notice is 490 px tall, not clipped, no horizontal overflow, in a 568 px panel; its Dismiss button is at the foot of it, so the notice nearly fills the panel |
| 960×600 (640×400 CSS) | PARTIAL | the text is not clipped or cut at the edges (641 px tall in a 193 px wide column) but the panel shows only 168 px, so reading it, or reaching Dismiss, needs about four screens of scrolling and the photo list is pushed out of sight |

### 7. PDF publishing (#103) — NOT RUN

Reason: not reached; it also asks to turn the machine's network off, which was left for the owner.

### 9. CAD drawings

| Check | Result | Note |
| --- | --- | --- |
| `c3d-site-feet.dxf` imported | PASS | "9 lines, in international feet" (check that this is the intended unit for this file) |
| `c3d-alignments-metric.xml` imported | PASS | "2 lines, in metres" |
| `c3d-alignments-ussurveyfeet.xml` imported | PASS | "2 lines, in US survey feet" |
| Placement, CRS suggestions (EPSG 32610, 2227), map rendering, layer toggles, remove and re-add | NOT RUN | |
## 8. Installed app and notices (R18) — partly run

| Check | Result | Note |
| --- | --- | --- |
| MSI extracted; `THIRD_PARTY_NOTICES.md` and `THIRD_PARTY_LICENSES.txt` match the checkout | PASS | both SHA-256 identical |
| NSIS install, launch from Start menu, About, uninstall, leftovers | NOT RUN | not reached; an existing per-user install is on this machine and the installer would overwrite it |
| Notices in the NSIS install folder | NOT RUN | |


## 9b. Terrain and hybrid maps (#241) — partly run

| Check | Result | Note |
| --- | --- | --- |
| Esri and MapTiler maps (imagery with labels, outdoor, hybrid, topo) | NOT RUN | no Esri or MapTiler keys were entered, so these maps are not in the picker; picker lists only Aerial photos (US), Satellite (world, 2016), Google satellite, Street map, Google street map, Google terrain |
| Google terrain over Yosemite at zoom 8–12 | PASS | shaded relief shows at zoom 8 and 10 and faintly at 12; at 13 and 15 the map is flat tinted land cover with no relief. Read from the embedded page address (z= and t=p). Alignment of the photo point and the + button limit at 14 were not checked |
| Publish over Esri, Google terrain, MapTiler topo | NOT RUN | |

## 9c. Rebuild comparison

A second clone at the same commit was built with the same command. Result: **different**.

| File | Result |
| --- | --- |
| `photo-mapper.exe` | RESULT: different (several 2-byte ranges, first at offset 0x100, others near 0x7a6c94, one 16-byte range at 0x7a7530) |
| NSIS setup | RESULT: different (sizes differ: 3,560,085 vs 3,560,304 bytes) |
| MSI | RESULT: different (many ranges from offset 0x4071) |

PE analysis of the two executables (same size, 8,359,424 bytes): the 24 differing bytes are exactly (a) the PE header TimeDateStamp (2 bytes differ), (b) the TimeDateStamp field in each of the three debug-directory entries (6 bytes), and (c) the 16-byte GUID of the CodeView (RSDS) debug record (16 bytes). The optional-header CheckSum is 0 in both, so it differs in neither, and the PDB path string and age are identical. No other byte differs. The installers differ because they embed the executable and its stamps (the NSIS setup also differs in size; not analysed separately).

The build is not byte-for-byte reproducible as built; the only differences found are the link timestamp and the PDB GUID. A reproducible-build linker setting was not tried.

