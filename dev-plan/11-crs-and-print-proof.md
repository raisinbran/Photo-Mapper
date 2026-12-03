# CRS investigation and map-print proof — 2026-12-03

Status: **partial Phase 0 pass; independent review required.** The preceding interchange tests and this follow-up provide evidence for a zero-cost read-only overlay and print architecture. No desktop application, real Autodesk export, actual imagery service, physical printer or target-platform package was tested. No purchases or installations were made.

## Environment and reproducibility

Linux x86_64, Python 3.13.5, NumPy 2.3.5, Pillow 12.3.0, ezdxf 1.4.4, pyogrio 0.12.1 (GDAL 3.11.4), pyproj 3.7.2 (PROJ 9.5.1), Rasterio 1.5.0, ReportLab 4.4.9, Shapely 2.1.2, GeoPandas 1.1.2, SciPy 1.17.0, defusedxml 0.7.1, PyMuPDF 1.26.7. All were preinstalled. The inspection and plotting dependencies are exploratory only; in particular, review PyMuPDF's license before any distribution, and do not assume it is a production runtime dependency.

Exact tested script blobs:

- [CRS discovery](feasibility/crs_investigation_trial.py): 607f06ff5245706f8fb2326492965131bdb79ad2.
- [Map print](feasibility/map_print_trial.py): 0ff3859a216fe15601a86ec8c356ca8403b395e6.

Use normal Python with assertions enabled, never optimized mode. Use only new, empty, disposable directories; the runner allocates an independent root for each fixture writer, which refuses nonempty roots and creates a new child. The original five core scripts were rerun after the safety correction. For platform reproduction, use the shared direct-dependency manifest [`tools/feasibility-requirements.txt`](../tools/feasibility-requirements.txt) in an isolated environment when required dependencies are missing; it is not a transitive lockfile or a guarantee that every pinned wheel is available on every platform. Do not install packages into a system Python or run inside a photo library or real drawing folder. No project data may be sent to remote CI or repositories; the plan CI uses only synthetic fixtures.

## Measured CRS results

| Test | Result |
| --- | --- |
| Regional EPSG query and units | 13 survey-foot candidates for a synthetic California zone-3 region, including EPSG:2227; 41 meter candidates for a UK region, including EPSG:27700. Query excludes EPSG:2227 for a separate out-of-area region or the wrong unit. No automatic candidate selection. |
| Published non-origin control | British National Grid easting 577274.99 m, northing 69740.50 m inverse-projected to OSGB36 geographic 0.5 degrees longitude, 50.5 degrees latitude; geodesic residual 0.009904 m against 0.05 m trial tolerance. This is a same-datum inverse projection, NOT an independently validated WGS84 datum transformation. |
| Missing datum resource | Best British National Grid to WGS84 transformation unavailable because the OSTN15 grid was absent; four alternative operations existed in the initial inspection. Prototype reports missing grid and declines automatic placement. Does not demonstrate a successful best-operation transformation or production commit enforcement. PROJ network disabled. |
| Local grid | Four non-axis-aligned synthetic control pairs with exact known uniform scale, rotation and translation; independent fifth control residual 0.000000000 m (rounded). Coincident source points and degenerate target scale rejected. |

The prior EPSG:2227 false-origin check was mathematical only; the new area-of-use query excludes that origin's region. A candidate can produce a valid numeric result outside its area of use. Require explicit area-of-use checks and independent known controls. Candidate counts are database-version-specific; similarity checks use exact synthetic inputs, not noisy surveying observations. A real CRS wizard, robust outlier detection, datum-grid provenance, geospatially accurate best-operation transforms and approximate-registration policy are still to be implemented and tested.

