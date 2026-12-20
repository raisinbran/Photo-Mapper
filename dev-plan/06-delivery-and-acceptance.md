# Delivery and acceptance plan

## Process

This plan remains pre-implementation. The repository now contains design documents, synthetic feasibility trials and repository publication controls, but no application implementation is approved. Do not start implementation until the relevant product decisions are approved. Each phase has a scoped implementation proposal and one or more small PRs, automated checks on the exact head, independent review after checks pass, and merge approval: the owner's, or the owner's standing delegation of 2026-12-07 recorded in `AGENTS.md` (exact-head independent APPROVED plus green CI). Use stacked PRs when a large feature must land atomically. Prefer approximately 500-700 changed lines per review where practical; split work by behavior, not arbitrary file counts. Keep release acceptance separate from code review. Do not claim installed-app verification from source or CI alone.

Use the [development standards](https://github.com/henrico813/personal-dev-env/tree/main) and [behavior-focused testing guide](https://github.com/henrico813/personal-dev-env/blob/main/ai/skills/behavior-focused-testing/SKILL.md); the specialized PR-writing workflow is not required. No private addresses, attribution trailers, secrets, local paths or confidential fixtures may enter a commit, branch or PR text.

Repository publication controls are implemented in [repository-controls.md](../docs/repository-controls.md) and merged into `main` by PR #2. Install the reviewed pre-push hook in each local publishing checkout with `python3 tools/install_privacy_hook.py`. Its standalone default scans every newly reachable commit across all pushed refs, including identities, messages, paths and complete text blobs; it rejects private email addresses, attribution trailers, selected credential patterns and uninspectable content. Optional owner-provided private terms and topic patterns add checks; if optional configuration is explicitly supplied but incomplete, unreadable or invalid, the hook fails closed. Diagnostics do not print matched values. `privacy-baseline` and `feasibility` are the required exact-head CI jobs on protected `main`. The supported publication path is local Git through the installed hook; ref-changing API or UI publication is prohibited until an equivalent trusted gateway exists. Do not use `--no-verify`, bypass the hook, or push a moving branch name in place of the inspected commit. These controls do not prove that every developer machine has installed the hook or that the application has passed product acceptance.

## Phases and gates

| Phase | Deliverable | Exit gate | Rough engineering hours |
| --- | --- | --- | ---: |
| 0 | Trial existing software and CAD/CRS/print feasibility; establish repository controls and fixtures | Test free DXF/LandXML and GeoPackage import, exported Civil 3D geometry and international CRS; sample free DWG/DGN readers separately; prove printable aerial source or report gap; validate privacy scanner | 16-32 |
| 1 | Secure desktop shell, Scribe-style theme/components, SQLite schema, library selection, basic packages | Open and reopen empty library, no unauthorized requests, verified build on target platforms | 20-36 |
| 2 | Bulk local import, metadata, thumbnails, catalog and project membership | 500 mixed synthetic images; GPS accuracy; duplicate, invalid, missing file, cancellation and restart tests | 28-48 |
| 3 | Offline/local maps, marker clustering, immediate preview, synchronized selection and project display | Filtered counts correct, co-located photos reachable, offline traffic zero, map responsive at load | 30-50 |
| 4 | Shared filters, right-hand list with two scopes, Photos list, batch export and portable library | Correct matching/in-view counts, verified export hashes, interrupted import/export recovery, moved library | 32-60 |
| 4A | Read-only CAD/interchange overlay, CAD layer styling and CRS identification/registration | Required reference geometry imported and accurately displayed from tested interchange files; source unchanged; unresolved drawings not plotted; omissions visible. Direct native DWG/DGN coverage recorded separately | 48-96 |
| 4B | Map print/PDF layout, current/custom extent and local photo/CAD composition; prioritize printable aerial/satellite basemap | Preview, PDF and OS print agree on extent, layers, filters and attribution | 20-36 |
| 5 | Eligible online adapters and layer picker, or documented local-only release | For each enabled service: no-cost/no-overage internal-use eligibility, attribution, layer tests, no-billing quota exhaustion and egress allowlist. If none qualifies, record the unavailable coverage, verify the local/blank map and layer controls without online traffic, and pass the gate without enabling a billable service. | 20-40 |
| 6 | Cross-platform packaging, accessibility, performance, privacy and release acceptance | Installed package passes gates with synthetic data, clean install/upgrade and offline checks plus online checks only for eligible enabled providers | 20-36 |

Previous planning range: 234-434 engineering hours, excluding owner review wait and optional features. Retain as a conservative placeholder, not a measured estimate or spending authorization. The initial Linux synthetic interchange trial passed (see [trial report](10-cad-feasibility-trial.md)); real Autodesk export samples, packaged Windows/macOS import and performance remain unverified. Re-estimate phase 4A after these follow-up tests. Zero monetary expenditure remains mandatory.

## Proposed measurable acceptance targets

Use a disclosed reference PC and laptop on each supported OS; capture exact build ID, library size, media size and cold/warm state. Metrics below are initial targets, not measured results; record actual times and p95 where possible.

| Test | Acceptance target |
| --- | --- |
| Import | 500 mixed representative synthetic files; each input gets a truthful outcome, original bytes unchanged, cancellation/restart consistent. Benchmark throughput; no fixed import SLA until codec/storage trial. |
| Coordinate correctness | Known east/west, north/south, zero, invalid and missing GPS cases; plotted numeric position within 1e-6 degrees of normalized source coordinates, allowing visual projection/pixel rounding. |
| Filters and clusters | Matching IDs and counts agree with expected fixture results; antimeridian bounds, coincident points, world wrap, date offsets and missing metadata included. |
| Right-hand list | All photos includes matching offscreen/unlocated items; In current view equals matching located anchors in viewport. Pan/zoom/resize, cluster edges and filter changes do not retain stale photos/counts. |
| CAD import and CRS | Synthetic DXF fixtures with lines, polylines, fills and curves; exported LandXML alignment and GeoPackage vectors; check geometry against independent controls, layer attributes, original hashes, missing/incorrect CRS, axis order, feet/meters, exported grid-to-ground transform, ambiguous candidates and international grids. Test unsupported DWG/DGN recovery and record native-reader version/coverage separately. Verify no unauthorized egress and local import across Windows/macOS/Linux. Proposed synthetic residual <= 0.5 m where precision/grids permit; no survey-accuracy claim. |
| CAD render | Layer toggles, polygon holes and curves; stress proposed 100,000 primitive-equivalent entities plus 1,000 photos; measure memory and responsiveness. |
| Print/PDF | Current/custom extent, page sizes/orientation, photo filters, CAD visibility, clipping, scale, attribution, provider denial and cancel/error handling; inspect rendered PDFs and OS print on each supported platform. High-priority trial: local licensed/public-domain aerial imagery with CAD and markers, including a print/PDF at A3 or Tabloid where allowed; record effective imagery resolution and rights. |
| Responsive map | 1,000 plotted photos; aim p95 frame interval <= 33 ms while panning/zooming on reference hardware after map initialization. 10,000 catalog stress test; no freeze or crash. |
| Filter response | Warm indexed 10,000-photo catalog, p95 <= 250 ms from filter submission to updated list/counts, measured independently of online tile loading. |
| Hover | Cached preview p95 <= 150 ms from pointer enter to display; no intentional delay; uncached preview shows thumbnail immediately and upgrades asynchronously. |
| Import/export reliability | Corrupt files, missing originals, duplicate paths, disk full, denied permission, cancel and forced termination; no source mutation, no silently lost completed items or corrupt final exports. |
| Export | Byte-for-byte matching hashes for all successful original copies; no unapproved overwrite. |
| Offline privacy | Zero application-initiated outbound requests during first launch, import, browsing, filter, preview, export and restart, with local archive or blank map. |
| Online privacy | If an eligible provider is enabled, allow only its documented essential requests; no photo pixels, filenames, EXIF, projects, hashes or hidden network destinations. Viewport disclosure explicitly acknowledged. If no provider qualifies, test denial of online requests and document the local-only limitation. |
| Recovery and migration | Backup/restored or moved library opens with same item counts, associations and content hashes; missing roots reported, relink tested; no concurrent unsafe writer. |
| Accessibility and UI | Keyboard navigation including map/list equivalence, AA contrast, theme-matched immediate tips, reduced motion, no control overlap at 1280x720/1000px width. |
| Installed app | Windows x64, macOS arm64, Linux x64 proposed initial targets. Validate additional architectures before claiming support. Fresh install and update with real packaged binaries, no developer-only assumptions. |

## Automation and testing

Set up lint, formatting, typecheck, unit tests, integration tests with real SQLite and filesystem temp directories, local mocked tile service, Electron end-to-end tests, platform package builds, automated privacy checks and dependency review. Test observable behavior at the narrowest credible boundary. No real photos, CAD drawings, derived geometry, private map prints or provider keys in CI. Native drivers, decoders and worker IPC need installed integration tests. Live provider tests with synthetic data and approved credentials must be separate from default CI, and must never upload private files. Network-deny tests should cover unexpected domains, redirects, remote style resources and offline fallback. Record which checks use mocks and which exercise real packaged behavior.

## Release and handoff

Prepare offline/online disclosure, storage/portability instructions, user guide, license notices, build instructions and rollback/recovery guide. Internal installation may need signing or platform permissions; do not instruct users to disable protections as a distribution shortcut. Release only when all mandatory acceptance gates have evidence, the owner has looked over the actual installed app's UI by hand (a visual inspection, not screenshots) on the release candidate, and the owner approves the supported platform/provider list. Log open issues and decisions, exact verification results, and next steps in the repository. No automatic update service or crash uploads.

## Mandatory expenditure gate

Before each phase, inventory dependencies, data, providers, signing, packaging, CI and deployment resources. Verify lawful ongoing internal use, no new monetary cost and no possibility of overage or automatic trial conversion. Use only existing authorized hardware and entitlements or free tooling. No new seat, upgrade, SDK purchase, paid build/hosting/signing service or contractor. Test exhausted quota and fallback without billable calls. Record evidence in phase acceptance; block noncompliant dependencies. If the CAD or imagery feasibility gate fails, report the specific limitation and consider a lawful free alternative or explicit scope decision; never procure a paid solution.

### Phase 0 CAD subgate: partial pass (2026-12-03)

Synthetic interchange, regional CRS discovery, controlled registration and local map/PDF composition passed on Linux. Actual Civil 3D-exported LandXML/DXF, packaged worker on target platforms, optional native DWG file check, interactive CRS wizard, large drawing benchmark, real printable aerial imagery and physical printing remain open. See [follow-up proof](11-crs-and-print-proof.md). Exact exploratory scripts are archived under `dev-plan/feasibility/`, not an application implementation or production test suite. The overall phase 0 gate is not passed. See the [test evidence and next tasks](10-cad-feasibility-trial.md).

### Independent review gate

Owner instruction (2026-12-03): explicitly report every plan or PR requiring independent review. Do not interpret a successful exploratory trial as approval of the overall product plan or permission to begin implementation. Record exact-head automated checks and independent formal review before merging any implementation PR. PR #1 contains exploratory scripts; review its scope and evidence independently. Its final integrated head still needs both required CI jobs and independent formal review before PR #1 can be considered ready for merge. The standalone pre-push gate, protected `main`, optional-configuration behavior and API publication restriction are established by PR #2; they do not authorize product implementation or merge PR #1.
