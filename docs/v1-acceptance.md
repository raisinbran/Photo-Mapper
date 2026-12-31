# V1 beta acceptance checklist

Tracking: [#13][b4]. Evidence baseline: [5ca7098][base23] (2026-12-23), app **0.8.1** with unreleased changes, library schema **13** ([version history][versions20], [schema][db-v12]). This is a documentation inventory, not release approval. Merged changes through #259 are credited, with every native report merged by then: the first V1 checks ([macOS][v1mac], [Windows][v1win]), the final runs ([macOS][macfinal], [Windows][winfinal]), the [Windows checks of the Google fixes][wingoogle] and the earlier workflow, hover and map-service reports. Each report names the build it tested, and none of them covers #256 to #259.

## How to read the checklist

The 18 rows below correspond exactly to [R01-R18][requirements]. **done** = the stated product behavior is implemented and linked to code/test evidence; **partly** = meaningful implementation exists but part of the requirement or its evidence remains open; **missing** = no integrated implementation of the required behavior found on the baseline. A done row is not a claim that the complete current installed beta passed. Native column: Mac = macOS arm64; Win = Windows x64. "Yes" identifies remaining native checks, not a demand to repeat every previously passing test. Linux is deferred past V1 (owner, 2026-12-19); it stays a CI platform.

Apply the [December 4 beta-first decision][beta-decision] and [architecture decision][arch-decision] over the older phase ordering in the [delivery plan][delivery]. Initial beta requires the photo/map workflow, integrity, privacy, eligible online display or honest local fallback, and a runnable package. Full project/tag management, advanced photo workflow, full CAD and printing are not beta blockers merely because their V1 rows remain open. Optional F01-F19 are proposals, not acceptance requirements; no scope is added or waived here. The zero-cost gate applies throughout.

## Requirements

| ID | Requirement | Status | Evidence on baseline and remaining gap | Native Mac/Win check remaining |
| --- | --- | --- | --- | --- |
| R01 | Local desktop, no required account, Windows/macOS/Linux and portability | partly | [#12][p12] desktop shell; [#72][p72] real-download launch; [#216][p216] records a Windows NSIS installer and the macOS app and dmg holding both notice files; the [Windows checks][v1win] installed and uninstalled the per-user installer; [build and install][build-install] steps ([#226][p226]); [rebuild comparison][repro] tool ([#239][p239]); the first comparisons differed on both systems ([macOS][macfinal], [Windows][winfinal]) and [#246][p246] added linker settings for that, not yet rechecked. On 407a189 the Windows setup installed over 0.1.0, started from the Start menu and uninstalled ([report][winfinal]). Mac arm64 and Win x64 run. **Linux deferred past V1** (owner, 2026-12-19: it can't be checked by hand without a Linux desktop). **Intel Mac out of V1** (owner, 2026-12-20): V1 builds and supports Apple silicon Macs only. Rebuild comparison and the candidate's own packages not closed. | Yes, both: first open of the candidate package, rebuild comparison and candidate SHA-256 record. |
| R02 | Native multi-photo import, per-file outcomes, keep successful files on partial failure | partly | [#18][p18], [import engine][import], [report panel][import-panel]. Cut-off JPEGs are refused at import ([#220][p220], owner decision on #214, 2026-12-20), checked by a generator test that runs the importer ([#233][p233]). [Windows][v1win]: 500-file import, cancel part-way, quit and relaunch, and originals unchanged all PASS; its count FAIL was the truncated JPEGs, since refused, and the cut-off files were refused natively on b0b8cf7 and cb3d88e. [macOS][v1mac]: 1,000 full-size photos imported. Problem names listed up to 200, the rest counted. | Yes, both: the 500-file mixed import (`import-500` set, [test photos](test-photos.md)): 480 added, 10 duplicates, 10 refused. Neither final run reached it. |
| R03 | Local GPS/capture extraction, accurate positions and unlocated photos retained | done | [#17][p17], [metadata tests][metadata] cover full timestamp, offset, invalid/missing/zero GPS and PNG EXIF; [#19][p19], [geo tests][geo-tests] and both [B2 Mac][b2m]/[B2 Win][b2w] show stored zero, signed hemispheres, UTC and unlocated records. The shared generator's `--verify` reads every set back with the app's own reader ([#208][p208]). JPEG/PNG baseline only; optional codecs not implied. | Yes, both: candidate fixture sweep with `--verify` and numeric position error <= 1e-6 degrees. |
| R04 | Eligible map providers and street/satellite/terrain/hybrid layers | partly | Keyless USGS aerial (US) and EOX 2016 worldwide satellite ([#174][p174]); your own XYZ source ([#176][p176]); Google satellite and street as Google's own embedded page, and Esri and MapTiler with the owner's own free key ([#181][p181], owner approvals 2026-12-15/16); OSM street and blank fallback. Google's page is sent a rounded centre ([#229][p229]) and its dead controls are hidden, except "Terms", which has a tooltip saying why it does nothing ([#256][p256]). Native: [macOS map services][mapsmac], [Windows checks][v1win] (embed alignment, 180°, credit row). Terrain and hybrid layers are **in V1** (owner, 2026-12-20: "Add it, test on desktop"): MapTiler hybrid, topo and outdoor, and Esri outdoor and imagery with labels, in [#241][p241]. Google terrain was tried and removed 2026-12-30: Google's embedded page has no terrain switch and drew the street map for it (owner approved removal if no real shading, 2026-12-30). With the owner's own keys, the new Esri and MapTiler maps drew over Paris at four zooms on both systems, with their credits ([macOS][macfinal], [Windows][winfinal]). Google's page now follows a live window resize ([#249][p249]), checked on [Windows][wingoogle] at map widths 711 to 980 px. | Yes, both: one look at the live Google map without its dead controls ([#256][p256]); macOS: a live window resize ([#249][p249]). |
| R05 | Anchored photo thumbnails and accurate matching thumbnail clusters | done | Pins with the picture in them and an exact count on shared pins; [#23][p23] and [geo tests][geo-tests] for coincident IDs and wrap. Group hover cards were removed by owner decision (2026-12-25: "Do option A", click only with no popup, #290). [macOS check][hovermac] covers antimeridian and world copies. | Yes, both: pins with real images; count and membership after filters. |
| R06 | Larger local preview by click or keyboard; multi-photo pins open up | done | Click or keyboard selects a photo and shows it large ([#168][p168], [keyboard list][point-list]); a shared pin zooms apart or lists its photos. The hover preview and its timing test were removed by owner decision (2026-12-25: "Do option A", click only with no popup, #290), which drops the cached-hover 150 ms target. | Yes, both: click a pin, a shared pin and a pin partly behind another; orientation check. |
| R07 | Photo list, search/sort and location/date/camera filters shared with map | partly | [#21][p21], [#30][p30], [#151][p151] (project/tag filters), [#152][p152] (file-name search, sort, map-area filter); filters fold behind **More filters** ([#199][p199]); whole dates in a narrow window ([#227][p227]). Native: [Windows #143 checks][win143], [macOS][v1mac] filters, layout and tab order PASS. A radius filter and metadata filters beyond R07 are **out of V1** (owner, 2026-12-20). Whole dates showed at 1000 px wide on both systems ([#227][p227]; [macOS][macfinal], [Windows][winfinal]). | Yes, both: 960×600, and dates typed by hand on macOS. |
| R08 | Project/tag CRUD and batch many-to-many assignment without copying originals | partly | [#146][p146] membership store (schema 10), [#151][p151] UI and batch assignment, [#157][p157] removal. [Windows][win143] created, assigned and upgraded a 20,000-photo library; [macOS][macv1] layout and keyboard order PASS, and project and tag membership survived backup and restore in the [macOS #149 run][macv1]. Frozen export/print with membership filters not separately checked. | Yes, both: batch membership on 100 of 500 photos with original hashes, on the candidate. |
| R09 | Batch original export, progress, collision handling and truthful results | partly | Hash-verified copies, preview, Skip, Keep both and opt-in Replace ([#54][p54]-[#118][p118]); cleanup after a stopped export ([#172][p172]); Skip and Keep both follow the preview for names that may be one file, numbered names kept within 200 bytes ([#215][p215], closing #212 and #213); Keep both count fix ([#225][p225]). [macOS][v1mac] APFS export, read-only clash, kill and relaunch PASS; [Windows][v1win] NTFS NFC/NFD export PASS on cb3d88e. [Export limits][export-limits] keeps the accepted residual risks. A leftover temporary file from a real kill was not produced on the 2026-12-18 macOS run (INCONCLUSIVE). An earlier [macOS run][mac10k] did leave one, and the next start listed it. The unfinished-export notice was cut off on macOS ([report][macfinal]); [#246][p246] and [#252][p252] fix and shorten it, not yet seen on a desktop. | Yes, both: the shortened notice at the default size and 960×600; FAT/exFAT refusal. Windows: Keep both with shared names (STRASSE/STRAßE). |
| R10 | No unauthorized runtime network requests or photo disclosure | partly | [CSP][config], [command allowlist test][commands], [#25][p25], [#105][p105]; Google's frame is the one `frame-src` exception, keyless, no referrer, sandboxed ([#181][p181]), sent a rounded centre ([#229][p229]). [#142][privacy] is closed: [#147][p147] attributed the Windows WebView2 requests to the runtime as far as measured, [#148][p148] recorded macOS withdrawal and cache clearing, and the owner accepted the remaining WebView2 uncertainty as a [stated limitation][limits-webview2] ([decision][webview2-decision]), a disposition, not a measured pass. | Yes: full offline workflow under [#149][workflow]. |
| R11 | Restart durability and no original deletion or modification on library/project removal | partly | Referenced originals, backup/restore, relink, removal without touching files ([#16][p16]-[#158][p158]). [macOS][v1mac]: upgrade of an old-build library to schema 12 with flags, unit override and controls kept, originals unchanged; [macOS #149][macv1]: backup, restore and relink with photos, drawing, project, tag and flag kept, originals re-hashed unchanged. [Windows][v1win]: restore on schema 12 and the restore-close retest (process and lock gone in 0.2 to 0.7 s) PASS. A made-up Windows backup restored on macOS with its photos, project, tag, flag, drawing and controls, and relinked with originals unchanged ([macOS final run][macfinal]). | Yes, Windows: the full #149 workflow (relink, hash compare) on the candidate; its last full run was on [0.4.0][wf149win]. |
| R12 | Comfortable hundreds of photos; 1,000 plotted and 10,000 catalog stress | partly | 1,000 full-size photos: pan/zoom p95 18 ms [macOS][v1mac] and 5.8 ms [Windows][v1win] (target <= 33 ms); picture timing ([#169][p169]) p95 49-50 ms macOS, 11-16 ms Windows; cached hover above; Windows camera and date filters about 0.12-0.15 s, macOS within about 1 s (read from still captures, not timed); memory 366-405 MB macOS, 440-511 MB Windows. "Map usable after" now counts from when the map was made ([#228][p228], closing #219). On macOS the map was usable 420 ms after it started, following a 1,000-photo import ([final run][macfinal]). A 10,000-photo catalog imported, searched, filtered and panned without trouble on [macOS][mac10k], judged by eye; not run on Windows. | Yes, both: timed filter p95 <= 250 ms on 1,000 photos. Windows: the 10,000-photo catalog and panning during a large import. |
| R13 | Scribe-derived tonal, accessible UI | partly | [theme contrast tests][theme-tests], [#162][p162], [#199][p199], [#227][p227]; controls that do much less than they seem are greyed with a one-word reason (owner rule, [#231][p231], `dev-plan/04-ui-ux.md`). [macOS][v1mac] layout at three sizes in both themes and tab order PASS; [Windows][v1win] 1280x720 and 1000x720 PASS. The accent and icon are now blue ([#257][p257]) and the on-screen text is shorter ([#258][p258]). Screen readers not checked. | Yes, both: the new theme, icon and text; 960×600 in Light; the owner's manual UI lookover on the candidate. |
| R14 | Read-only CAD/interchange reference geometry with curves/fills/alignments and reported omissions | partly | ASCII DXF and LandXML readers ([#82][p82]-[#125][p125]); DWG from AutoCAD 2000 on by conversion with GNU LibreDWG (not yet checked natively). Owner decision 2026-12-19: checks use made-up Civil 3D-style drawings, as real exports are partly proprietary; [#232][p232] generates them and reads them back with the app's own readers. Both final runs imported the synthetic set ([macOS][macfinal], [Windows][winfinal]); only the macOS run placed and displayed it, with layers turned off and on. GeoPackage not integrated, deferred past V1 (owner, 2026-12-25). DWG is in V1: trial LibreDWG, then add it (owner, 2026-12-25, [D15][decisions]); added in [#285][p285]. DGN remains desirable, not mandatory. | Yes, Windows: placement and display of the synthetic set. Both: 100k entities plus 1k photos. |
| R15 | Multiple drawings, layers/styles, CRS/units resolution and control registration | partly | [#84][p84]-[#139][p139]: known CRS and control placement, layers, opacity, photo-assisted suggestions, about 2,000 projected systems, DXF unit override; [independent controls][crs-controls] for eight California definitions. [macOS #149][macv1]: placement survived backup, restore and relink. The macOS final run placed the synthetic drawings in EPSG:32610 and 2227 ([report][macfinal]). Wider primary controls and native placement accuracy unverified. No survey-grade claim. | Yes, both: the DXF unit override on the unitless drawing, a wrong zone and held-out points. |
| R16 | Current/custom extent map print or PDF with preview, page controls, permitted layers | partly | One page or a sheet set of named areas, fit or fixed scale, key page ([#170][p170], [#173][p173], [#189][p189]); imagery under pages, tile services and Google captured from the window ([#184][p184], [#186][p186], [#195][p195]); one Google credit, Print renamed Publish ([#204][p204], [#224][p224], [#230][p230]). [macOS][v1mac] sheet set over USGS, save and replace, Google page with network off PASS; [Windows][v1win] Google satellite and key page PASS on cb3d88e. The PDF map fills its page, starts in the area's orientation and has a margin choice ([#247][p247]). Google street, terrain and satellite pages were made on [Windows][wingoogle], and Esri terrain pages on both; a 16-page Google set takes about 3.5 minutes on Windows, down from 11 ([#255][p255]). A page is refused when Google's map did not load ([#253][p253]), checked on Windows with a simulated network cut. The menu now shows a live preview ([#259][p259]). No OS printer path (PDF only). **Missing** ([owner requirements][printreq]): logo, print date, last revised date, caption box, photo date range, on/off and position for each item; many more paper sizes (five today) and custom size; north arrow, scale bar, short credits inside the map (open [#276][p276], not merged); rotation; photo thumbnails with a pins-only option; printing to a printer; sheet sets that belong to a project and remember filters, map and title text. | Yes, both: the live preview over a real Google map ([#259][p259]) and one credit on a Google satellite page (Windows printed three before [#251][p251]). Windows: publishing with the network really off. |
| R17 | Right-hand All/In View list, consistent filters/map/clusters/previews/print | done | [app][app], [#111][p111], [geo tests][geo-tests], [#21][p21], [#36][p36], [#132][p132]; one predicate set for project, tag, search and map-area filters ([#151][p151], [#152][p152]); map pictures and group cards follow the same shown set ([#165][p165], [#166][p166]); a sheet prints the photos the map shows now inside its area. | Yes, both: exact IDs at edges, dateline and world copies on the candidate. |
| R18 | Zero incremental spend and lawful no-charge dependencies/services | partly | [#2][p2], [provider evidence][providers], [locked dependency inventory][inventory]; complete upstream licence texts and the notices file installed with the app ([#205][p205], [#207][p207], [#216][p216]). Every map source is keyless or uses the owner's own free key; Esri and MapTiler never on pay-as-you-go; Google Map Tiles and Azure Maps excluded because they need billing. Pre-execution build-tool provenance not recorded. Notices matched the repository in the macOS app and disk image and in the Windows setup and MSI ([macOS][macfinal], [Windows][winfinal]). | Yes, both: notices in the candidate packages. |

Summary: 4 done, 14 partly, 0 missing. These are full requirement coverage statuses, not an estimate of release completion percentage.

## Owner feedback of 2026-12-25 (29 points)

The owner reviewed the macOS V1 build and rejected it with these points. Each is **built**, **V1**, **later** or **dropped**; only the owner can mark one later or dropped. Status is as of main c3a00ed; a point becomes **built** when its change is merged. "Not built" means no merged change since the feedback, not a fresh check of the app.

| Point | Request | Status | Evidence |
| --- | --- | --- | --- |
| 1 | "Photos should fill their frame"; clarified: "Tiles and pins should fill." | built | Merged in [#280][p280]; not seen in the real app |
| 2 | A better way to show "170 photos, 167 more not shown" | built | Merged in [#280][p280]; not seen in the real app |
| 3 | Pins "more similar to the pins in \"Map\" in macos's Photos app" | built | Merged in [#275][p275]; not seen in the real app |
| 4 | Pins and counts stay steady while zooming | built | Merged in [#275][p275]; not seen in the real app |
| 5 | Oceans and coasts never show as black squares, on the map and in PDFs | V1 | Open [#288][p288], not merged |
| 6 | "Clicking on a photo should zoom to it faster." | built | Merged in [#275][p275]; not seen in the real app |
| 7 | Partly overlapping pins both show, at most 50% covered | built | Merged in [#275][p275]; not seen in the real app |
| 8 | The size slider sizes the pins | built | Merged in [#275][p275]; not seen in the real app |
| 9 | Zoom controls follow the light or dark theme | V1 | Open [#278][p278], not merged |
| 10 | No loading flicker on returning to Photos | built | Merged in [#280][p280]; not seen in the real app |
| 11 | North arrow inside the PDF map, avoiding pins | V1 | Open [#276][p276], not merged; not seen in the real app |
| 12 | Scale bar inside the PDF map, above the credits; survey-drawing style with no white box ([D21][decisions]) | V1 | Placement merged ([#276][p276]); survey style built, under review; not seen in the real app |
| 13 | Much shorter credits, inside the map | V1 | On screen: smaller credit merged in [#283][p283]. On the PDF: open [#276][p276], not merged |
| 14 | Logo, photo timespan, print date and the other layout items | V1 | Open [#281][p281], [#282][p282], [#287][p287], not merged |
| 15 | Saved projects with preset print areas | V1 | Several saved areas exist ([#170][p170], [#173][p173], [#189][p189]); the project link (D17) is open in [#289][p289], not merged |
| 16 | Esc deselects all; tooltips on Esc and the "x" button | built | Merged in [#280][p280]; not seen in the real app |
| 17 | Clicking a photo selects it; a separate button shows it on the map | built | Merged in [#280][p280]; not seen in the real app |
| 18 | Date taken sorting works | built | Merged in [#280][p280]; not seen in the real app |
| 19 | No large gap left of the sort menu | built | Merged in [#280][p280]; not seen in the real app |
| 20 | A usefully large photo preview | built | Merged in [#280][p280]; not seen in the real app |
| 21 | DWG drawings can be added | built | Merged in [#285][p285]; not seen in the real app |
| 22 | Google capture does not take over the window | V1 | Not tested. The owner "understand[s] if there is no better solution" |
| 23 | "Updating" as a loading bar in the middle of the preview | V1 | Open [#286][p286], not merged |
| 24 | Rotate the PDF map and print areas (required); compass and on-screen rotation (may be left out if impractical) | V1 | Compass and map turning merged ([#278][p278]); single-page PDF and print-area rotation built, under review |
| 25 | Many more paper sizes, and custom | V1 | Open [#279][p279], not merged |
| 26 | Thumbnail size slider and select all / deselect all in Publish | built | Merged in [#280][p280]; not seen in the real app |
| 27 | Dropdown lists line up with their buttons (macOS) | V1 | Open [#284][p284], not merged |
| 28 | Focus outline is not cut off | built | Merged in [#280][p280]; not seen in the real app |
| 29 | Publish uses the same card style as the rest of the app | V1 | Open [#286][p286], not merged |

Photo thumbnails on the PDF are built as the optional numbered photo pages ([D34][decisions]). Also not built: printing to a printer, both in the print plan. Confirmed by the owner for the PDF and not built: last revised date, caption box, on/off and position for each layout item, and custom paper size ([print plan][printreq]). GeoPackage import is deferred to after V1 (D18).

## What stands between main and the V1 release PR

Checked against main [5ca7098][base23] on 2026-12-23. No pull request was open. Native means a person or a local agent on that machine; the cloud cannot run the Windows or macOS app.

### Native runs (owner's machines)

- [ ] **Current app, both systems:** the live Google map and one Google print ([#256][p256]), the blue theme and icon ([#257][p257]), the shorter text ([#258][p258]) and the live preview in Publish to PDF ([#259][p259]). Checked once, together, when app changes stop (owner, 2026-12-23). [macOS done][maccombined], except Google full screen and the dark Publish and Projects screens; Windows open.
- [ ] **Left over from the final runs, both systems** ([Windows steps][winblock], [macOS steps][macblock]): the 500-file import (section 4), the narrow-window rest (section 3), the unitless DXF and a wrong zone (section 9), and the short stopped-export note ([#252][p252]). [macOS done][maccombined], except taking a unit override off again; Windows open.
- [ ] **Left over, Windows only:** the full [#149][workflow] workflow with relink and hashes (section 6), placing the synthetic drawings (section 9), the 10,000-photo catalog, and a Google page published with the network really off (section 7).
- [x] **Left over, macOS only:** Google's page after a live window resize ([#249][p249]): [PASS][maccombined].
- [ ] **Time left while several areas are made, both systems** ([#296][p296]): measured by the local agent against a real map download and Google's map (section 7, "Is the time left right?", in the [Windows][winblock] and [macOS][macblock] steps).
- [ ] **Google map over open sea, over a coast and with no network, both systems** ([#302][p302]): moved to the final runs by the owner ([D23][decisions]), section 7 of the [Windows][winblock] and [macOS][macblock] steps. The whole-world pages passed on Windows before the merge.
- [ ] **Publish preview progress card, both systems** ([#304](https://github.com/raisinbran/Photo-Mapper/pull/304)): one-page Google preview, the full capture on Save, minimize and return during a capture, Esri or MapTiler tile progress, page numbers over several areas, and switching to Photos during a save's capture. Deferred from the pull request to the final app check (owner, 2026-12-27, chose "Defer to final app check" when asked "Defer PR 304's Windows and Mac app checks until after merge?").
- [ ] **Google preview after a small move of the map, both systems** ([#309][p309]): moved to the final runs by the owner ([D24][decisions]), section 7 of the [Windows][winblock] and [macOS][macblock] steps. Not run against Google's real map before the merge, its speed included.
- [ ] **Turned pages and areas over Google's map, both systems** ([#324][p324]): moved to the final runs by the owner ([D32][decisions]), section 7 of the [Windows][winblock] and [macOS][macblock] steps. Run only in a Linux build before the merge.
- [ ] **New app icon on the built app, both systems** ([#300][p300]): moved to the final runs by the owner ([D25][decisions]), section 8 of the [Windows][winblock] and [macOS][macblock] steps. Not seen on a desktop before the merge.
- [ ] **Candidate packages:** freeze one commit, build it on both systems, and record SHA-256 and the rebuild comparison in the [reproducibility record][repro] (section 9c). First open and notices on those packages.
- [ ] **Owner's review of print areas** ([D22][decisions]): the owner checks placing, resizing and page shape before V1 (2026-12-27: "Before V1, it is required that i have the opportunity to review the print area feature to make sure it is implemented properly.")
- [ ] **Owner's manual UI lookover** of the installed candidate, before the release PR ([#236][p236]); no screenshots.

### Owner decisions

- [x] 2026-12-25 ([D14-D17][decisions]): PDF layout, paper sizes and credit placement in V1; DWG in V1 after a LibreDWG trial; PDF and print-area rotation required in V1, on-screen rotation wanted if practical; sheet sets belong to a project and remember filters, map and title text.
- [x] GeoPackage import deferred to after V1 (owner, 2026-12-25, [D18][decisions]).
- [x] R04 terrain and hybrid layers in V1 (2026-12-20, "Add it, test on desktop"; built in [#241][p241], checked in the final runs). Intel Mac out of V1; Apple silicon only (D06; owner, 2026-12-20: "you/claude and i had both agreed to remove intel mac compatibility/checks earlier"). Radius filter and metadata filters beyond R07 out of V1 (owner, 2026-12-20: "go with your rec"). Linux deferred past V1 (2026-12-19). Truncated JPEGs refused (2026-12-20). WebView2 egress uncertainty accepted (2026-12-13). CAD checks on synthetic drawings (2026-12-19).

### Release PR

- [ ] Resolve all required behaviors or explicit owner-approved scope dispositions without weakening privacy/zero cost. Required CI, exact-head independent reviews, package provenance, native evidence and owner approval before 1.0.0. The version is not bumped until the real app is next installed on a computer (owner, 2026-12-19). No public distribution claim or new purchase.

## Evidence limitations and review

This is a source and evidence inventory written in the cloud at [5ca7098][base23]. No app build, native run, egress capture, provider request or CAD/print run was performed for it. Results quoted from the native reports keep their own tested commits, which are older than this baseline. Green CI alone is not installed-app approval.

[base23]: https://github.com/raisinbran/Photo-Mapper/commit/5ca7098
[macfinal]: v1-checks-macos-final-2026-12.md
[maccombined]: v1-checks-macos-combined-2026-12.md
[winfinal]: v1-checks-windows-final-2026-12.md
[wingoogle]: google-fixes-checks-windows-2026-12.md
[wf149win]: native-workflow-149-windows.md
[mac10k]: native-checks-macos-v1-2026-12.md
[p249]: https://github.com/raisinbran/Photo-Mapper/pull/249
[p251]: https://github.com/raisinbran/Photo-Mapper/pull/251
[p252]: https://github.com/raisinbran/Photo-Mapper/pull/252
[p253]: https://github.com/raisinbran/Photo-Mapper/pull/253
[p255]: https://github.com/raisinbran/Photo-Mapper/pull/255
[p256]: https://github.com/raisinbran/Photo-Mapper/pull/256
[p257]: https://github.com/raisinbran/Photo-Mapper/pull/257
[p258]: https://github.com/raisinbran/Photo-Mapper/pull/258
[p259]: https://github.com/raisinbran/Photo-Mapper/pull/259
[p246]: https://github.com/raisinbran/Photo-Mapper/pull/246
[p247]: https://github.com/raisinbran/Photo-Mapper/pull/247
[versions20]: versioning.md
[db-v12]: ../src-tauri/src/db.rs
[v1mac]: v1-checks-macos-2026-12.md
[v1win]: v1-checks-windows-2026-12.md
[macv1]: native-checks-macos-v1-2026-12.md
[hovermac]: hover-thumbnails-macos-2026-12.md
[mapsmac]: map-services-macos-2026-12.md
[build-install]: build/build-and-install.md
[p165]: https://github.com/raisinbran/Photo-Mapper/pull/165
[p166]: https://github.com/raisinbran/Photo-Mapper/pull/166
[p168]: https://github.com/raisinbran/Photo-Mapper/pull/168
[p169]: https://github.com/raisinbran/Photo-Mapper/pull/169
[p170]: https://github.com/raisinbran/Photo-Mapper/pull/170
[p172]: https://github.com/raisinbran/Photo-Mapper/pull/172
[p173]: https://github.com/raisinbran/Photo-Mapper/pull/173
[p174]: https://github.com/raisinbran/Photo-Mapper/pull/174
[p176]: https://github.com/raisinbran/Photo-Mapper/pull/176
[p181]: https://github.com/raisinbran/Photo-Mapper/pull/181
[p184]: https://github.com/raisinbran/Photo-Mapper/pull/184
[p186]: https://github.com/raisinbran/Photo-Mapper/pull/186
[p189]: https://github.com/raisinbran/Photo-Mapper/pull/189
[p195]: https://github.com/raisinbran/Photo-Mapper/pull/195
[p199]: https://github.com/raisinbran/Photo-Mapper/pull/199
[p200]: https://github.com/raisinbran/Photo-Mapper/pull/200
[p204]: https://github.com/raisinbran/Photo-Mapper/pull/204
[p205]: https://github.com/raisinbran/Photo-Mapper/pull/205
[p207]: https://github.com/raisinbran/Photo-Mapper/pull/207
[p208]: https://github.com/raisinbran/Photo-Mapper/pull/208
[p215]: https://github.com/raisinbran/Photo-Mapper/pull/215
[p216]: https://github.com/raisinbran/Photo-Mapper/pull/216
[p220]: https://github.com/raisinbran/Photo-Mapper/pull/220
[p224]: https://github.com/raisinbran/Photo-Mapper/pull/224
[p225]: https://github.com/raisinbran/Photo-Mapper/pull/225
[p226]: https://github.com/raisinbran/Photo-Mapper/pull/226
[p227]: https://github.com/raisinbran/Photo-Mapper/pull/227
[p228]: https://github.com/raisinbran/Photo-Mapper/pull/228
[p229]: https://github.com/raisinbran/Photo-Mapper/pull/229
[p230]: https://github.com/raisinbran/Photo-Mapper/pull/230
[p231]: https://github.com/raisinbran/Photo-Mapper/pull/231
[p232]: https://github.com/raisinbran/Photo-Mapper/pull/232
[p233]: https://github.com/raisinbran/Photo-Mapper/pull/233
[p236]: https://github.com/raisinbran/Photo-Mapper/pull/236
[p239]: https://github.com/raisinbran/Photo-Mapper/pull/239
[repro]: build/reproducibility.md
[winblock]: windows-block-final.md
[macblock]: mac-block-final.md
[p241]: https://github.com/raisinbran/Photo-Mapper/pull/241
[p162]: https://github.com/raisinbran/Photo-Mapper/pull/162

[b4]: https://github.com/raisinbran/Photo-Mapper/issues/13
[printreq]: ../dev-plan/09-map-print-and-pdf.md#owner-requirements-recorded-2026-12-25
[decisions]: ../dev-plan/07-decisions-for-approval.md#owner-decisions-recorded-2026-12-25
[p275]: https://github.com/raisinbran/Photo-Mapper/pull/275
[p276]: https://github.com/raisinbran/Photo-Mapper/pull/276
[p278]: https://github.com/raisinbran/Photo-Mapper/pull/278
[p279]: https://github.com/raisinbran/Photo-Mapper/pull/279
[p280]: https://github.com/raisinbran/Photo-Mapper/pull/280
[p281]: https://github.com/raisinbran/Photo-Mapper/pull/281
[p282]: https://github.com/raisinbran/Photo-Mapper/pull/282
[p283]: https://github.com/raisinbran/Photo-Mapper/pull/283
[p284]: https://github.com/raisinbran/Photo-Mapper/pull/284
[p285]: https://github.com/raisinbran/Photo-Mapper/pull/285
[p286]: https://github.com/raisinbran/Photo-Mapper/pull/286
[p287]: https://github.com/raisinbran/Photo-Mapper/pull/287
[p288]: https://github.com/raisinbran/Photo-Mapper/pull/288
[p289]: https://github.com/raisinbran/Photo-Mapper/pull/289
[p296]: https://github.com/raisinbran/Photo-Mapper/pull/296
[p302]: https://github.com/raisinbran/Photo-Mapper/pull/302
[p309]: https://github.com/raisinbran/Photo-Mapper/pull/309
[p324]: https://github.com/raisinbran/Photo-Mapper/pull/324
[p300]: https://github.com/raisinbran/Photo-Mapper/pull/300
[requirements]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/dev-plan/01-product-requirements.md
[beta-decision]: https://github.com/raisinbran/Photo-Mapper/issues/6#issuecomment-7423119412
[arch-decision]: https://github.com/raisinbran/Photo-Mapper/issues/6#issuecomment-7430683575
[delivery]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/dev-plan/06-delivery-and-acceptance.md
[p12]: https://github.com/raisinbran/Photo-Mapper/pull/12
[p72]: https://github.com/raisinbran/Photo-Mapper/pull/72
[p18]: https://github.com/raisinbran/Photo-Mapper/pull/18
[import]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/src/import.rs
[import-panel]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/ImportPanel.svelte
[b2m]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b2-macos-results.md
[b2w]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b2-windows-results.md
[p17]: https://github.com/raisinbran/Photo-Mapper/pull/17
[metadata]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/src/metadata.rs
[p19]: https://github.com/raisinbran/Photo-Mapper/pull/19
[geo-tests]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/geo.test.ts
[providers]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b3-provider-evidence.md
[p105]: https://github.com/raisinbran/Photo-Mapper/pull/105
[p23]: https://github.com/raisinbran/Photo-Mapper/pull/23
[p20]: https://github.com/raisinbran/Photo-Mapper/pull/20
[p34]: https://github.com/raisinbran/Photo-Mapper/pull/34
[point-list]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/PointList.svelte
[p21]: https://github.com/raisinbran/Photo-Mapper/pull/21
[p30]: https://github.com/raisinbran/Photo-Mapper/pull/30
[app]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src/App.svelte
[p54]: https://github.com/raisinbran/Photo-Mapper/pull/54
[p118]: https://github.com/raisinbran/Photo-Mapper/pull/118
[export-limits]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/export-limits.md
[config]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src-tauri/tauri.conf.json
[commands]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src-tauri/tests/command_allowlist.rs
[p25]: https://github.com/raisinbran/Photo-Mapper/pull/25
[privacy]: https://github.com/raisinbran/Photo-Mapper/issues/142
[webview2-decision]: https://github.com/raisinbran/Photo-Mapper/issues/142#issuecomment-7684678094
[limits-webview2]: release-notes-and-limits.md#online-maps-and-privacy
[p147]: https://github.com/raisinbran/Photo-Mapper/pull/147
[p146]: https://github.com/raisinbran/Photo-Mapper/pull/146
[p151]: https://github.com/raisinbran/Photo-Mapper/pull/151
[p152]: https://github.com/raisinbran/Photo-Mapper/pull/152
[p157]: https://github.com/raisinbran/Photo-Mapper/pull/157
[p158]: https://github.com/raisinbran/Photo-Mapper/pull/158
[win143]: native-checks-143-windows.md
[p148]: https://github.com/raisinbran/Photo-Mapper/pull/148
[workflow]: https://github.com/raisinbran/Photo-Mapper/issues/149
[p16]: https://github.com/raisinbran/Photo-Mapper/pull/16
[p139]: https://github.com/raisinbran/Photo-Mapper/pull/139
[theme-tests]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/theme.test.ts
[p36]: https://github.com/raisinbran/Photo-Mapper/pull/36
[p82]: https://github.com/raisinbran/Photo-Mapper/pull/82
[p125]: https://github.com/raisinbran/Photo-Mapper/pull/125
[p84]: https://github.com/raisinbran/Photo-Mapper/pull/84
[crs-controls]: https://github.com/raisinbran/Photo-Mapper/issues/5#issuecomment-7597234706
[p132]: https://github.com/raisinbran/Photo-Mapper/pull/132
[p111]: https://github.com/raisinbran/Photo-Mapper/pull/111
[p2]: https://github.com/raisinbran/Photo-Mapper/pull/2
[inventory]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/b4-dependency-inventory.md
