# V1 beta acceptance checklist

Tracking: [#13][b4]. Evidence baseline: [802221e5][base] (2026-12-10, after #110, #111, #114 and #115). This is a documentation inventory, not release approval. Rows R08, R11 and R14 and the P2 CAD item were updated after the baseline for schema v8 and LandXML import ([#117][p117], [#122][p122], [#123][p123]); the rest of their evidence is from the baseline.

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
| R07 | Photo list, search/sort and location/date/camera filters shared with map | partly | [#19][p19], [#21][p21], [#30][p30], [filter implementation][filters], [filter tests][filter-tests] implement camera, inclusive camera-calendar date and undated filter; [app][app] shares the filtered set, offers viewport list scope and missing-original toggle. Search, sort, independent rectangle/radius and remaining metadata/project/tag filters absent; viewport list scope is not geographic filtering. | Yes, both: combined real-data filters, counts, keyboard and future search/sort/spatial filtering. |
| R08 | Project/tag CRUD and batch many-to-many assignment without copying originals | missing | [Requirements][requirements]; [schema v8][db-v8] has photos, roots, settings and drawings, not project/tag membership. Flags are not projects/tags. No integrated CRUD or batch membership proof. | Not yet: implement first; then both for persistence, removal and shared filter workflow. Post-beta. |
| R09 | Batch original export, progress, collision handling and truthful results | partly | [#54][p54], [#55][p55], [#81][p81], [#93][p93], [#95][p95], [#96][p96], [#104][p104], [#110][p110]; [Windows trial][win-data] predates latest fixes. Hash-verified copies, explicit Replace and partial-file reporting exist. #110 hashes each original through one open handle before writing and does not write one whose content differs from the record. It does not refuse every redirection: a path redirected to a file with the recorded content passes, and an outside file that matches at the first read and is rewritten before the second read can leave changed bytes in a temporary file until the second check removes them. Both are documented residual risks (`docs/export-limits.md`); no root-confined no-follow open exists. [#101][data-issue] also tracks root trust and replacement metadata/ACL limitations. | Yes, both: NTFS/APFS read-only, Unicode/long names, hash/cancel/kill/cleanup, safe collision and redirected-source cases. Other destinations when available. |
| R10 | No unauthorized runtime network requests or photo disclosure | partly | [CSP and bundle config][config], [command allowlist test][commands], [#25][p25], [#105][p105] restrict OSM requests and fix queued consent/restore; #105 explicitly lacks native process egress and socket-level guarantees after logical admission. [Windows B4][b4w] records unexplained WebView2 443 traffic and a separate port-80 connection seen once during an import run; flag control is inconclusive. Mac snapshots are not proof of no traffic. | Yes, both; Win highest priority: attributable process-tree capture, complete offline workflow and opt-in/out/restore/cache, no private payloads. |
| R11 | Restart durability and no original deletion or modification on library/project removal | partly | [#16][p16]-[#20][p20], [#53][p53], [#56][p56]-[#57][p57], [#60][p60], [#66][p66]-[#67][p67], [#107][p107], [#109][p109], [#115][p115] (a restore clears recorded file stamps so every original is re-hashed). Read-only referenced originals, restart, backup/restore, relink, drawing validation and decode bounds implemented. Earlier Windows overlap observation not fully explained by backend regression; current v8 native round-trip, restored-root trust and absent photo/project removal workflow remain open. [Backup limits][backup] and [relink guide][relink] qualify portability. | Yes, both: old schema upgrade, restart, restore interruption, source hashes, missing/relinked roots and drawings; cross-OS portability and removal when supported. |
| R12 | Comfortable hundreds of photos; 1,000 plotted and 10,000 catalog stress | partly | [B3 Mac][b3m] p95 frame 18 ms; [B3 Win][b3w] 8.7-8.9 ms with synthetic 1k/10k points (target <= 33 ms). [#40][p40] Mac 10k filter-to-list median ~20 ms, map settled ~33-34 ms, not p95; [filter benchmark][filter-bench] is logic only. Real-image import, memory under decode/preview and native warm 10k filter/hover p95 remain unproven. | Yes, both: real-image workload, 500 import, 1k plotted/10k catalog, whole-process-tree memory, p95 filter <= 250 ms and hover <= 150 ms. |
| R13 | Scribe-derived tonal, accessible UI | partly | [#12][p12], [theme contrast tests][theme-tests], [keyboard list][point-list], [#36][p36], [#108][p108]. B3 native checks cover map/list/settings narrow widths and themes, not all screens, keyboard equivalence, reduced motion or current CAD/export dialogs. | Yes, both: 1280x720 and 1000 px wide, real scaling, both themes, keyboard/focus/tooltip/contrast and no overlap. |
| R14 | Read-only CAD/interchange reference geometry with curves/fills/alignments and reported omissions | partly | [#82][p82], [#83][p83], [#88][p88], [#90][p90], [DXF reader][dxf]. ASCII DXF line/polyline/arc/circle/nested blocks with limits/warnings. LandXML 1.x horizontal alignments (lines, circular curves, clothoid spirals) import through [#117][p117], [#122][p122] and [#123][p123] with limits/warnings, a stored format and reader version ([schema v8][db-v8]), and a file's CRS kept only as a hint; tested on synthetic files only. Solid DXF fills (solid HATCH with holes, SOLID/TRACE) are read and shown shaded through [#102][cad-issue] step 4, with unclear boundaries refused and patterns, ellipse and spline edges reported; synthetic files only. GeoPackage not integrated. Native picker, placement and actual Civil 3D export unverified. Direct DWG/DGN desirable, not mandatory if interchange suffices. | Yes, both after further implementation: synthetic source hashes, actual Civil 3D export (Win), unsupported recovery and 100k entities plus 1k photos. Post-beta full coverage. |
| R15 | Multiple drawings, layers/styles, CRS/units resolution and control registration | partly | [#84][p84]-[#88][p88], [#98][p98]-[#99][p99], [#108][p108], [CRS registry][crs], [drawing store][drawings]. Known UTM and California State Plane zones 2-6 (feet; metres for 2, 4, 5, 6) via [#114][p114], region/place confirmation and local control points; NAD83 grid shift absent, limited international/State Plane coverage and styling. [CRS follow-up][crs-followup] records grid/accuracy risk. | Yes, both: current picker/placement, independent held-out coordinates, wrong zone/units/axis/missing grid and reload/layers; target <= 0.5 m where precision permits. Post-beta expansion. |
| R16 | Current/custom extent map print or PDF with preview, page controls, permitted layers | missing | [Print plan][print-plan], [local composition proof][print-proof] and [#103][print-issue] exist, but no integrated print command/UI/composer on baseline. Synthetic PDF proof is not app acceptance or imagery rights. | Not yet: implement first, then both for preview/PDF/OS-print parity and local licensed imagery. Explicitly post-beta. |
| R17 | Right-hand All/In View list, consistent filters/map/clusters/previews/print | partly | [app][app], [#111][p111] (map and framing with placed drawings but no located photo), [geo tests][geo-tests], [#21][p21], [#23][p23], [#36][p36]. All default and remembered scope, north-up unpitched bounds, shared camera/date and missing-original filters, coincident IDs. Full filters and print parity absent; native projection/membership oracle not comprehensively exercised on real photos. | Yes, both: exact IDs including unlocated/offscreen/edges/dateline/wrap, scope independent of filters; print parity later. |
| R18 | Zero incremental spend and lawful no-charge dependencies/services | partly | [#2][p2], [provider evidence][providers], [locked dependency inventory][inventory], [#79][p79]-[#80][p80], [notices][notices]. No paid service is enabled in the documented baseline; OSM is no-charge, not a guaranteed service. Notice set remains partial/redacted, tool provenance incomplete, and account-level expenditure or provider quota behavior has not been independently audited. Do not approve a provider with billing exposure. | Yes, both: package/dependency/installer notice and pre-use provenance; provider refusal/quota tests locally mocked, cost/terms audit separately. |

Summary: 1 done, 15 partly, 2 missing. These are full requirement coverage statuses, not an estimate of beta completion percentage.

## Remaining gaps, in priority order

P0-P1 below are proposed beta acceptance work; P2-P3 preserve wider V1 scope without changing the owner-approved beta sequence. Each test uses synthetic data and an isolated profile, exact commit and package hash, OS/WebView versions and actual result (PASS/FAIL/NOT RUN). Never repeat already established tests without a current-head or changed-risk reason.

### P0 - Privacy, originals and delivery safety (R09-R11, R18)

- [ ] Attribute Windows WebView2 offline traffic (443 and 80 observations in [B4 Win][b4w]); compare minimal WebView baseline and the app with maps off using process-aware DNS/TCP/UDP observations, including import, preview, export, restart and sufficient idle time. Repeat on Mac; snapshots, flags and address ownership alone are insufficient. Verify [#105][p105] opt-out, restore maps off and cache invalidation on native builds; distinguish already admitted requests from queued requests.
- [ ] Complete [#101][data-issue] residual export/source-root safety: [#104][p104], [#107][p107], [#109][p109], [#110][p110] are merged and have automated evidence only. Verify redirect handling against those two documented residual risks (including Windows junctions and macOS, untested), restored-root authorization, hash checks, cleanup/reporting and Replace metadata/ACL behavior. Do not silently overwrite or delete any original. Decide documented residual local-race limitations before acceptance.
- [ ] Confirm native v8 restart/backup/restore/relink and upgrade from earlier schema. Include drawings, placements, flags, layer visibility, missing roots, interrupted restore and exclusive library lock; compare original bytes/hashes and preserved previous database/WAL. Existing [Win trial][win-data] and [#53][p53] are valuable but not current v8 end-to-end proof.
- [ ] Establish pre-execution tool and bundler provenance and licence/notice completeness; the [build procedure][build] says this is open. Verify no billable dependency/provider or overage, no paid signing, no security-policy weakening. [#79][p79]/[#80][p80] resolve notice packaging, not all upstream notice rights or installer obligations.

### P1 - Runnable internal beta and core usability (R01-R07, R12-R13, R17-R18)

- [ ] Native package acceptance on Mac arm64 and Win x64 from one exact head: verified local build or chosen package, actual first launch and clean reopen; existing [real-download results][downloads] show Gatekeeper/SmartScreen warnings with owner-approved launch, not notarization or public distribution. Exercise the chosen installation/upgrade route (installer only if needed for internal beta), isolated synthetic profile, dependencies and data retention. If distributing an installer, verify install/uninstall and its contents. Linux and Intel Mac are separate final/optional platform decisions.
- [ ] 500 representative fabricated JPEG/PNG inputs, including malformed, duplicate, missing, zero/signed GPS and full capture offset/time, corrupt/oversize, denied permission/disk full and cancel/restart cases. Check every outcome/count, independent positions within 1e-6 degrees, correct oriented local previews, original SHA-256 and no egress. Extend outcome reporting or record its deliberate limit; do not claim the 12-file B2 result is the large test.
- [ ] Use 1,000 plotted photo fixtures and 10,000 catalog entries (representative actual image files for decode/preview load). Measure native pan/zoom p95 <= 33 ms, warm filter-to-updated-list/counts p95 <= 250 ms, cached hover p95 <= 150 ms and cold startup/whole app+WebView memory. Record real image sizes, cold/warm state and any failures; old synthetic B3 frame results and filter medians do not satisfy every metric.
- [ ] Actual map/list membership using [#4 fixture oracle][oracle] adapted to implemented inclusive camera-calendar date semantics (do not reinterpret unknown offsets as UTC). Verify matching/offscreen/unlocated IDs, coincident and dateline/world-copy counts, pan/zoom/resize and filter changes. Complete anchored thumbnail and multi-image cluster behavior or obtain explicit owner scope disposition. Verify click/keyboard equivalent, focus, both themes, 1280x720 and 1000 px width, and actual display scaling across the core screens.
- [ ] Verify OSM display attribution, cache/denial and blank fallback on target packages. Resolve [#11 imagery eligibility][imagery] before any aerial layer enablement; if no service qualifies, record unavailable layers and preserve the local-only/blank fallback under phase 5. No billing-enabled keys, prefetch or unapproved tile calls. Collect owner feedback on the running beta and explicit platform/provider acceptance.

### P2 - Wider V1 product work (R04-R09, R11, R14-R15, R17)

- [ ] Implement remaining photo search/sort, explicit geographic and metadata filters, project/tag batch membership, safe removal and user-selected library portability where required; verify shared map/list/cluster behavior, restart and export. Do not substitute flags for projects or imply a catalog backup includes original files.
- [ ] Complete [#102][cad-issue] interchange coverage (LandXML alignment import done in [#117][p117], [#122][p122], [#123][p123]; solid DXF fills and holes read and shown in step 4, checked on synthetic files only); actual Civil 3D export proof [#3][cad-host], source hash and independent geometry controls. Extend CRS coverage under [#5][crs-followup], including State Plane and non-North-American systems, units/datum and missing-grid handling. Test 100,000 primitive-equivalent entities plus 1,000 photos; report limits instead of misleading partial geometry. Direct native formats not a strict gate if compatible export suffices.
- [ ] Verify licensed local raster or eligible regional imagery when available; no global satellite guarantee. Research/fixture evidence is not source licensing or native adapter proof.

### P3 - Printing and additional release verification (R01, R16-R18)

- [ ] Implement [#103][print-issue], then verify preview/PDF/native printer for current and custom extent, filtered offscreen matches, CAD visibility/fills, clipping, scale, paper sizes, attribution and eligible local aerial output; deny unknown print rights. Test missing resources, cancel/failure and privacy.
- [ ] Finish full release platform matrix, complete current-head native/upgrade/recovery/accessibility and documentation evidence; confirm supported codecs and optional features only after explicit scope decisions. HEIC/WebP/TIFF exploratory results are not Rust support. Owner acceptance required; no new purchases.

## Evidence limitations and review

This is a source and historical-evidence inventory. No application build, Rust/npm execution, native Mac/Win run, new egress capture, provider request, CAD/print run or spending audit was performed for this documentation task. Only merged PRs at the named baseline count as implementation; the unmerged native reports #92/#94 are context, not acceptance of later fixes. No code or controlling-plan changes. Recheck the matrix against the actual candidate head before QA; a merge or green CI alone is not installed-app approval.

[b4]: https://github.com/raisinbran/Photo-Mapper/issues/13
[base]: https://github.com/raisinbran/Photo-Mapper/commit/802221e5d6234ebf326e02239eada6ba343f48db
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
[filters]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/filters.ts
[filter-tests]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/filters.test.ts
[app]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/App.svelte
[db-v8]: https://github.com/raisinbran/Photo-Mapper/blob/519ac0fe44c3c519bcaf4b1d35f1a8c3e75d6b83/src-tauri/src/db.rs
[p54]: https://github.com/raisinbran/Photo-Mapper/pull/54
[p55]: https://github.com/raisinbran/Photo-Mapper/pull/55
[p81]: https://github.com/raisinbran/Photo-Mapper/pull/81
[p93]: https://github.com/raisinbran/Photo-Mapper/pull/93
[p95]: https://github.com/raisinbran/Photo-Mapper/pull/95
[p96]: https://github.com/raisinbran/Photo-Mapper/pull/96
[p104]: https://github.com/raisinbran/Photo-Mapper/pull/104
[win-data]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/windows-export-backup-restore-trial.md
[p110]: https://github.com/raisinbran/Photo-Mapper/pull/110
[p111]: https://github.com/raisinbran/Photo-Mapper/pull/111
[p114]: https://github.com/raisinbran/Photo-Mapper/pull/114
[p115]: https://github.com/raisinbran/Photo-Mapper/pull/115
[p117]: https://github.com/raisinbran/Photo-Mapper/pull/117
[p122]: https://github.com/raisinbran/Photo-Mapper/pull/122
[p123]: https://github.com/raisinbran/Photo-Mapper/pull/123
[data-issue]: https://github.com/raisinbran/Photo-Mapper/issues/101
[config]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/tauri.conf.json
[commands]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/tests/command_allowlist.rs
[p25]: https://github.com/raisinbran/Photo-Mapper/pull/25
[b4w]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b4-windows-results.md
[p16]: https://github.com/raisinbran/Photo-Mapper/pull/16
[p53]: https://github.com/raisinbran/Photo-Mapper/pull/53
[p56]: https://github.com/raisinbran/Photo-Mapper/pull/56
[p57]: https://github.com/raisinbran/Photo-Mapper/pull/57
[p60]: https://github.com/raisinbran/Photo-Mapper/pull/60
[p66]: https://github.com/raisinbran/Photo-Mapper/pull/66
[p67]: https://github.com/raisinbran/Photo-Mapper/pull/67
[p107]: https://github.com/raisinbran/Photo-Mapper/pull/107
[p109]: https://github.com/raisinbran/Photo-Mapper/pull/109
[backup]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/library-backup.md
[relink]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/relink-source-folders.md
[p40]: https://github.com/raisinbran/Photo-Mapper/pull/40
[filter-bench]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/filterBench.test.ts
[theme-tests]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src/lib/theme.test.ts
[p36]: https://github.com/raisinbran/Photo-Mapper/pull/36
[p108]: https://github.com/raisinbran/Photo-Mapper/pull/108
[p82]: https://github.com/raisinbran/Photo-Mapper/pull/82
[p83]: https://github.com/raisinbran/Photo-Mapper/pull/83
[p88]: https://github.com/raisinbran/Photo-Mapper/pull/88
[p90]: https://github.com/raisinbran/Photo-Mapper/pull/90
[dxf]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/src/cad/dxf.rs
[landxml]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/dev-plan/feasibility/landxml_trial.py
[p84]: https://github.com/raisinbran/Photo-Mapper/pull/84
[p98]: https://github.com/raisinbran/Photo-Mapper/pull/98
[p99]: https://github.com/raisinbran/Photo-Mapper/pull/99
[crs]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/src/cad/crs.rs
[drawings]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/src-tauri/src/drawing_store.rs
[crs-followup]: https://github.com/raisinbran/Photo-Mapper/issues/5#issuecomment-7559206015
[print-plan]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/dev-plan/09-map-print-and-pdf.md
[print-proof]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/dev-plan/11-crs-and-print-proof.md
[print-issue]: https://github.com/raisinbran/Photo-Mapper/issues/103
[p2]: https://github.com/raisinbran/Photo-Mapper/pull/2
[inventory]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b4-dependency-inventory.md
[p79]: https://github.com/raisinbran/Photo-Mapper/pull/79
[notices]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/THIRD_PARTY_NOTICES.md
[build]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b4-build-procedure.md
[downloads]: https://github.com/raisinbran/Photo-Mapper/blob/cd2b808d712dbdce05ad739f526ea33fcd975442/docs/b4-real-download-results.md
[oracle]: https://github.com/raisinbran/Photo-Mapper/issues/4#issuecomment-7394426617
[cad-issue]: https://github.com/raisinbran/Photo-Mapper/issues/102
[cad-host]: https://github.com/raisinbran/Photo-Mapper/issues/3
