# Read-only CAD and drawing overlays

Status: required map overlay capability, clarified by the owner on 2026-12-02. Direct DWG/DGN import is desirable, not a release prerequisite if commonly used interchange formats meet the geometry requirement. Zero additional expenditure (R18/D13) is mandatory.

Owner update (2026-12-25): LibreDWG is to be trialled and then added for DWG import in V1 (decision D15 in [decisions](07-decisions-for-approval.md)). This supersedes the "not a release prerequisite" line above for DWG only.

## Scope

Photo Mapper is a geographic reference viewer, not a CAD editor. Read a supported local file, display its existing two-dimensional geometry over the map, and include it in permitted print/PDF output. Do not create, edit, snap, dimension, regenerate, design or save CAD entities; do not implement a CAD drafting engine or require native Civil 3D/OpenRoads object semantics. Display-only visibility, opacity, color and weight overrides and local geographic registration do not modify the input drawing.

Associate multiple drawings with projects; show them simultaneously above the basemap and below photo markers. Provide per-drawing, model and layer/level visibility where available. Show source format/version, CRS, units, warnings and registration status. Preserve original files, source precision, cached geometry and provenance; retain association and display settings across restart. A user who changes the original can explicitly reload it; keep the last good overlay on failed refresh with a stale warning. This is not a survey certification or vertical-design tool.

## Import format priorities

| Format | Priority and initial scope |
| --- | --- |
| ASCII DXF | First proposed drawing import. Publicly documented CAD interchange format of Autodesk origin; not itself open-source software. Use free GDAL DXF driver or a verified free alternative. Lines, polylines, arcs, closed shapes, blocks and supported fills. GDAL treats DXF as lacking georeferencing; request/confirm CRS separately. |
| LandXML | First proposed alignment import. Civil 3D exports alignment lines, curves, spirals, units and available CRS information; render horizontal geometry, not editable civil objects. Retain source data where practical; station/offset analysis is optional F16. |
| GeoPackage (.gpkg) | Proposed initial open OGC standard for portable spatial vector layers with CRS metadata and attributes; use GDAL. Particularly useful for local QGIS conversion and georeferenced data. |
| DWG | Desirable direct import for supported versions and standard geometry using a verified no-cost reader (e.g. GDAL CAD/libopencad). Do not claim all DWG versions, fills or custom objects work; offer DXF/LandXML conversion if not. |
| DGN | Desirable direct import for tested versions. GDAL's built-in DGN driver reads pre-V8 DGN; its DGN V8 driver needs ODA. Modern DGN can be converted locally in existing compatible CAD software to a supported interchange file. Never report legacy-driver support as V8 support. |
| GeoJSON, KML | Secondary useful geographic vector import candidates; optional F17 beyond initial format set. Respect their coordinate conventions and reject remote links. |

Initial proposed set is DXF, LandXML and GeoPackage, subject to the free reader/packaging proof. Native DWG/DGN support is a convenience improvement and can be added independently without changing the map or catalog. Paid RealDWG, ODA Drawings/Civil SDKs, paid API converters and time-limited or production-ineligible trial licenses are excluded. Earlier SDK cost research is retained in repository history, not part of the implementation path.

## Expected visible geometry

| Entity | Display behavior |
| --- | --- |
| Line and polyline | Preserve endpoints, vertices, closed status, curves/bulges and layer identity when available. |
| Closed shape, solid fill and hatch | Preserve boundary, holes and solid fill. Hatch pattern fidelity where reader supports it; report simplification or unsupported patterns rather than silently omitting them. |
| Arc, circle, spline and complex curve | Approximate with deterministic segments at a documented ground-space tolerance; avoid visibly distorted geometry. |
| Alignment | Render existing horizontal line/curve/spiral geometry. Exported/flattened linework or LandXML is acceptable; native alignment objects, station equations, vertical profiles and stationing computation are not needed to display a drawing. |
| Models/layers/levels | Preserve available model-space and design-model layer identity, colors, line weights and fills. Paper-space sheets excluded unless deliberately georeferenced. |

