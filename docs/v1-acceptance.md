# V1 beta acceptance checklist

Tracking: [#13][b4]. Evidence baseline: [9112b8d3][base] (2026-12-12 Pacific time), app **0.4.0**, library schema **9** ([version history][versions], [schema][db-v9]). This is a documentation inventory, not release approval. Merged changes through #141 are credited; historical links retain their tested build identities. **Privacy update, 2026-12-13:** R10 and the #142 items under P0 were refreshed at [ff52c20][privacy-base], after #138 and #140 merged, and the P1 #143 item now separates R07 scope from optional filters; **Organization update, 2026-12-14:** R07, R08, R11, R17 and the #143 rows reflect merged #146, #151, #152, #157, #158 and the Windows report in #161; every other row still reflects the 9112b8d3 baseline. [#147][p147] also records the owner's 2026-12-13 acceptance of the remaining WebView2 uncertainty; open PR #148 is a native observation, not accepted evidence.

## How to read the checklist

The 18 rows below correspond exactly to [R01-R18][requirements]. **done** = the stated product behavior is implemented and linked to code/test evidence; **partly** = meaningful implementation exists but part of the requirement or its evidence remains open; **missing** = no integrated implementation of the required behavior found on the baseline. A done row is not a claim that the complete current installed beta passed. Native column: Mac = macOS arm64; Win = Windows x64. "Yes" identifies remaining native checks, not a demand to repeat every previously passing test. Linux is a feasibility/CI platform for beta; final platform scope is unchanged.

Apply the [December 4 beta-first decision][beta-decision] and [architecture decision][arch-decision] over the older phase ordering in the [delivery plan][delivery]. Initial beta requires the photo/map workflow, integrity, privacy, eligible online display or honest local fallback, and a runnable package. Full project/tag management, advanced photo workflow, full CAD and printing are not beta blockers merely because their V1 rows remain open. Optional F01-F19 are proposals, not acceptance requirements; no scope is added or waived here. The zero-cost gate applies throughout.

## Requirements

| ID | Requirement | Status | Evidence on baseline and remaining gap | Native Mac/Win check remaining |
| --- | --- | --- | --- | --- |
| R01 | Local desktop, no required account, Windows/macOS/Linux and portability | partly | [#12][p12] desktop shell; [#72][p72] real-download launch and [#80][p80] rebuilt bundle/installer notice inspection. Mac arm64 and Win x64 run; Linux feasibility only. Trusted build-tool provenance, current package acceptance and portability not closed. | Yes, both: trusted package launch, chosen install route, upgrade and portability. Linux final acceptance separate. |
| R02 | Native multi-photo import, per-file outcomes, keep successful files on partial failure | partly | [#18][p18], [import engine][import], [report panel][import-panel]; [B2 Mac][b2m] and [B2 Win][b2w] each imported 12 files: 10 added, one duplicate and one failed. Successes are summarized; detailed skipped/failed names capped at 200. No full per-file result or 500-file mixed native acceptance yet. | Yes, both: representative 500-file import, failed/duplicate/cancel/restart, hashes and truthful outcome counts. |
| R03 | Local GPS/capture extraction, accurate positions and unlocated photos retained | done | [#17][p17], [metadata tests][metadata] cover full timestamp, offset, invalid/missing/zero GPS and PNG EXIF; [#19][p19], [geo tests][geo-tests] and both [B2 Mac][b2m]/[B2 Win][b2w] show stored zero, signed hemispheres, UTC and unlocated records. JPEG/PNG baseline only; optional codecs not implied. | Yes, both: current package fixture sweep and numeric position error <= 1e-6 degrees against independent controls (rendering/pixel error separate). Prior small native proof exists. |
| R04 | Eligible map providers and street/satellite/terrain/hybrid layers | partly | [#24][p24]-[#27][p27], [provider evidence][providers], [#105][p105]; OSM street tiles and blank fallback implemented, live street tiles and attribution recorded on [Mac][b3m] and [Win][b3w]. No local raster/pack or approved aerial/terrain/hybrid adapter. [#11 research][imagery] is candidate evidence, not authorization to enable. | Yes, both: street/blank switch, attribution, denial/offline behavior; each new provider only after terms and no-cost eligibility. |
| R05 | Anchored photo thumbnails and accurate matching thumbnail clusters | partly | [MapView][map-view] has local circle point/cluster layers, exact count labels and expansion; [#23][p23] and [geo tests][geo-tests] handle coincident IDs and wrap. Native B3 shows count bubbles, not anchored photo thumbnails or thumbnail clusters. | Yes, both: actual JPEG/PNG marker/cluster thumbnails, count and membership after pan/zoom/filter, coincident and wrap cases. |
| R06 | Immediate larger local preview; click/keyboard equivalent; multi-photo cluster preview | partly | [#20][p20], [#23][p23], [#34][p34], [preview][hover-preview], [keyboard list][point-list]. B2 native previews exist; Mac orientation verified, Win orientation test only automated. [B3 Win][b3w] explicitly reports no ordinary cluster hover card; coincident stack lists members. B3 hover uses fixtures without image files, not measured real cached latency. | Yes, both: real cached/uncached image hover, cluster images, click/keyboard/Escape, p95 <= 150 ms cached. |
| R07 | Photo list, search/sort and location/date/camera filters shared with map | partly | [#19][p19], [#21][p21], [#30][p30], [filter implementation][filters], [filter tests][filter-tests] implement camera, inclusive camera-calendar date and undated filter; [app][app] shares the filtered set, viewport list scope and missing-original toggle. [#151][p151] adds project and tag filters; [#152][p152] adds literal file-name search, stable list sort and a map-area (rectangle) filter. Radius and metadata filters beyond R07 remain unbuilt and need owner approval. Viewport list scope is not a geographic filter. A [Windows run on synthetic photos][win143] ([#161][p161]) checked search, sort, camera/date counts and six correct antimeridian matches; representative real-world data and Mac are not yet checked. | Yes, both: combined real-data filters, counts, keyboard and search/sort/spatial filtering. |
| R08 | Project/tag CRUD and batch many-to-many assignment without copying originals | partly | [#146][p146] adds the membership store (schema 10); [#151][p151] adds the project and tag UI, batch assignment of the selected or listed photos and the shared filters, without touching originals. Flags are not projects/tags. [Windows][win143] ([#161][p161]) created and assigned groups through the app, drove the controls by keyboard, restarted with a larger seeded group catalog, and kept photo, group and link row digests across a 20,000-photo schema-10 upgrade. Partial evidence: no Mac run, and full membership, backup/restore and frozen-job coverage is open. | Yes, Mac; Windows for the rest: batch membership at 100 of 500 photos, backup/restore and relink, frozen export/print jobs, original hashes. |
| R09 | Batch original export, progress, collision handling and truthful results | partly | [#54][p54], [#55][p55], [#81][p81], [#93][p93], [#95][p95], [#96][p96], [#104][p104], [#110][p110], [#118][p118] implement hash-verified copies, explicit Replace, partial-file reporting and ordinary permission-bit preservation. Unix replacement temp is restricted while written; Windows inherits folder ACLs; owner/group/ACLs/extended attributes are not preserved. [Export limits][export-limits] documents accepted residual pathname/redirection risks, including non-root-confined first reads and possible change between verification and copy. [Mac][native-mac]/[Win][native-win] reports and [Windows trial][win-data] describe earlier builds, not proof of later fixes. | Yes, both: NTFS/APFS read-only, Unicode/long names, hash/cancel/kill/cleanup, collisions, permissions and redirected sources. |
| R10 | No unauthorized runtime network requests or photo disclosure | partly | [CSP][config], [command allowlist test][commands], [#25][p25], [#105][p105] restrict OSM and fix queued consent/restore under the accepted logical-admission contract. [Windows B4][b4w] records unexplained TCP/UDP 443 traffic in repeated idle runs and an earlier port-80 observation. Merged [Mac #138][p138] and [Win #140][p140] record positive OSM and restore-off observations on older builds, inconclusive withdrawal and further Windows WebView2 connections with maps off. [Win #147][p147]: a static WebView2 page reproduced both external request categories logged for the app (runtime configuration GETs and component-updater POSTs); that does not show the individual requests were identical or that all app traffic is attributed, and their payloads and any app-derived fields are unknown. After a WebView2 profile was reused, two browser sockets per host (one destination only in the control, one only in the app) remain unattributed; a later pair on 0.7.0 with NetLog on both reused stores found that neither NetLog records those sockets, so the pattern occurs without Photo Mapper but its purpose is still unknown. Open [Mac #148][p148]: with tile traffic slowed, two more tile files appeared after the first off reading in each of the three qualifying runs, sampled counters then stayed unchanged, and no new connection or tile at the earlier zoom level was observed after re-enabling; polling cannot show which requests were running or queued at opt-out. Cache clearing worked. Polling does not establish zero traffic. [#142][privacy] tracks the rest. | Yes: full offline workflow and shutdown under [#149][workflow]. The owner accepted on 2026-12-13 the remaining uncertainty about WebView2's connections, including the unattributed browser sockets whose contents are unknown, as a [stated limitation][limits-webview2], not a measured pass ([decision][webview2-decision]). |
| R11 | Restart durability and no original deletion or modification on library/project removal | partly | [#16][p16]-[#20][p20], [#53][p53], [#56][p56]-[#57][p57], [#60][p60], [#66][p66]-[#67][p67], [#107][p107], [#109][p109], [#115][p115], [#123][p123], [#139][p139]. Referenced originals, restart, backup/restore, relink, drawing validation, LandXML/schema 8 and schema 9 unit overrides implemented. Restore clears stamps and online consent; folder reapproval not implemented by owner decision (trusted backups only). [Backup limits][backup] and [relink guide][relink] qualify portability. [#157][p157] and [#158][p158] remove photos from the library only, with stale-request protection. The [Windows removal trial][win143] ([#161][p161]) kept all 60 original hashes, relinked mixed photos and a drawing, and a bounded focus rerun passed (Light only; Dark, the rerun executable hash and the rerun original rehash were not recorded). Mac, the native schema round-trip and screen-reader verification of the removal result's accessible name remain open. | Yes, both: earlier-schema upgrade, interrupted restore, source hashes, missing/relinked roots, mixed drawings and overrides, cross-OS portability and removal when supported. |
| R12 | Comfortable hundreds of photos; 1,000 plotted and 10,000 catalog stress | partly | [B3 Mac][b3m] p95 frame 18 ms; [B3 Win][b3w] 8.7-8.9 ms with synthetic 1k/10k points (target <= 33 ms). [#40][p40] Mac 10k filter-to-list median ~20 ms, map settled ~33-34 ms, not p95; [filter benchmark][filter-bench] is logic only. Real-image import, memory under decode/preview and native warm 10k filter/hover p95 remain unproven. | Yes, both: real-image workload, 500 import, 1k plotted/10k catalog, whole-process-tree memory, p95 filter <= 250 ms and hover <= 150 ms. |
| R13 | Scribe-derived tonal, accessible UI | partly | [#12][p12], [theme contrast tests][theme-tests], [keyboard list][point-list], [#36][p36], [#108][p108], [#133][p133], [#134][p134]. New component harness and print/picker tests improve coverage but do not test native layout. Earlier B3 checks cover map/list/settings, not all current screens, keyboard equivalence or reduced motion. | Yes, both: 1280x720 and 1000 px wide, real scaling, both themes, keyboard/focus/tooltip/contrast and no overlap. |
| R14 | Read-only CAD/interchange reference geometry with curves/fills/alignments and reported omissions | partly | [#82][p82], [#83][p83], [#88][p88], [#90][p90], [DXF reader][dxf] support ASCII DXF line/polyline/arc/circle/nested blocks with limits/warnings. [#117][p117], [#122][p122], [#123][p123] add LandXML 1.x lines, curves, clothoids, format/reader version/CRS hint; [#125][p125] adds solid HATCH with holes and SOLID/TRACE, refusing unclear rings and reporting unsupported edges/patterns. Synthetic tests only; actual Civil 3D export, clockwise HATCH arc interpretation and native geometry/render performance unverified. GeoPackage not integrated. Direct DWG/DGN desirable, not mandatory if interchange suffices. | Yes, both: actual host export (Win), independent geometry/holes/curves, original hashes, unsupported recovery and 100k entities plus 1k photos. Verify before further CAD expansion. |
| R15 | Multiple drawings, layers/styles, CRS/units resolution and control registration | partly | [#84][p84]-[#88][p88], [#98][p98]-[#99][p99], [#108][p108], [#114][p114], [#120][p120], [#135][p135], [#136][p136], [#139][p139]. Known CRS and control placement, layer visibility/opacity, zoom to drawing, photo-assisted suggestions and approximately 2,000 projected systems ([catalog][crs-catalog]); schema 9 unit override clears placement on change. PROJ comparisons are not field-control validation. Datum-equivalence/Helmert approximations disclosed; required-grid and unsupported projections excluded. [Independent controls][crs-controls] cover eight California definitions; wider primary controls and native placement unverified. | Yes, both: wrong zone/unit/axis, independent held-out points, unresolved CRS not plotted, reload/layer/override persistence, <= 0.5 m target where precision and grids permit. No survey-grade claim. |
| R16 | Current/custom extent map print or PDF with preview, page controls, permitted layers | partly | [#128][p128]-[#132][p132], [#134][p134], [print limits][print-limits], [#141][p141]. Current-view single-page vector PDF, paper/orientation, filtered photo dots and visible CAD, preview from PDF bytes and checked native save implemented. Online map imagery under pages added in the map-imagery changes (tile services downloaded; Google captured from the window), unverified on a desktop; no OS printer integration; fixed orange/light fills rather than live drawing opacity. Native dialogs and preview/output parity unverified. | Yes, both: PDF extent/IDs/geometry, save/replace, errors/collisions and preview parity; custom extent and licensed imagery when built, printer path if required. |
| R17 | Right-hand All/In View list, consistent filters/map/clusters/previews/print | partly | [app][app], [#111][p111], [geo tests][geo-tests], [#21][p21], [#23][p23], [#36][p36], [#132][p132]. All default and remembered scope, camera/date and missing-original filters, coincident IDs; PDF uses filtered located photos/current view, independent of list scope. The project, tag, search and map-area filters share one predicate set that produces the shown set ([#151][p151], [#152][p152]); sort only reorders the list and does not change map or print membership. Thumbnail/cluster previews still missing. | Yes, both: exact IDs including unlocated/offscreen/edges/dateline/wrap, list scope independent of filters and selection/export/print snapshot consistency. |
| R18 | Zero incremental spend and lawful no-charge dependencies/services | partly | [#2][p2], [provider evidence][providers], [locked dependency inventory][inventory], [#79][p79]-[#80][p80], [notices][notices], [#136][p136], [packaging audit][license-audit]. OSM no-charge, not guaranteed. EPSG terms accepted by owner Dec 12 and acknowledged separately from PROJ licence, not a legal review. Notice set partial/redacted; pre-execution provenance and actual installer/runtime obligations incomplete. No paid service enabled in documented baseline; spending/quota behavior not independently audited. | Yes, both: actual shipped components/notices, pre-use provenance, provider attribution and mock refusal/quota; no billing exposure. |

Summary: 1 done, 17 partly, 0 missing. These are full requirement coverage statuses, not an estimate of beta completion percentage.

## Phase status (implementation, not gate approval)

| Phase | State | Remaining exit evidence |
| --- | --- | --- |
| 0 - Feasibility | Substantially complete | Actual Civil 3D export, licensed printable imagery and interchange disposition. |
| 1 / B1 - Foundation | Implemented | [#9][b1] verified target packages, reopen and privacy. |
| 2 / B2 - Import/catalog | Advanced | [#10][b2] 500-file native proof; native checks of [#143][organization] membership and removal. |
| 3 / B3 - Map interaction | Advanced | [#11][b3] thumbnail clusters/previews, exact membership and native privacy/performance. |
| 4 - Filters/export/portability | Advanced | Native checks of search, sort, filters and organization; native recovery and export QA. |
| 4A - CAD/CRS | Advanced | Actual host exports and independent controls; no indiscriminate catalog expansion. |
| 4B - Print/PDF | Partly implemented | [#103][print-issue] current PDF verification, custom extent and permitted basemap output. |
| 5 - Online adapters | Partly implemented | OSM/fallback exists; eligibility or explicit unavailable-layer decision for other layers. |
| 6 / B4 - Release acceptance | Open | [#13][b4] exact-candidate native acceptance and owner approval. |

B1-B4 tracking issues remain open. Full CAD/printing are not prerequisites for controlled beta. Stay on 0.x until V1 acceptance.

## Remaining gaps, in priority order

Privacy closeout and photo-management development run in parallel per owner direction. P0/P1 native core checks are beta acceptance work; P1 photo organization is wider V1 functionality prioritized now, not a new beta gate. Use synthetic data, isolated profiles, exact commit and package hash, OS/WebView versions and actual results (PASS/FAIL/INCONCLUSIVE/NOT RUN). Do not repeat established tests without a current-candidate or changed-risk reason.

### P0 - Privacy, originals and delivery safety (R09-R11, R18)

- [x] [#142][privacy]: correct [Mac #138][p138] and [Win #140][p140] report wording without repeating measurements. Both merged with bounded wording.
- [ ] [#142][privacy]: attribute WebView2 egress with a static WebView2 control and local NetLog ([#147][p147]), and measure controlled withdrawal and cache clearing ([#148][p148], open). The reused-profile pair with NetLog on both hosts has been run ([#147][p147]) and left the browser sockets inconclusive. **Owner decision, 2026-12-13 ([decision][webview2-decision]):** the owner accepted the remaining uncertainty (WebView2's configuration and update requests, and those unattributed browser sockets, whose service, contents and any app-derived data are unknown) as a [stated limitation][limits-webview2] of the Windows privacy commitment. This is a disposition, not a measured pass. No security disable or silent waiver. Remaining: [#148][p148] (Mac withdrawal and cache clearing).
- [ ] [#149][workflow]: full offline workflow on both platforms (import, preview, filter, export, PDF, backup, restore, relink, CAD) with original hashes, and the Windows close/quit retest with and without a staged restore.
- [ ] [#101][data-issue]: native NTFS/APFS export/source-root safety for merged #104/#107/#109/#110/#118. Verify hashes, read-only, Unicode/long names, collisions, cleanup/cancel/kill, permissions/ACL limits, redirected sources and no original mutation. Preserve accepted local-race limitations and trusted-backup policy unless new material evidence warrants change.
- [ ] Schema 9 native backup/restore/relink and earlier-schema upgrade on Mac/Win: DXF/LandXML, placement, units, layers, flags, missing roots, interrupted restore, old database/WAL and exclusive lock, original hashes, rehash after restore and cross-OS portability. [#123][p123]/[#139][p139] have automated migration evidence, not full native proof. Rerun recovery after membership migration.
- [ ] [Packaging audit][license-audit]: pre-execution build-tool provenance, actual-target applicable notices, EPSG terms/acknowledgement, actual standard-library and installer notices if used. No billable dependencies or overage. No private contact details in Git or silent omission of required notices. [Build procedure][build] and [notices][notices] record remaining obligations.

### P1 - Core beta verification and parallel V1 photo organization (R01-R08, R11-R13, R17)

- [ ] [#143][organization]: implemented in [#146][p146] (membership store), [#151][p151], [#152][p152] and [#157][p157] (UI, filters, search, sort, map-area filter, safe removal). [Windows synthetic-data checks][win143] passed after #162 (partial; see R07, R08 and R11). Remaining: Mac, full membership/backup/restore and frozen export/print coverage, current-candidate acceptance, the unmeasured cases, and the owner's decision on radius and metadata filters beyond R07. Do not repeat the Windows campaign just to refresh this list.
- [ ] Complete local thumbnail markers and bounded multi-photo cluster previews; exact matching counts, coincident selection, wrap deduplication and keyboard equivalents. No uploads.
- [ ] Native Mac arm64/Win x64 package on a frozen candidate: verified build, first launch, reopen and chosen upgrade route. [Real-download results][downloads] show prompts, not notarization/public distribution. Inspect/install/uninstall installers only where used. Owner feedback on running beta, supported platform/provider acceptance.
- [ ] 500 representative fabricated JPEG/PNG files: malformed, duplicate, missing, zero/signed GPS, timestamp/offset, corrupt/oversize, permission/disk-full and cancel/restart. Every outcome/count, position <= 1e-6 degrees, oriented previews, original SHA-256 and no egress. Prior small B2 tests are not the large test.
- [ ] 1,000 plotted photos and 10,000 catalog entries with representative actual image files. Pan/zoom p95 <= 33 ms, warm filter-to-list/count p95 <= 250 ms, cached hover p95 <= 150 ms; record startup, whole-process-tree memory, cold/warm state and media sizes. Old synthetic frame results and filter medians are partial evidence.
- [ ] [#4 oracle][oracle]: exact matching/offscreen/unlocated IDs, project/tag/date/camera/spatial filters, coincident/dateline/world copies, pan/zoom/resize, All/In View and export/print consistency. Keyboard/focus, both themes, reduced motion, 1280x720 and 1000 px width, actual scaling. Verify OSM attribution, cache/denial and blank fallback; no billing-enabled key, prefetch or unapproved calls.

### P2 - CAD verification, eligible imagery and remaining print work (R04, R14-R16)

- [ ] [#102][cad-issue] and [#3][cad-host]: real Civil 3D lines/arcs/spirals and DXF fills/holes (asymmetric clockwise HATCH arc); independent controls, units and reload, original hashes, unsupported recovery, 100k entities + 1k photos. Verify existing LandXML/fills/worldwide catalog before expansion. [#5][crs-followup] remains the controls/missing-grid workstream; retain datum warnings. GeoPackage/other unproven formats require implementation or explicit scope disposition.
- [ ] [#11][imagery] and [provider audit][imagery-audit]: service-specific no-cost/cache/quota/attribution before enabling USGS or regional imagery; local licensed raster alternative. Record unavailable coverage if none qualifies. No global satellite guarantee, unlicensed offline archive or billable fallback.
- [ ] [#103][print-issue]: verify merged current-view PDF on both native OSes: preview, save/replace, collision, cancel/errors, clipping, selected IDs and privacy. Complete custom extent, permitted photo/CAD styling, eligible basemap output and OS print parity where required. [Print limits][print-limits] records fixed styling, no basemap and one-page scope; no unknown reproduction rights.

### P3 - V1 release verification (R01-R18)

- [ ] Final supported-platform matrix, install/upgrade/recovery as applicable, accessibility, native performance and updated help/limits/acceptance evidence on one candidate. Linux remains planned V1 unless explicitly deferred; Intel Mac and optional codecs are separate support decisions. HEIC/WebP/TIFF feasibility is not integrated support.
- [ ] Manual UI lookover of the actual installed app by the owner, on the release candidate, before the release PR. A visual inspection by a person, not screenshots; anything it finds is fixed or given an owner-approved disposition first.
- [ ] Resolve all required behaviors or explicit owner-approved scope dispositions without weakening privacy/zero cost. Required CI, exact-head independent reviews, package provenance, native evidence and owner approval before 1.0.0. No public distribution claim or new purchase.

## Evidence limitations and review

This is a source and historical-evidence inventory. No new application build, Rust/npm execution, native Mac/Win run, egress capture, provider request, CAD/print run or spending audit was performed for this update. #92/#94 have merged but report older tested builds. #138/#140 merged as bounded observations; #147/#148 are open; none is privacy acceptance. #143 reference checks are model tests only. No application or controlling-plan changes. Recheck at the actual candidate; green CI alone is not installed-app approval.

[b4]: https://github.com/raisinbran/Photo-Mapper/issues/13
[base]: https://github.com/raisinbran/Photo-Mapper/commit/9112b8d3b45414d4b0a27ce7532d3ef106b729fa
[versions]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/versioning.md
[db-v9]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src-tauri/src/db.rs
[requirements]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/dev-plan/01-product-requirements.md
[beta-decision]: https://github.com/raisinbran/Photo-Mapper/issues/6#issuecomment-7423119412
[arch-decision]: https://github.com/raisinbran/Photo-Mapper/issues/6#issuecomment-7430683575
[delivery]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/dev-plan/06-delivery-and-acceptance.md
[p12]: https://github.com/raisinbran/Photo-Mapper/pull/12
[p72]: https://github.com/raisinbran/Photo-Mapper/pull/72
[p80]: https://github.com/raisinbran/Photo-Mapper/pull/80
[p18]: https://github.com/raisinbran/Photo-Mapper/pull/18
[import]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/src/import.rs
[import-panel]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/ImportPanel.svelte
[b2m]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b2-macos-results.md
[b2w]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b2-windows-results.md
[p17]: https://github.com/raisinbran/Photo-Mapper/pull/17
[metadata]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/src/metadata.rs
[p19]: https://github.com/raisinbran/Photo-Mapper/pull/19
[geo-tests]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/geo.test.ts
[p24]: https://github.com/raisinbran/Photo-Mapper/pull/24
[p27]: https://github.com/raisinbran/Photo-Mapper/pull/27
[providers]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b3-provider-evidence.md
[p105]: https://github.com/raisinbran/Photo-Mapper/pull/105
[b3m]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b3-macos-results.md
[b3w]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b3-windows-results.md
[imagery]: https://github.com/raisinbran/Photo-Mapper/issues/11#issuecomment-7559205084
[map-view]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/MapView.svelte
[p23]: https://github.com/raisinbran/Photo-Mapper/pull/23
[p20]: https://github.com/raisinbran/Photo-Mapper/pull/20
[p34]: https://github.com/raisinbran/Photo-Mapper/pull/34
[hover-preview]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/HoverPreview.svelte
[point-list]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/PointList.svelte
[p21]: https://github.com/raisinbran/Photo-Mapper/pull/21
[p30]: https://github.com/raisinbran/Photo-Mapper/pull/30
[filters]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src/lib/filters.ts
[filter-tests]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src/lib/filters.test.ts
[app]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src/App.svelte
[organization]: https://github.com/raisinbran/Photo-Mapper/issues/143
[p54]: https://github.com/raisinbran/Photo-Mapper/pull/54
[p55]: https://github.com/raisinbran/Photo-Mapper/pull/55
[p81]: https://github.com/raisinbran/Photo-Mapper/pull/81
[p93]: https://github.com/raisinbran/Photo-Mapper/pull/93
[p95]: https://github.com/raisinbran/Photo-Mapper/pull/95
[p96]: https://github.com/raisinbran/Photo-Mapper/pull/96
[p104]: https://github.com/raisinbran/Photo-Mapper/pull/104
[p110]: https://github.com/raisinbran/Photo-Mapper/pull/110
[p118]: https://github.com/raisinbran/Photo-Mapper/pull/118
[export-limits]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/export-limits.md
[native-mac]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/native-checks-macos-2026-12.md
[native-win]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/native-checks-windows-2026-12.md
[win-data]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/windows-export-backup-restore-trial.md
[config]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src-tauri/tauri.conf.json
[commands]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src-tauri/tests/command_allowlist.rs
[p25]: https://github.com/raisinbran/Photo-Mapper/pull/25
[b4w]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/b4-windows-results.md
[p138]: https://github.com/raisinbran/Photo-Mapper/pull/138
[p140]: https://github.com/raisinbran/Photo-Mapper/pull/140
[privacy]: https://github.com/raisinbran/Photo-Mapper/issues/142
[webview2-decision]: https://github.com/raisinbran/Photo-Mapper/issues/142#issuecomment-7684678094
[limits-webview2]: release-notes-and-limits.md#online-maps-and-privacy
[privacy-base]: https://github.com/raisinbran/Photo-Mapper/commit/ff52c20b6311c6917fd3b16606dd6ae84bf41517
[p147]: https://github.com/raisinbran/Photo-Mapper/pull/147
[p146]: https://github.com/raisinbran/Photo-Mapper/pull/146
[p151]: https://github.com/raisinbran/Photo-Mapper/pull/151
[p152]: https://github.com/raisinbran/Photo-Mapper/pull/152
[p157]: https://github.com/raisinbran/Photo-Mapper/pull/157
[p158]: https://github.com/raisinbran/Photo-Mapper/pull/158
[p161]: https://github.com/raisinbran/Photo-Mapper/pull/161
[win143]: native-checks-143-windows.md
[p148]: https://github.com/raisinbran/Photo-Mapper/pull/148
[workflow]: https://github.com/raisinbran/Photo-Mapper/issues/149
[p16]: https://github.com/raisinbran/Photo-Mapper/pull/16
[p53]: https://github.com/raisinbran/Photo-Mapper/pull/53
[p56]: https://github.com/raisinbran/Photo-Mapper/pull/56
[p57]: https://github.com/raisinbran/Photo-Mapper/pull/57
[p60]: https://github.com/raisinbran/Photo-Mapper/pull/60
[p66]: https://github.com/raisinbran/Photo-Mapper/pull/66
[p67]: https://github.com/raisinbran/Photo-Mapper/pull/67
[p107]: https://github.com/raisinbran/Photo-Mapper/pull/107
[p109]: https://github.com/raisinbran/Photo-Mapper/pull/109
[p115]: https://github.com/raisinbran/Photo-Mapper/pull/115
[p123]: https://github.com/raisinbran/Photo-Mapper/pull/123
[p139]: https://github.com/raisinbran/Photo-Mapper/pull/139
[backup]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/library-backup.md
[relink]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/relink-source-folders.md
[p40]: https://github.com/raisinbran/Photo-Mapper/pull/40
[filter-bench]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/filterBench.test.ts
[theme-tests]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/theme.test.ts
[p36]: https://github.com/raisinbran/Photo-Mapper/pull/36
[p108]: https://github.com/raisinbran/Photo-Mapper/pull/108
[p133]: https://github.com/raisinbran/Photo-Mapper/pull/133
[p134]: https://github.com/raisinbran/Photo-Mapper/pull/134
[p82]: https://github.com/raisinbran/Photo-Mapper/pull/82
[p83]: https://github.com/raisinbran/Photo-Mapper/pull/83
[p88]: https://github.com/raisinbran/Photo-Mapper/pull/88
[p90]: https://github.com/raisinbran/Photo-Mapper/pull/90
[dxf]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src-tauri/src/cad/dxf.rs
[p117]: https://github.com/raisinbran/Photo-Mapper/pull/117
[p122]: https://github.com/raisinbran/Photo-Mapper/pull/122
[p125]: https://github.com/raisinbran/Photo-Mapper/pull/125
[p84]: https://github.com/raisinbran/Photo-Mapper/pull/84
[p98]: https://github.com/raisinbran/Photo-Mapper/pull/98
[p99]: https://github.com/raisinbran/Photo-Mapper/pull/99
[p114]: https://github.com/raisinbran/Photo-Mapper/pull/114
[p120]: https://github.com/raisinbran/Photo-Mapper/pull/120
[p135]: https://github.com/raisinbran/Photo-Mapper/pull/135
[p136]: https://github.com/raisinbran/Photo-Mapper/pull/136
[crs-catalog]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/src-tauri/src/cad/crs_catalog.tsv
[crs-controls]: https://github.com/raisinbran/Photo-Mapper/issues/5#issuecomment-7597234706
[p128]: https://github.com/raisinbran/Photo-Mapper/pull/128
[p132]: https://github.com/raisinbran/Photo-Mapper/pull/132
[print-limits]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/print-limits.md
[p141]: https://github.com/raisinbran/Photo-Mapper/pull/141
[p111]: https://github.com/raisinbran/Photo-Mapper/pull/111
[p2]: https://github.com/raisinbran/Photo-Mapper/pull/2
[inventory]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/b4-dependency-inventory.md
[p79]: https://github.com/raisinbran/Photo-Mapper/pull/79
[notices]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/THIRD_PARTY_NOTICES.md
[license-audit]: https://github.com/raisinbran/Photo-Mapper/issues/13#issuecomment-7597334109
[b1]: https://github.com/raisinbran/Photo-Mapper/issues/9
[b2]: https://github.com/raisinbran/Photo-Mapper/issues/10
[b3]: https://github.com/raisinbran/Photo-Mapper/issues/11
[print-issue]: https://github.com/raisinbran/Photo-Mapper/issues/103
[data-issue]: https://github.com/raisinbran/Photo-Mapper/issues/101
[build]: https://github.com/raisinbran/Photo-Mapper/blob/9112b8d3b45414d4b0a27ce7532d3ef106b729fa/docs/b4-build-procedure.md
[downloads]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b4-real-download-results.md
[oracle]: https://github.com/raisinbran/Photo-Mapper/issues/4#issuecomment-7394426617
[cad-issue]: https://github.com/raisinbran/Photo-Mapper/issues/102
[cad-host]: https://github.com/raisinbran/Photo-Mapper/issues/3
[crs-followup]: https://github.com/raisinbran/Photo-Mapper/issues/5#issuecomment-7559206015
[imagery-audit]: https://github.com/raisinbran/Photo-Mapper/issues/11#issuecomment-7597333169
