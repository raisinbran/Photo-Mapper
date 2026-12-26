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


## Last checks (2026-12-21)

This pass replaces the NOT RUN rows above for Esri and MapTiler, the NSIS install, Alt+F4 with a
restore staged, and publishing with the network off. It used a newer build than the tables above.
The map was moved by script through the WebView debugging port, in an isolated test library.

| Item | Value |
| --- | --- |
| Commit | `407a189` (main, includes #247) |
| `photo-mapper.exe` (8,372,736 bytes) | `1620aae62644a6c2ce83cd32561b6d669090f512ba2cf0b90f9741c463d069a6` |
| NSIS setup (0.8.1) | `3eccf04fa4328735ea5bb326837b2b4e8b86216fa4ae513acff1f19a40417221` |
| MSI (0.8.1) | `f54c3a6524643a8149212d715163b8a2852d8803bc0d2f3433c8fe95fa9cabaa` |

`npm run check`, `cargo test` and the rebuild comparison were not repeated on this commit.

### 9b. Esri, MapTiler and Google terrain

The owner entered their own keys. No key was read back or recorded.

| Check | Result | Note |
| --- | --- | --- |
| Esri imagery with labels, Paris at zoom 3, 12, 17, 19 | PASS | drew at every zoom, labels over the imagery, road names on the roads at 17 (judged by eye), no "turned down your key" note |
| Esri outdoor, Paris at zoom 3, 12, 17, 19; Yosemite at 12 | PASS | drew, contours and relief over Yosemite |
| MapTiler hybrid, Paris at zoom 3, 12, 17, 19 | PASS | drew, MapTiler logo shown |
| MapTiler topo and outdoor, Paris at zoom 3, 12, 17, 19; Yosemite at 12 | PASS | drew, contours over Yosemite, MapTiler logo shown |
| Google terrain over Yosemite at zoom 12, and the + limit | PASS | faint shaded relief; + stops at 12, which is the limit this build sets (zoom 14 in the runbook is out of date) |
| Publish over Esri imagery with labels, Esri outdoor, Google terrain | PASS | each saved PDF has its map under the photos and one credit |
| Publish over MapTiler topo without the printing box | PASS (refused as designed) | "MapTiler's Free plan does not include printing its maps. If your MapTiler plan includes map printing (Flex or Custom), tick that box and make the page again; otherwise pick another map to print over." |

Credits, word for word:

- Esri imagery with labels: "Powered by Esri | Esri, Vantor, Earthstar Geographics, and the GIS User Community; labels: Esri, TomTom, Garmin, FAO, NOAA, USGS, © OpenStreetMap contributors, and the GIS User Community"
- Esri outdoor: "Powered by Esri | Sources: Esri, TomTom, Garmin, FAO, NOAA, USGS, © OpenStreetMap contributors, and the GIS User Community"
- MapTiler maps: MapTiler logo and "© MapTiler © OpenStreetMap contributors"

### 6 (last). Closing with Alt+F4 (real key presses)

| Check | Result | Note |
| --- | --- | --- |
| Restore staged, Alt+F4 | PASS | the process exited after 170 ms; the library reopened with 6 of 6 photos, the previous library kept as a `previous-…` folder, online maps off (documented for a restore) |
| No restore staged, Alt+F4 | PASS | exited within 0.2 s each time |

### 7. Publishing to PDF (#103)

| Check | Result | Note |
| --- | --- | --- |
| Street map, map dragged while the page was being made | PASS (recorded) | the map moved, the page was made and showed the 3 photos with the OpenStreetMap credit, with no message |
| Google satellite, Cancel partway | NOT OFFERED | Cancel is greyed out while Google's map is captured; a second publish works |
| Google satellite, one Google credit | **FAIL** | three data credit lines side by side along the bottom of the map; this build does not include #251 |
| Street map preview against the saved PDF | NOT RUN | the preview showed one OpenStreetMap credit; the PDF was not saved and compared |
| Network off after the map had drawn, publish over Google satellite | **FAIL** | after about 45 s the preview was a grey page tiled with the web view's broken-page picture and no Google credit. The only message was "Google's map looked blank in part of page 1. It may not have finished drawing, or it may be open water or empty land there. Check that page before saving." It does not say the network is unreachable, and Save PDF stays available |
| Network off, street map over an area not viewed before | PASS | "Online map tiles unavailable right now. Photos still show." |
| Network off, publish over the street map | PASS (refused) | "The street map imagery for this page could not be downloaded: the map service could not be reached: paused for a few minutes after the map service refused or failed. Check the connection, or untick "Include the map imagery" and make the page again." |

### 8 (last). Installed app and notices (R18)

| Check | Result | Note |
| --- | --- | --- |
| NSIS setup for the current user, over an installed 0.1.0 | PASS | screens: "Welcome to Photo Mapper Setup"; "Already Installed" ("Uninstall before installing" preselected, "Do not uninstall" chosen); "Choose Install Location"; "Installation Complete"; "Completing Photo Mapper Setup" |
| Launch from the Start menu shortcut with a new isolated profile; Settings > About | PASS | "Photo Mapper 0.8.1 + 36 changes (407a189), last updated 2026-12-21" |
| Notices in the install folder and in the extracted MSI | PASS | `THIRD_PARTY_NOTICES.md` and `THIRD_PARTY_LICENSES.txt` match the checkout by SHA-256 |
| Uninstall, "Delete the application data" unticked | PASS | run from the install folder's uninstaller (the command Settings > Apps runs). Left behind: the empty install folder and the `HKCU\Software\photomapper` key (install path, installer language). App data unchanged |

The installed `photo-mapper.exe` has the same size as the built one but a different SHA-256
(`d4493cb0…`); the difference was not analysed. The previously installed 0.1.0 and its data were
backed up first, and restored and compared by hash afterwards.

### Seen along the way

- A second import request while the file dialog was open left the message "Photos could not be
  imported: An import is already running." on the map with no way to dismiss it, until the app was
  restarted. It covers part of the bottom of the map, including part of Google's logo.

## Follow-up pass (2026-12-26) — current main and #296 time-left check

This pass followed sections 0 and 1, the specified check in section 7, and sections 10 and 11. Earlier results above are unchanged. No app code was changed.

### Build identity and setup

| Item | Value |
| --- | --- |
| Commit | `7c1ce902c1f0bd743930e6e9cb2fbd066fa0de9b` (main; includes #296) |
| Windows | Windows 10 Home 26H2, build 26300.10253 |
| WebView2 | 159.0.4402.78 |
| Node / rustc | v26.13.0 / 1.99.1 |
| `npm ci` | PASS |
| `npm run check` | PASS — 57 test files, 503 tests; svelte-check had 0 errors and 0 warnings |
| `cargo test` | PASS — 639 passed, 1 ignored, 0 failed. The first sandboxed attempt could not bind local test sockets; the elevated rerun passed. |
| Release build | INCOMPLETE — the executable and NSIS setup were made; MSI packaging failed because WiX could not access the Windows Installer service. |
| `photo-mapper.exe` SHA-256 | `18022496cc756ae9c23e364f2b2103f76f145ec37154db04c8361c355ca0ef19` |
| NSIS setup SHA-256 | `2aaf4ee5b43a974b7b2a541625f3489e726cc5bf227290f20ca494e5ac38ad8d` |
| MSI SHA-256 | NOT PRODUCED |
| `places` fixtures | 6 synthetic files, 0 mismatches |
| Isolated profile | `<profile>` under `<temp>`; newly created and empty |
| Windows animation effects | ON; queried and left unchanged |

### 7. Is the time left right? (#296) — NOT RUN

The built app was launched with the isolated profile, but its window did not appear in the desktop automation inventory. The launch process was outside the signed-in desktop UI context, so the required visible UI interaction could not be done. No preview click, timing readings, or pictures were captured. All five runs below are NOT RUN; no owner library or photos were opened.

#### Run 1

| Field | Result |
| --- | --- |
| Map / cache | Aerial photos (US); clear cached map tiles planned |
| Network / pages | Connection type not recorded; 9 pages planned |
| Whole time | NOT RUN |
| Stage change and percent | NOT RUN |
| Longest percent pause | NOT RUN |
| Rows at each 5% gain | None; no readings captured |
| Close enough to plan by | NOT RUN |
| Close once under way | NOT RUN |
| Shows up on time | NOT RUN |
| Never goes back | NOT RUN |
| Still looks alive | NOT RUN; the progress bar was not observable |

#### Run 2

| Field | Result |
| --- | --- |
| Map / cache | Aerial photos (US); clear cached map tiles planned |
| Network / pages | Connection type not recorded; 9 pages planned |
| Whole time | NOT RUN |
| Stage change and percent | NOT RUN |
| Longest percent pause | NOT RUN |
| Rows at each 5% gain | None; no readings captured |
| Close enough to plan by | NOT RUN |
| Close once under way | NOT RUN |
| Shows up on time | NOT RUN |
| Never goes back | NOT RUN |
| Still looks alive | Not planned for this run |

#### Run 3

| Field | Result |
| --- | --- |
| Map / cache | Aerial photos (US); warm cache planned |
| Network / pages | Connection type not recorded; 9 pages planned |
| Whole time | NOT RUN |
| Stage change and percent | NOT RUN |
| Longest percent pause | NOT RUN |
| Rows at each 5% gain | None; no readings captured |
| Close enough to plan by | NOT RUN |
| Close once under way | NOT RUN |
| Shows up on time | NOT RUN |
| Never goes back | NOT RUN |
| Still looks alive | Not planned for this run |

#### Run 4

| Field | Result |
| --- | --- |
| Map / cache | Google satellite (embedded); no cache clear planned |
| Network / pages | Connection type not recorded; 9 pages planned |
| Whole time | NOT RUN |
| Stage change and percent | NOT RUN |
| Longest percent pause | NOT RUN |
| Rows at each 5% gain | None; no readings captured |
| Close enough to plan by | NOT RUN |
| Close once under way | NOT RUN |
| Shows up on time | NOT RUN |
| Never goes back | NOT RUN |
| Still looks alive | NOT RUN; the progress bar was not observable |

#### Run 5

| Field | Result |
| --- | --- |
| Map / cache | Google satellite (embedded); no cache clear planned |
| Network / pages | Connection type not recorded; 9 pages planned |
| Whole time | NOT RUN |
| Stage change and percent | NOT RUN |
| Longest percent pause | NOT RUN |
| Rows at each 5% gain | None; no readings captured |
| Close enough to plan by | NOT RUN |
| Close once under way | NOT RUN |
| Shows up on time | NOT RUN |
| Never goes back | NOT RUN |
| Still looks alive | Not planned for this run |

Section 9c was outside this pass's scope; the earlier reproducibility record is unchanged.


## Follow-up pass (2026-12-26) — “Is the time left right?”

This pass used the current main build containing #296 (`7c1ce902c1f0bd743930e6e9cb2fbd066fa0de9b`). The earlier entries above are unchanged. The synthetic `places` library was used with online maps enabled. One set had 20 non-overlapping areas plus its key page (21 pages). WebView2 readings were saved every 0.5 seconds; timing stopped when the first page appeared. Network: Wi-Fi. Windows Animation effects: on.

| Criterion | Run 1 | Run 2 | Run 3 | Run 4 | Run 5 |
| --- | --- | --- | --- | --- | --- |
| Close enough to plan by | PASS | PASS | PASS | FAIL | FAIL |
| Close once under way | PASS | PASS | PASS | FAIL | FAIL |
| Shows up on time | PASS (3.5 s) | PASS (3.502 s) | PASS (3.501 s) | PASS (12.503 s) | PASS (12.505 s) |
| Never goes back | PASS | PASS | PASS | PASS | PASS |
| Still looks alive | NOT RUN; run 1 burst was after completion | Not sampled by instructions | Not sampled by instructions | NOT VERIFIED; bursts captured, streak positions were not clear enough to confirm the three-position rule | Not sampled by instructions |

The first ETA appeared within 2 seconds of the later of 3 seconds after Preview and reaching 3%. Percent never fell and no reading reached 100% before the first page. For the plan criterion, a numeric ETA passed when it was within 10 seconds or its stated range intersected half-to-double the real remaining time. For “under way,” readings from the first quarter onward passed when the range error was at most 30% of real remaining time, or 10 seconds if greater.

### Run 1

| Field | Result |
| --- | --- |
| Map / cache | Aerial photos (US); cold; cache cleared before run |
| Network / pages | Wi-Fi; 21 pages |
| Whole time | 26.510 s |
| Stage change and percent | Not observed before the first page |
| Longest percent pause | <0.5 s at the sampling resolution |
| Close enough to plan by | PASS (46/46 numeric readings passed) |
| Close once under way | PASS (39/39 readings passed) |
| Shows up on time | PASS; first shown at 3.500 s (~25 s left); threshold time 3.000 s |
| Never goes back | PASS |
| Still looks alive | NOT RUN; screenshot burst landed after completion |

| At least | Seconds | Percent | Time left shown | Real time left |
| ---: | ---: | ---: | --- | ---: |
| 5% | 1.500 | 6.3% | Estimating… | 25.010 s |
| 10% | 3.000 | 12.1% | Estimating… | 23.510 s |
| 15% | 4.000 | 16.7% | ~25 s left | 22.510 s |
| 20% | 5.000 | 21.8% | ~20 s left | 21.510 s |
| 25% | 6.000 | 25.2% | ~20 s left | 20.510 s |
| 30% | 7.500 | 30.2% | ~20 s left | 19.010 s |
| 35% | 9.000 | 35.0% | ~20 s left | 17.510 s |
| 40% | 10.500 | 41.7% | ~20 s left | 16.010 s |
| 45% | 11.501 | 47.6% | ~15 s left | 15.009 s |
| 50% | 12.500 | 50.8% | ~15 s left | 14.010 s |
| 55% | 14.000 | 55.5% | ~15 s left | 12.510 s |
| 60% | 16.000 | 61.6% | ~15 s left | 10.510 s |
| 65% | 17.000 | 65.0% | ~10 s left | 9.510 s |
| 70% | 18.500 | 70.1% | ~10 s left | 8.010 s |
| 75% | 20.500 | 76.3% | ~10 s left | 6.010 s |
| 80% | 21.500 | 80.3% | ~10 s left | 5.010 s |
| 85% | 23.000 | 85.2% | <5 s left | 3.510 s |
| 90% | 24.505 | 91.0% | <5 s left | 2.005 s |
| 95% | 26.000 | 97.1% | <5 s left | 0.510 s |

### Run 2

| Field | Result |
| --- | --- |
| Map / cache | Aerial photos (US); cold; cache cleared before run |
| Network / pages | Wi-Fi; 21 pages |
| Whole time | 18.009 s |
| Stage change and percent | Not observed before the first page |
| Longest percent pause | <0.5 s at the sampling resolution |
| Close enough to plan by | PASS (28/28 numeric readings passed) |
| Close once under way | PASS (25/25 readings passed) |
| Shows up on time | PASS; first shown at 3.502 s (~20 s left); threshold time 3.000 s |
| Never goes back | PASS |
| Still looks alive | Not sampled by instructions |

| At least | Seconds | Percent | Time left shown | Real time left |
| ---: | ---: | ---: | --- | ---: |
| 5% | 1.501 | 7.3% | Estimating… | 16.508 s |
| 10% | 2.504 | 11.7% | Estimating… | 15.505 s |
| 15% | 3.502 | 17.2% | ~20 s left | 14.507 s |
| 20% | 4.003 | 20.6% | ~20 s left | 14.006 s |
| 25% | 5.004 | 26.3% | ~20 s left | 13.005 s |
| 30% | 6.003 | 32.4% | ~15 s left | 12.006 s |
| 35% | 6.501 | 35.0% | ~15 s left | 11.508 s |
| 40% | 7.504 | 41.3% | ~15 s left | 10.505 s |
| 45% | 8.502 | 47.2% | ~15 s left | 9.507 s |
| 50% | 9.504 | 52.9% | ~10 s left | 8.505 s |
| 55% | 10.504 | 57.1% | ~10 s left | 7.505 s |
| 60% | 11.001 | 60.2% | ~10 s left | 7.008 s |
| 65% | 12.004 | 65.5% | ~10 s left | 6.005 s |
| 70% | 13.002 | 70.6% | ~10 s left | 5.007 s |
| 75% | 14.004 | 76.7% | ~10 s left | 4.005 s |
| 80% | 15.004 | 83.1% | <5 s left | 3.005 s |
| 85% | 15.504 | 85.5% | <5 s left | 2.505 s |
| 90% | 16.504 | 92.2% | <5 s left | 1.505 s |
| 95% | 17.004 | 95.4% | <5 s left | 1.005 s |

### Run 3

| Field | Result |
| --- | --- |
| Map / cache | Aerial photos (US); warm; no cache clear |
| Network / pages | Wi-Fi; 21 pages |
| Whole time | 5.002 s |
| Stage change and percent | Not observed before the first page |
| Longest percent pause | <0.5 s at the sampling resolution |
| Close enough to plan by | PASS (3/3 numeric readings passed) |
| Close once under way | PASS (3/3 readings passed) |
| Shows up on time | PASS; first shown at 3.501 s (<5 s left); threshold time 3.000 s |
| Never goes back | PASS |
| Still looks alive | Not sampled by instructions |

| At least | Seconds | Percent | Time left shown | Real time left |
| ---: | ---: | ---: | --- | ---: |
| 5% | 0.501 | 9.3% | Estimating… | 4.501 s |
| 10% | 1.001 | 22.7% | Estimating… | 4.001 s |
| 15% | 1.001 | 22.7% | Estimating… | 4.001 s |
| 20% | 1.001 | 22.7% | Estimating… | 4.001 s |
| 25% | 1.501 | 31.6% | Estimating… | 3.501 s |
| 30% | 1.501 | 31.6% | Estimating… | 3.501 s |
| 35% | 2.001 | 40.4% | Estimating… | 3.001 s |
| 40% | 2.001 | 40.4% | Estimating… | 3.001 s |
| 45% | 2.501 | 53.7% | Estimating… | 2.501 s |
| 50% | 2.501 | 53.7% | Estimating… | 2.501 s |
| 55% | 3.001 | 62.6% | Estimating… | 2.001 s |
| 60% | 3.001 | 62.6% | Estimating… | 2.001 s |
| 65% | 3.501 | 71.5% | <5 s left | 1.501 s |
| 70% | 3.501 | 71.5% | <5 s left | 1.501 s |
| 75% | 4.001 | 84.7% | <5 s left | 1.001 s |
| 80% | 4.001 | 84.7% | <5 s left | 1.001 s |
| 85% | 4.501 | 93.6% | <5 s left | 0.501 s |
| 90% | 4.501 | 93.6% | <5 s left | 0.501 s |
| 95% | — | Not reached before the first page | — | — |

### Run 4

| Field | Result |
| --- | --- |
| Map / cache | Google satellite (embedded); warm; no cache clear |
| Network / pages | Wi-Fi; 21 pages |
| Whole time | 287.012 s |
| Stage change and percent | 286.504 s at 95.0% |
| Longest percent pause | 2.0 s |
| Close enough to plan by | FAIL (523/549 numeric readings passed) |
| Close once under way | FAIL (346/430 readings passed) |
| Shows up on time | PASS; first shown at 12.503 s (~6 min left); threshold time 11.503 s |
| Never goes back | PASS |
| Still looks alive | NOT VERIFIED; three bursts were captured, but streak positions could not be confirmed clearly |

| At least | Seconds | Percent | Time left shown | Real time left |
| ---: | ---: | ---: | --- | ---: |
| 5% | 17.504 | 5.1% | ~6 min left | 269.508 s |
| 10% | 32.004 | 10.0% | ~5 min left | 255.008 s |
| 15% | 47.002 | 15.2% | ~4 min left | 240.010 s |
| 20% | 61.501 | 20.0% | ~4 min left | 225.511 s |
| 25% | 77.002 | 25.2% | ~4 min left | 210.010 s |
| 30% | 91.502 | 30.1% | ~4 min left | 195.510 s |
| 35% | 106.002 | 35.0% | ~3 min left | 181.010 s |
| 40% | 121.501 | 40.1% | ~3 min left | 165.511 s |
| 45% | 136.001 | 45.0% | ~3 min left | 151.011 s |
| 50% | 152.001 | 50.2% | ~3 min left | 135.011 s |
| 55% | 167.500 | 55.1% | ~2 min left | 119.512 s |
| 60% | 183.500 | 60.2% | ~2 min left | 103.512 s |
| 65% | 198.500 | 65.1% | ~2 min left | 88.512 s |
| 70% | 213.500 | 70.0% | ~2 min left | 73.512 s |
| 75% | 229.004 | 75.2% | ~1 min left | 58.008 s |
| 80% | 243.005 | 80.0% | ~1 min left | 44.007 s |
| 85% | 258.001 | 85.2% | ~50 s left | 29.011 s |
| 90% | 272.503 | 90.1% | ~35 s left | 14.509 s |
| 95% | 286.504 | 95.0% | ~20 s left | 0.508 s |

### Run 5

| Field | Result |
| --- | --- |
| Map / cache | Google satellite (embedded); warm; no cache clear |
| Network / pages | Wi-Fi; 21 pages |
| Whole time | 288.515 s |
| Stage change and percent | Not observed before the first page |
| Longest percent pause | 2.0 s |
| Close enough to plan by | FAIL (525/552 numeric readings passed) |
| Close once under way | FAIL (348/432 readings passed) |
| Shows up on time | PASS; first shown at 12.505 s (~6 min left); threshold time 11.500 s |
| Never goes back | PASS |
| Still looks alive | Not sampled by instructions |

| At least | Seconds | Percent | Time left shown | Real time left |
| ---: | ---: | ---: | --- | ---: |
| 5% | 18.000 | 5.1% | ~6 min left | 270.515 s |
| 10% | 33.004 | 10.0% | ~5 min left | 255.511 s |
| 15% | 48.504 | 15.2% | ~5 min left | 240.011 s |
| 20% | 63.004 | 20.0% | ~4 min left | 225.511 s |
| 25% | 79.003 | 25.2% | ~4 min left | 209.512 s |
| 30% | 93.503 | 30.1% | ~4 min left | 195.012 s |
| 35% | 107.503 | 35.0% | ~3 min left | 181.012 s |
| 40% | 123.003 | 40.1% | ~3 min left | 165.512 s |
| 45% | 138.002 | 45.0% | ~3 min left | 150.513 s |
| 50% | 154.002 | 50.2% | ~3 min left | 134.513 s |
| 55% | 169.002 | 55.1% | ~2 min left | 119.513 s |
| 60% | 185.002 | 60.2% | ~2 min left | 103.513 s |
| 65% | 200.001 | 65.1% | ~2 min left | 88.514 s |
| 70% | 214.500 | 70.0% | ~2 min left | 74.015 s |
| 75% | 229.501 | 75.2% | ~1 min left | 59.014 s |
| 80% | 244.003 | 80.0% | ~1 min left | 44.512 s |
| 85% | 259.001 | 85.2% | ~50 s left | 29.514 s |
| 90% | 273.505 | 90.1% | ~35 s left | 15.010 s |
| 95% | — | Not reached before the first page | — | — |
