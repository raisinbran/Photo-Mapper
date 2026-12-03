# CAD import feasibility trial — 2026-12-03

Status: **partial pass for phase 0**. Synthetic read-only interchange feasibility demonstrated on Linux x64 at zero additional expenditure. No production implementation, packaged desktop viewer or full CAD acceptance gate is complete.

## Scope and environment

Generated all drawings locally; no confidential or real project files were used. Ran on Linux x86_64 with preinstalled Python 3.13, pyogrio 0.12.1 (bundled GDAL 3.11.4), Fiona 1.10.1 (GDAL 3.9.2), ezdxf 1.4.4, Shapely 2.1.2, pyproj 3.7.2 (PROJ 9.5.1), SciPy 1.17.0, defusedxml 0.7.1. System GDAL 3.10.3 is a separate build. No purchases or installations. Ran the three scripts again in a clean temporary directory; all exited successfully. PROJ network access was explicitly disabled during coordinate checks. This was not an instrumented packaged-app egress test.

## Measured results

| Trial | Result | Evidence and limits |
| --- | --- | --- |
| ASCII DXF R2013 | PASS, geometry | Generated 8 model-space entities and a paper-space line. GDAL returned 9 features and flagged paper space. Verified 20 m straight line, closed rectangle, semicircular bulge and 90-degree arc, hatch polygons with 300 square-meter area and one hole each, solid geometry (observed 100 square-meter area), nested rotation/scaling and original hash. Maximum midpoint radial chord errors were 0.006092 m and 0.005830 m against a 0.05 m test tolerance. |
| DXF display style | PARTIAL | GDAL pyogrio interface provided layer, paper-space, linetype, handle and geometry but not full hatch style or lineweight. ezdxf read units, solid flag, ANSI31 pattern, boundary paths, source color and weight. Actual patterned fill rendering and style propagation not tested. Closed polylines came back as closed lines, not automatically filled polygons. DXF reader supplied no CRS. |
| GeoPackage | PASS | Created and read two layers with EPSG:32633, a line and a 300 square-meter polygon with a hole. CRS and geometry matched, source hash unchanged. |
| LandXML prototype | PASS, limited | Hand-authored synthetic XML (not an Autodesk-generated export): two alignments with lines, a 10 m radius 90-degree arc and one 20 m clothoid starting on a known tangent. Circular arc length 15.707166 m; midpoint residual 0.001523 m. Clothoid integrated with 0.05 m steps and checked against independently evaluated Fresnel endpoint; error 0.00000521 m. Correct northing/easting mapping, metric units and declared EPSG read. DTD/external-entity test rejected; original hash unchanged. No general parser, schema validation, point references, reverse/compound curves, other spiral types or malformed geometry coverage demonstrated. |
| Legacy DGN | PASS, basic | GDAL-generated legacy DGN with one line read back with expected endpoints within 0.001 drawing units. No assigned CRS. Not a real MicroStation export or V8 file test. |
| Native DWG | BLOCKED, optional | Bundled GDAL did not register CAD/DWG drivers; system GDAL registered CAD/libopencad. A public GDAL R2000 test-file fetch failed DNS resolution. No actual DWG opened. Do not mistake driver presence for compatibility. |
| DGN V8 | NOT RUN, optional | No DGNv8 driver registered in either tested build; ODA-dependent path excluded by cost rule. Use a local compatible export where needed. |

## Coordinate-system proof

Test inputs were independently specified projection false-origin coordinates; the output was compared to known geographic projection origins, not to round-trip values. Used always-XY and disabled ballpark transformations and PROJ network. Residuals below were rounded to six decimal places by the test. These trivial controlled points establish axis/unit plumbing for the tested cases, not datum accuracy across regions.

| CRS | Synthetic input | Expected longitude, latitude | Residual (m) |
| --- | --- | --- | ---: |
| EPSG:2227, NAD83 California zone 3 US survey feet | 6561666.667, 1640416.667 | -120.5, 36.5 | 0.000000 |
| EPSG:32633, UTM 33N | 500000, 0 | 15, 0 | 0.000000 |
| EPSG:32733, UTM 33S | 500000, 10000000 | 15, 0 | 0.000000 |
| EPSG:3035, ETRS89 Europe LAEA | 4321000, 3210000 | 10, 52 | 0.000000 |

A separate synthetic 2D similarity check (90-degree rotation, 2x scale, translation; solved with two collinear-in-one-axis controls and independently checked with an off-axis point) returned 0 m residual. The trial does not validate a general least-squares solver, automatic CRS identification, accurate local registration with surveyed control, missing-grid behavior or other transformations. Retain the proposed 0.5 m synthetic-control threshold only for controlled test cases with suitable accuracy.

## Reproduce