References: [EPSG Guidance Note 7 transverse Mercator example](https://gdal.org/en/stable/proj_list/transverse_mercator.html), [pyproj TransformerGroup](https://pyproj4.github.io/pyproj/stable/api/transformer.html). No grid download performed.

## Measured PDF composition results

The trial created a fabricated 1600 x 1000 RGB GeoTIFF in EPSG:32633 at 0.5 m pixel spacing, a DXF with three layers (alignment polyline, polygon with hole, hidden line), and seven synthetic JPEGs. Six had actual embedded EXIF GPS. Reopening their metadata and transforming the located positions back to the projected grid was within 0.01 m of the synthetic inputs. Source DXF hash unchanged. A date and camera-model filter yielded five matching photo records including one without GPS.

| Output | Matching marker IDs | Result |
| --- | --- | --- |
| Current view (500 x 300 m) | P01, P02, P03 | PASS; 3 markers, 11 total PDF drawing paths |
| Selected print area (800 x 500 m) | P01, P02, P03, P04 | PASS; 4 markers, 13 total PDF drawing paths |

P05 (other camera), P07 (other date) and P06 (no GPS) were absent from both pages; the matching all-photo set still contained P06. P04 was outside current view and correctly appeared in the selected larger extent. Both pages are 1224 x 792 pt (Tabloid landscape). The PDF reader verified expected marker text, page dimensions and vector/raster presence. Separate path inspection confirmed two CAD-colored vector paths per page (hidden CAD layer omitted). Both rendered page images were visually inspected: clipping, polygon hole, marker placement and page layout appeared correct. No real map tile, imagery provider or confidential data was used; the printed raster was explicitly labeled fabricated. No external map-provider entitlement is established. The scale bar describes projected-grid distance, not surveyed ground distance.

This is a static local composition proof, not a MapLibre renderer or shared immutable application snapshot implementation. No marker clustering, live pan/zoom, interactive filters, PDF/preview parity, printer driver, print quality at 300 DPI, large library, licensing gate, instrumented process-network deny or platform packaging was tested. Do not infer production readiness or select ReportLab/PyMuPDF as final dependencies from this trial.

## Physical-computer tasks (independent of application development)

Use only already authorized equipment and software, no additional spend. Do not change host CAD settings, open real project data, upload proprietary files or circumvent software protections. If required tools are absent, report the blocker; free dependencies may be prepared only in an isolated environment under approved installation policy.

### Windows agent: Autodesk export proof and portable reader

1. Use the current planning branch at the review PR's exact head; check the repository standards. Inventory Windows, Python, CAD host and GDAL/PROJ versions.
2. On an existing licensed AutoCAD/Civil 3D installation, create a new synthetic drawing using model-space line, closed polyline, arc, nested block with scale/rotation, solid fill with hole and patterned hatch; add a horizontal alignment with lines, circular curves and a spiral. Record independent known endpoints, radii, extents and units. Export separate ASCII DXF and LandXML using the installed product's documented UI; preserve source hashes. Test actual imports with a local scratch reader and report per-entity evidence, missing styles/metadata, malformed or unsupported content. Do not replace the actual export test with the hand-written XML proof. If possible, include reverse/compound geometry and native point references.
3. Run the safety regressions and five core exploratory scripts on Windows x64; run the optional legacy DGN command separately. For native DWG/DGN, optionally inventory and test verified freely obtainable public/synthetic samples; native support does not block interchange acceptance. Report actual driver names and versions.
4. Report exit codes, test outputs, control residuals, license/package constraints, elapsed time, and blockers. Do not claim installed-app support. Use a new branch and PR for any code changes; no mainline merge.

### macOS agent: portable reader proof

1. Use the same exact planning revision. Inventory OS/CPU, Python, GDAL/PROJ and reader versions; no Autodesk host is required.
2. Run the safety regressions and five core scripts in an isolated environment using new disposable directories; run the optional legacy DGN command separately. Verify native wheel/driver availability, generated source geometry, GPS, PDF page dimensions and visible CAD paths. Render both PDF pages locally and inspect. Estimate actual installed dependency footprint and cold worker startup only if measured; note that this is not a packaged desktop app. Do not install paid tools or change system security.
3. Report evidence, failure logs, measured results and exact commit. If any script cannot run, report the specific dependency/driver or platform blocker.

### Commands (from repository root)

Install/prepare only lawful zero-cost dependencies using an isolated environment. The observed version list is evidence, not a cross-platform lockfile or guarantee that all versions are available on each OS. Existing dependencies are preferable. No downloads or uploads of real drawings or photos.

macOS/Linux:

```sh
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install --only-binary=:all: -r tools/feasibility-requirements.txt
python3 dev-plan/feasibility/test_scratch.py
python3 dev-plan/feasibility/run_trials.py
python3 dev-plan/feasibility/run_trials.py --optional-dgn
```

Windows PowerShell:

```powershell
python -m venv .venv
.venv\Scripts\Activate.ps1
python -m pip install --only-binary=:all: -r tools/feasibility-requirements.txt
python dev-plan/feasibility/test_scratch.py
python dev-plan/feasibility/run_trials.py
python dev-plan/feasibility/run_trials.py --optional-dgn
```

Capture each command's exit status separately. The runner creates and cleans separate scratch roots. An absent optional legacy DGN driver is reported as SKIP, not a failure of core interchange; supported-driver failures are still failures of the optional check.

For a retained local PDF to inspect visually, invoke only the print trial with a fresh empty root. On macOS/Linux:

```sh
export PM_TRIAL_DIR="$(mktemp -d)"
python3 dev-plan/feasibility/map_print_trial.py
```

On Windows PowerShell:

```powershell
$env:PM_TRIAL_DIR = (New-Item -ItemType Directory -Path (Join-Path ([System.IO.Path]::GetTempPath()) ('pm-print-' + [guid]::NewGuid()))).FullName
python dev-plan/feasibility/map_print_trial.py
```

Find map-proof.pdf in the new pm-trial child directory. Delete only the disposable root after inspection. Do not publish map outputs or private metadata.

## Remaining Phase 0 work and review

- Actual Autodesk exports, Windows/macOS trials and dependency packaging/footprint comparison.
- Large drawing/photo workload and indexed query/render benchmarks; interactive MapLibre/thumbnail clustering and synchronized filter proof.
- Real public-domain or already-entitled aerial imagery, reproduction-rights evidence, PDF and physical printing tests.
- Full offline application egress verification, license and cost checks, target-platform trials and independent plan review. PR #2 has established the standalone pre-push controls and protected-main CI requirements; PR #1 still needs an exact-head run of both jobs, including execution of the actual feasibility trials, followed by independent formal review.
- Owner decisions on architecture, library mode, provider choice, optional features and acceptance targets remain pending unless explicitly approved. Do not begin production implementation merely on the basis of these prototypes.

The previous estimate is retained pending actual platform/import performance evidence. No engineering-hour reduction or production delivery claim is made. Report plans and PRs requiring independent review explicitly; formal code review must follow passing checks at the exact head and precede mainline merge.
