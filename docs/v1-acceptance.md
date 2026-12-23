# V1 beta acceptance checklist

Tracking: [#13][b4]. Evidence baseline: [407a189][base21] (2026-12-21 Pacific time), app **0.8.1**, library schema **13** ([version history][versions20], [schema][db-v12]; 13 came with [#247][p247], so the final runs used 12). This is a documentation inventory, not release approval. Merged changes through #247 are credited, with the native reports merged by then: the macOS and Windows V1 checks ([macOS][v1mac], [Windows][v1win], which also folds in the Windows runs of 2026-12-18 and 2026-12-20), the [macOS #149 workflow][wf149mac], the [macOS hover and thumbnail check][hovermac] and the print and map-service reports. Historical links keep their tested build identities. The final Windows and macOS desktop runs on [9777935][base-final] were both partial; their reports are in open pull requests [#244][p244] (Windows) and [#245][p245] (macOS) and are quoted as such. [#246][p246] and [#247][p247] merged after those runs and have not been checked on a desktop.

## How to read the checklist

The 18 rows below correspond exactly to [R01-R18][requirements]. **done** = the stated product behavior is implemented and linked to code/test evidence; **partly** = meaningful implementation exists but part of the requirement or its evidence remains open; **missing** = no integrated implementation of the required behavior found on the baseline. A done row is not a claim that the complete current installed beta passed. Native column: Mac = macOS arm64; Win = Windows x64. "Yes" identifies remaining native checks, not a demand to repeat every previously passing test. Linux is deferred past V1 (owner, 2026-12-19); it stays a CI platform.

Apply the [December 4 beta-first decision][beta-decision] and [architecture decision][arch-decision] over the older phase ordering in the [delivery plan][delivery]. Initial beta requires the photo/map workflow, integrity, privacy, eligible online display or honest local fallback, and a runnable package. Full project/tag management, advanced photo workflow, full CAD and printing are not beta blockers merely because their V1 rows remain open. Optional F01-F19 are proposals, not acceptance requirements; no scope is added or waived here. The zero-cost gate applies throughout.

## Requirements

| ID | Requirement | Status | Evidence on baseline and remaining gap | Native Mac/Win check remaining |
| --- | --- | --- | --- | --- |
| R01 | Local desktop, no required account, Windows/macOS/Linux and portability | partly | [#12][p12] desktop shell; [#72][p72] real-download launch; [#216][p216] records a Windows NSIS installer and the macOS app and dmg holding both notice files; the [Windows checks][v1win] installed and uninstalled the per-user installer; [build and install][build-install] steps ([#226][p226]); [rebuild comparison][repro] tool ([#239][p239]); the first comparisons differed on both systems ([#244][p244], [#245][p245]) and [#246][p246] added linker settings for that, not yet rechecked. Mac arm64 and Win x64 run. **Linux deferred past V1** (owner, 2026-12-19: it can't be checked by hand without a Linux desktop). **Intel Mac out of V1** (owner, 2026-12-20): V1 builds and supports Apple silicon Macs only. Candidate package launch, upgrade route, rebuild comparison and portability not closed. | Yes, both: candidate package first open, chosen install and upgrade route, rebuild comparison and candidate SHA-256 record. |
| R02 | Native multi-photo import, per-file outcomes, keep successful files on partial failure | partly | [#18][p18], [import engine][import], [report panel][import-panel]. Cut-off JPEGs are refused at import ([#220][p220], owner decision on #214, 2026-12-20), checked by a generator test that runs the importer ([#233][p233]). [Windows][v1win]: 500-file import, cancel part-way, quit and relaunch, and originals unchanged all PASS; its count FAIL was the truncated JPEGs, since refused, and the cut-off files were refused natively on b0b8cf7 and cb3d88e. [macOS][v1mac]: 1,000 full-size photos imported. Problem names listed up to 200, the rest counted. | Yes, both: the 500-file mixed import on the candidate (`import-500` set, [test photos](test-photos.md)), with refused cut-off files. |
| R03 | Local GPS/capture extraction, accurate positions and unlocated photos retained | done | [#17][p17], [metadata tests][metadata] cover full timestamp, offset, invalid/missing/zero GPS and PNG EXIF; [#19][p19], [geo tests][geo-tests] and both [B2 Mac][b2m]/[B2 Win][b2w] show stored zero, signed hemispheres, UTC and unlocated records. The shared generator's `--verify` reads every set back with the app's own reader ([#208][p208]). JPEG/PNG baseline only; optional codecs not implied. | Yes, both: candidate fixture sweep with `--verify` and numeric position error <= 1e-6 degrees. |
| R04 | Eligible map providers and street/satellite/terrain/hybrid layers | partly | Keyless USGS aerial (US) and EOX 2016 worldwide satellite ([#174][p174]); your own XYZ source ([#176][p176]); Google satellite and street as Google's own embedded page, and Esri and MapTiler with the owner's own free key ([#181][p181], owner approvals 2026-12-15/16); OSM street and blank fallback. Google's page is sent a rounded centre ([#229][p229]) and its dead controls are hidden, except "Terms", which has a tooltip saying why it does nothing ([#256](https://github.com/raisinbran/Photo-Mapper/pull/256)). Native: [macOS map services][mapsmac], [Windows checks][v1win] (embed alignment, 180°, credit row). Terrain and hybrid layers are **in V1** (owner, 2026-12-20: "Add it, test on desktop"): MapTiler hybrid, topo and outdoor, Esri outdoor and imagery with labels, and Google terrain, in [#241][p241]. Windows drew Google terrain relief at zooms 8 to 12 and none at 13 and 15 ([#244][p244]), so [#246][p246] stops it at 12. Esri and MapTiler keys were not entered in either final run. | Yes, both: Esri and MapTiler with real free keys, the terrain and hybrid maps and whether Google terrain draws terrain (final runs, section 9b), page-swap flash, the narrow-map credit row ([#234][p234], deferred by the owner to the final Windows run). |
| R05 | Anchored photo thumbnails and accurate matching thumbnail clusters | done | Small pictures above single photo dots ([#166][p166]); a hover card for groups with an exact count and previews ([#165][p165]); [#23][p23] and [geo tests][geo-tests] for coincident IDs and wrap. [macOS check][hovermac]: card placement, antimeridian and world copies, both themes, hides on pan/zoom/click/Escape, all PASS. Groups show a count with previews on hover, not a picture mosaic on the map. | Yes, Windows: pictures and group cards with real images; both: count and membership after filters. |
| R06 | Immediate larger local preview; click/keyboard equivalent; multi-photo cluster preview | done | [#20][p20], [#34][p34], hover a picture for the larger preview and click to select ([#168][p168]), group card ([#165][p165]), [keyboard list][point-list]; hover timing in Settings > Diagnostics ([#200][p200]). Cached hover p95: [macOS][v1mac] 37 ms over 48 cards, [Windows][v1win] 9.9 ms over 90 cards (target <= 150 ms). The read-from-disk path was not exercised on either. | Yes, both: uncached hover timing; Windows orientation check. |
| R07 | Photo list, search/sort and location/date/camera filters shared with map | partly | [#21][p21], [#30][p30], [#151][p151] (project/tag filters), [#152][p152] (file-name search, sort, map-area filter); filters fold behind **More filters** ([#199][p199]); whole dates in a narrow window ([#227][p227]). Native: [Windows #143 checks][win143], [macOS][v1mac] filters, layout and tab order PASS. A radius filter and metadata filters beyond R07 are **out of V1** (owner, 2026-12-20). | Yes, both: the final narrow-window date check ([#227][p227]). |
| R08 | Project/tag CRUD and batch many-to-many assignment without copying originals | partly | [#146][p146] membership store (schema 10), [#151][p151] UI and batch assignment, [#157][p157] removal. [Windows][win143] created, assigned and upgraded a 20,000-photo library; [macOS][macv1] layout and keyboard order PASS, and project and tag membership survived backup and restore in the [macOS #149 run][macv1]. Frozen export/print with membership filters not separately checked. | Yes, both: batch membership on 100 of 500 photos with original hashes, on the candidate. |
| R09 | Batch original export, progress, collision handling and truthful results | partly | Hash-verified copies, preview, Skip, Keep both and opt-in Replace ([#54][p54]-[#118][p118]); cleanup after a stopped export ([#172][p172]); Skip and Keep both follow the preview for names that may be one file, numbered names kept within 200 bytes ([#215][p215], closing #212 and #213); Keep both count fix ([#225][p225]). [macOS][v1mac] APFS export, read-only clash, kill and relaunch PASS; [Windows][v1win] NTFS NFC/NFD export PASS on cb3d88e. [Export limits][export-limits] keeps the accepted residual risks. A leftover temporary file from a real kill was not produced on the 2026-12-18 macOS run (INCONCLUSIVE). The unfinished-export notice was cut off on macOS ([#245][p245]); [#246][p246] fixes it, not yet rechecked. | Yes, both: STRASSE/STRAßE and Keep both with shared names on NTFS; FAT/exFAT refusal. |
| R10 | No unauthorized runtime network requests or photo disclosure | partly | [CSP][config], [command allowlist test][commands], [#25][p25], [#105][p105]; Google's frame is the one `frame-src` exception, keyless, no referrer, sandboxed ([#181][p181]), sent a rounded centre ([#229][p229]). [#142][privacy] is closed: [#147][p147] attributed the Windows WebView2 requests to the runtime as far as measured, [#148][p148] recorded macOS withdrawal and cache clearing, and the owner accepted the remaining WebView2 uncertainty as a [stated limitation][limits-webview2] ([decision][webview2-decision]), a disposition, not a measured pass. | Yes: full offline workflow under [#149][workflow]. |
| R11 | Restart durability and no original deletion or modification on library/project removal | partly | Referenced originals, backup/restore, relink, removal without touching files ([#16][p16]-[#158][p158]). [macOS][v1mac]: upgrade of an old-build library to schema 12 with flags, unit override and controls kept, originals unchanged; [macOS #149][macv1]: backup, restore and relink with photos, drawing, project, tag and flag kept, originals re-hashed unchanged. [Windows][v1win]: restore on schema 12 and the restore-close retest (process and lock gone in 0.2 to 0.7 s) PASS. Cross-OS restore NOT RUN. | Yes: Windows full #149 workflow (relink, hash compare) on the candidate; cross-OS backup restore. |
| R12 | Comfortable hundreds of photos; 1,000 plotted and 10,000 catalog stress | partly | 1,000 full-size photos: pan/zoom p95 18 ms [macOS][v1mac] and 5.8 ms [Windows][v1win] (target <= 33 ms); picture timing ([#169][p169]) p95 49-50 ms macOS, 11-16 ms Windows; cached hover above; Windows camera and date filters about 0.12-0.15 s, macOS within about 1 s (read from still captures, not timed); memory 366-405 MB macOS, 440-511 MB Windows. "Map usable after" now counts from when the map was made ([#228][p228], closing #219). 10,000-photo catalog not run on the current build. | Yes, both: timed filter p95 <= 250 ms on 1,000 photos, the 10,000-photo catalog, map readiness after a large import. |
| R13 | Scribe-derived tonal, accessible UI | partly | [theme contrast tests][theme-tests], [#162][p162], [#199][p199], [#227][p227]; controls that do much less than they seem are greyed with a one-word reason (owner rule, [#231][p231], `dev-plan/04-ui-ux.md`). [macOS][v1mac] layout at three sizes in both themes and tab order PASS; [Windows][v1win] 1280x720 and 1000x720 PASS. Screen readers not checked. | Yes, both: the rest of the narrow-window and grey-out checks ([#244][p244] found the Google logo clipped at 700 and 705 px map width), and the owner's manual UI lookover on the candidate. |
| R14 | Read-only CAD/interchange reference geometry with curves/fills/alignments and reported omissions | partly | ASCII DXF and LandXML readers ([#82][p82]-[#125][p125]). Owner decision 2026-12-19: checks use made-up Civil 3D-style drawings, as real exports are partly proprietary; [#232][p232] generates them and reads them back with the app's own readers. Both final runs imported the synthetic set ([#244][p244], [#245][p245]); only the macOS run placed and displayed it. GeoPackage not integrated. Direct DWG/DGN desirable, not mandatory. | Yes, both: native import and display of the synthetic set; 100k entities plus 1k photos. |
| R15 | Multiple drawings, layers/styles, CRS/units resolution and control registration | partly | [#84][p84]-[#139][p139]: known CRS and control placement, layers, opacity, photo-assisted suggestions, about 2,000 projected systems, DXF unit override; [independent controls][crs-controls] for eight California definitions. [macOS #149][macv1]: placement survived backup, restore and relink. Wider primary controls and native placement accuracy unverified. No survey-grade claim. | Yes, both: wrong zone/unit/axis and held-out points on the candidate. |
| R16 | Current/custom extent map print or PDF with preview, page controls, permitted layers | done | One page or a sheet set of named areas, fit or fixed scale, key page ([#170][p170], [#173][p173], [#189][p189]); imagery under pages, tile services and Google captured from the window ([#184][p184], [#186][p186], [#195][p195]); one Google credit, Print renamed Publish ([#204][p204], [#224][p224], [#230][p230]). [macOS][v1mac] sheet set over USGS, save and replace, Google page with network off PASS; [Windows][v1win] Google satellite and key page PASS on cb3d88e. The PDF map now fills its page, starts in the area's orientation and has a margin choice ([#247][p247]), not yet checked on a desktop. No OS printer path (PDF only). | Yes, Windows: Google street print on the candidate. |
| R17 | Right-hand All/In View list, consistent filters/map/clusters/previews/print | done | [app][app], [#111][p111], [geo tests][geo-tests], [#21][p21], [#36][p36], [#132][p132]; one predicate set for project, tag, search and map-area filters ([#151][p151], [#152][p152]); map pictures and group cards follow the same shown set ([#165][p165], [#166][p166]); a sheet prints the photos the map shows now inside its area. | Yes, both: exact IDs at edges, dateline and world copies on the candidate. |
| R18 | Zero incremental spend and lawful no-charge dependencies/services | partly | [#2][p2], [provider evidence][providers], [locked dependency inventory][inventory]; complete upstream licence texts and the notices file installed with the app ([#205][p205], [#207][p207], [#216][p216]). Every map source is keyless or uses the owner's own free key; Esri and MapTiler never on pay-as-you-go; Google Map Tiles and Azure Maps excluded because they need billing. Pre-execution build-tool provenance not recorded. | Yes, both: notices in the candidate packages; provider credits on screen and in PDFs. |

Summary: 5 done, 13 partly, 0 missing. These are full requirement coverage statuses, not an estimate of release completion percentage.

## What stands between main and the V1 release PR

Checked against main [407a189][base21] on 2026-12-21. Native means a person or a local agent on that machine; the cloud cannot reach the map services or run the app.

### Native runs (owner's machines)

- [ ] Finish the final Windows desktop run (partial so far, [#244][p244]): [docs/windows-block-final.md][winblock] (Google look, rounding, greys and sheet sets; narrow window and the 552-723 px credit row ([#227][p227], [#234][p234]); the terrain and hybrid maps with the owner's keys and Google terrain ([#241][p241], section 9b); readiness after import; 180°; #149 workflow; #103 printing; notices; synthetic CAD).
- [ ] Finish the final macOS desktop run (partial so far, [#245][p245]): [docs/mac-block-final.md][macblock], the same sections, plus a check that the unfinished-export notice after a forced stop shows its whole text (section 6).
- [ ] [#149][workflow]: the Windows full workflow (relink and hash compare) on the candidate; the restore-close retest is done.
- [ ] Candidate packages: build on both systems, record SHA-256 and the rebuild comparison in the [reproducibility record][repro] (section 9c of each final run); first open, install and upgrade route, notices present.
- [ ] Owner's manual UI lookover of the actual installed app on the candidate, before the release PR ([#236][p236]); no screenshots.

### Owner decisions

- [x] R04 terrain and hybrid layers in V1 (2026-12-20, "Add it, test on desktop"; built in [#241][p241], checked in the final runs). Intel Mac out of V1; Apple silicon only (D06; owner, 2026-12-20: "you/claude and i had both agreed to remove intel mac compatibility/checks earlier"). Radius filter and metadata filters beyond R07 out of V1 (owner, 2026-12-20: "go with your rec"). Linux deferred past V1 (2026-12-19). Truncated JPEGs refused (2026-12-20). WebView2 egress uncertainty accepted (2026-12-13). CAD checks on synthetic drawings (2026-12-19).

### Release PR

- [ ] Resolve all required behaviors or explicit owner-approved scope dispositions without weakening privacy/zero cost. Required CI, exact-head independent reviews, package provenance, native evidence and owner approval before 1.0.0. The version is not bumped until the real app is next installed on a computer (owner, 2026-12-19). No public distribution claim or new purchase.

## Evidence limitations and review

This is a source and evidence inventory written in the cloud at [407a189][base21]. No app build, native run, egress capture, provider request or CAD/print run was performed for it. Results quoted from the native reports keep their own tested commits, which are older than this baseline. Green CI alone is not installed-app approval.

[base21]: https://github.com/raisinbran/Photo-Mapper/commit/407a189
[base-final]: https://github.com/raisinbran/Photo-Mapper/commit/9777935
[p244]: https://github.com/raisinbran/Photo-Mapper/pull/244
[p245]: https://github.com/raisinbran/Photo-Mapper/pull/245
[p246]: https://github.com/raisinbran/Photo-Mapper/pull/246
[p247]: https://github.com/raisinbran/Photo-Mapper/pull/247
[versions20]: versioning.md
[db-v12]: ../src-tauri/src/db.rs
[v1mac]: v1-checks-macos-2026-12.md
[v1win]: v1-checks-windows-2026-12.md
[wf149mac]: native-workflow-149-macos.md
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
[p234]: https://github.com/raisinbran/Photo-Mapper/pull/234
[p236]: https://github.com/raisinbran/Photo-Mapper/pull/236
[p239]: https://github.com/raisinbran/Photo-Mapper/pull/239
[repro]: build/reproducibility.md
[winblock]: windows-block-final.md
[macblock]: mac-block-final.md
[p241]: https://github.com/raisinbran/Photo-Mapper/pull/241
[p162]: https://github.com/raisinbran/Photo-Mapper/pull/162

[b4]: https://github.com/raisinbran/Photo-Mapper/issues/13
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