The following exact exploratory scripts match the Git blob hashes of the rerun local scripts. They generate and overwrite only fixed synthetic fixture names in the supplied scratch directory. **Always use a new empty disposable directory. Do not point them at a photo library or drawing directory.** They are intentionally small trial harnesses, not production-ready readers, general regression tests or a commitment to a Python runtime in the desktop app. Use normal Python without optimization so asserts run.

- [DXF trial](feasibility/dxf_trial.py) — blob fea6c96f1621d308cc0cf76fcafd6e05363323bf.
- [Spatial/legacy DGN trial](feasibility/spatial_trial.py) — blob 910be4f19a3c955834d2b0fea1bd5ced48e50267.
- [LandXML trial](feasibility/landxml_trial.py) — blob 8688bf5a149ab244ebaf4143bb3a6f700f71ca2f.

From the repository root on a system with the tested free dependencies installed:

```sh
export CAD_TRIAL_DIR="$(mktemp -d)"
export PROJ_NETWORK=OFF
python3 dev-plan/feasibility/dxf_trial.py
python3 dev-plan/feasibility/spatial_trial.py
python3 dev-plan/feasibility/landxml_trial.py
```

Record actual installed driver versions/capabilities and output for each OS. On Windows, set CAD_TRIAL_DIR to a newly created empty temporary directory using PowerShell and run the same Python scripts. Remove only the newly created scratch directory after verifying results. Do not install anything that incurs cost. Do not upload any real CAD or photo data.

## Recommendation and remaining work

Retain DXF, LandXML and GeoPackage as the initial format proposal. Use a single local normalized vector geometry path, with GDAL/PROJ and selective source style metadata via ezdxf or an equivalent free library. Do not draw CAD entities or require a CAD engine or Autodesk companion. Do not yet select a Python vs compiled-worker implementation: measure package footprint, dependencies, runtime startup, licensing and target-platform installation first.

Next actions, in order:

1. On an existing licensed AutoCAD/Civil 3D Windows installation, generate a disposable drawing with nested block, closed boundary, fill, linework, curve and native alignment; export ASCII DXF and LandXML. No original project files. Compare the extracted geometry to independent known dimensions/controls. Check LandXML point references, direction, rotation, compound and reverse curves and supported spiral variants. Never silently flatten unsupported geometry.
2. Rerun the synthetic trials on Windows x64 and macOS arm64, and assess an isolated local worker with no Autodesk installed. Verify dependency licensing, packaging, startup and no unauthorized network activity. Compare a compact free native GDAL/PROJ helper with the Python prototype before committing to a runtime. Actual installed-app tests remain mandatory.
3. Optionally test the system GDAL CAD reader on a verified freely redistributable public sample (e.g. the [GDAL v3.10.3 CAD test directory](https://github.com/OSGeo/gdal/tree/v3.10.3/autotest/ogr/data/cad)). Test native DWG versions and supported geometry independently; do not block the core interchange path. Keep DGN V8 conversion instructions unless a lawful no-cost reader is verified.
4. Exercise a non-origin control and independently verified datum transform, non-axis-aligned multi-control registration, unit mistakes, ambiguous candidates and missing grids; prototype the local CRS investigation wizard.
5. Benchmark a large synthetic drawing and photo set, and demonstrate local map display, layer toggles, printable local aerial imagery and PDF composition. Complete the remaining phase 0 privacy and cost gates. Re-estimate delivery effort after the actual evidence.

No formal independent review or full PDE private-term scan was completed in this trial. No claim of production readiness, full phase 0 completion, real Autodesk format fidelity, no egress, survey accuracy or all-platform support.

References: [GDAL DXF](https://gdal.org/en/stable/drivers/vector/dxf.html), [GDAL CAD](https://gdal.org/en/stable/drivers/vector/cad.html), [ezdxf hatch](https://ezdxf.readthedocs.io/en/stable/dxfentities/hatch.html), [Autodesk LandXML supported data](https://help.autodesk.com/cloudhelp/2026/ENU/Civil3D-UserGuide/files/GUID-4D10ABA5-5EA0-41A8-BB61-C3F446CE7C6B.htm), [LandXML coordinate ordering](https://help.autodesk.com/cloudhelp/2024/ENG/Civil3D-UserGuide/files/GUID-4D10ABA5-5EA0-41A8-BB61-C3F446CE7C6B.htm).

## Follow-up evidence

See [CRS and map-print proof](11-crs-and-print-proof.md) for the subsequent regional candidate, non-origin inverse projection, missing-grid, multi-control registration and synthetic local composition tests. The previously tested EPSG:2227 mathematical origin is outside that CRS's designated area of use, as the follow-up query demonstrates. Do not confuse a valid inverse projection with area-of-use applicability. Actual exports, cross-platform packages and real imagery still need testing.