Report unsupported/proxy entities, malformed geometry, omitted references and approximations. Test required visible geometry using the selected interchange formats; a native-format parsing limitation alone is not a release blocker when the supported conversion reproduces the needed display. Do not silently claim complete fidelity. Apply block/cell transforms and units exactly once; load only explicitly approved local references. Never automatically retrieve remote external references.

## Local conversion workflow (no companion required)

Ordinary AutoCAD drawings: use an existing authorized installation to save/export a separate ASCII DXF. For Civil 3D drawings, use its Export to AutoCAD/DXF workflow to export civil objects as ordinary graphical primitives, or export selected alignments to LandXML. The source drawing is unchanged by the export. Where DGN cannot be read directly, use an existing authorized CAD tool to convert it to supported DXF or geospatial data, then verify layer/fill/curve fidelity; DGN custom objects and external references can be lost in conversion. For spatial files, use free QGIS/GDAL locally to prepare a GeoPackage and confirm CRS.

The initial viewer must work without AutoCAD/Civil 3D installed; conversion can be a user-performed preparation step on an existing licensed machine. No automatic host launch, required Windows-only companion, proprietary native-object decoder, or runtime CAD license. A custom user-invoked Autodesk exporter is deferred unless testing demonstrates manual exports are inadequate, and then requires separate scope approval, existing entitlement, documented APIs, host egress validation and zero additional cost. Never alter source files or host security settings, ship proprietary host DLLs, or use remote conversion.

## Coordinate systems and registration

1. Inspect source CRS/datum, units, model bounds, origin, transformation metadata and accompanying local user-supplied notes. DXF and many native drawing files do not provide usable CRS through the reader. LandXML/GeoPackage metadata may be incomplete or wrong; distinguish source, grid and ground coordinates and original versus exported units.
2. Provide local CRS investigation: display representative coordinates/extents and unit hints; let the user specify approximate geographic region or use selected photo bounds locally. Search PROJ/EPSG area of use, datum, projection and units. Suggest plausible State Plane zones (NAD27/NAD83 realizations and other applicable systems), UTM in both hemispheres, international national grids, custom WKT and local project grids. Never hardcode a North American datum, infer CRS solely from coordinate magnitude, or assume WGS84 because photos use it.
3. Let users preview candidates on an eligible basemap/blank grid, compare authority code, datum, units, expected transformation accuracy and independent control residuals. Require confirmation; a plausible fit is not proof. Choose EPSG/WKT and units explicitly (meters, international feet, US survey feet where applicable), axes, datum/epoch and source transformation where needed.
4. Local grid: allow control-point registration with a proposed 2D similarity transform (translation, rotation, uniform scale); at least two noncoincident controls to solve, plus independent checks. Report residuals, control count and confidence; reset/undo. Map-picked controls may be approximate. Do not silently rubber-sheet or assume a ground-to-grid correction. An affine transform can be evaluated separately if needed.
5. Transform locally via PROJ to WGS84 longitude/latitude for map display. Explicit axis order; double-precision source coordinates; disable network grid fetching, require authorized local grid resources and correct transformation. Unknown or unresolved drawings remain unplotted; label explicitly confirmed approximate placements as approximate. Save a confirmed project CRS/registration as a suggested preset, not a silent assumption for subsequent imports. Distinguish geographic transformation accuracy from imagery and GPS accuracy.

Do not send candidate CRS, source coordinates or control data to external services. Any online map browsing remains subject to the existing explicit map authorization and egress policy. Synthetic fixtures include US State Plane feet with multiple candidate zones, north/south UTM, a non-North-American national grid and a rotated local grid. Catch wrong units, axis order, double conversion, incorrect origin and missing grids.

## Local importer and rendering design

Use a constrained local worker, free readers and PROJ; benchmark actual packaged dependency support before choosing. Validate input file type/size, numeric values, geometry complexity, polygon topology and source references; bound CPU/memory/time. LandXML parsing must disable external entities, DTD/network fetching and executable content; enforce schema/element and size limits and handle declared coordinate ordering (Autodesk LandXML uses northing/easting/elevation). GeoPackage reads are local and read-only with untrusted extensions disabled. No macros/scripts, embedded code, remote xrefs, hidden diagnostics or CAD licensing calls. Validate returned geometry/IPC and isolate failures.

Cache source-derived geometry keyed by file fingerprint, model/layer, transform and reader version. Preserve source coordinates and available source IDs; index bounds and simplify for viewport performance, retaining full derived geometry for print/accuracy checks. Do not mount one DOM element per feature. Render local vector overlays independently from photo filters; layer toggles and map-provider changes preserve registration. All source drawings, derived geometry, control points and caches remain confidential. Output PDFs use the same visible geometry and layers; never print unsupported content as if present.

## Phase 0 proof and acceptance

Test generated nonconfidential ASCII DXF containing lines, polylines, arcs, solid/hatch fills, nested block transforms and layers; Civil 3D-exported LandXML with horizontal alignment lines/curves/spirals; and a georeferenced GeoPackage. Compare displayed geometry to independent expected points and source shape; verify original hashes, CRS discovery/registration, layer controls, print composition, restart, partial failure and unsupported-format recovery. Separately inventory actual no-cost direct DWG/DGN reader version and entity coverage; do not hold the core overlay feature for complete native-format coverage. Verify installed imports on Windows/macOS/Linux with no Autodesk dependency, no unauthorized traffic and no expenditure. Proposed synthetic registration residual <= 0.5 m where independent controls/precision permit, not a claim of real-world survey accuracy. Benchmark a proposed 100,000 primitive-equivalent features and 1,000 photos; revisit targets and phase 4A estimate after proof.

## Primary references (reviewed 2026-12-02)

- [GDAL DXF](https://gdal.org/en/stable/drivers/vector/dxf.html), [CAD DWG/libopencad](https://gdal.org/en/stable/drivers/vector/cad.html), [legacy DGN](https://gdal.org/en/stable/drivers/vector/dgn.html), [ODA build requirements](https://gdal.org/en/stable/drivers/vector/oda.html).
- [Civil 3D DXF export](https://help.autodesk.com/cloudhelp/2023/ENU/Civil3D-UserGuide/files/GUID-8EC415A4-EF8E-4FDA-A54C-AA6E67CBC788.htm), [supported LandXML elements](https://help.autodesk.com/cloudhelp/2026/ENU/Civil3D-UserGuide/files/GUID-4D10ABA5-5EA0-41A8-BB61-C3F446CE7C6B.htm), [Civil 3D drawing compatibility](https://help.autodesk.com/cloudhelp/2025/ENG/Civil3D-UserGuide/files/GUID-FA18FB87-C55B-4E1B-BA56-C4CD879C958B.htm).
- [OGC GeoPackage](https://www.ogc.org/standards/geopackage/), [PROJ CRS FAQ](https://proj.org/en/stable/faq.html), [PROJ network configuration](https://proj.org/en/stable/usage/environmentvars.html).

Initial synthetic file imports were completed on Linux x64 on 2026-12-03: DXF/GeoPackage extraction, limited LandXML alignment prototype, legacy DGN line import and four CRS projection-origin checks plus a local-grid check passed. Actual Autodesk-exported files, modern DGN and DWG files, target-platform packaging, full display and large-drawing benchmark remain untested. See [CAD feasibility trial](10-cad-feasibility-trial.md) for measured results, exact scripts and outstanding work.

## Follow-up coordinate-system evidence

The [CRS discovery trial](11-crs-and-print-proof.md) demonstrated local regional/unit filtering, ambiguity, an independently published non-origin British National Grid inverse projection, missing best-operation datum-grid detection and a non-axis-aligned multi-control similarity fit. A projection may return mathematically valid points outside the CRS area of use. Require explicit area-of-use checks, candidate evidence and independent confirmation; do not accept a lesser datum operation silently when the required grid is missing. No actual WGS84 high-accuracy British datum transformation was completed, and no interactive wizard is implemented.
