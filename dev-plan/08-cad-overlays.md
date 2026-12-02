# CAD drawing overlays

Status: required feature. Reader, version matrix, SDK budget and fidelity thresholds remain subject to feasibility testing and approval.

## Behavior

Import DWG and DGN files locally, without altering originals. Associate multiple drawings with projects; show them simultaneously over a basemap and beneath photo markers. Provide per-drawing, model and CAD layer/DGN level visibility; source colors, line weights and fill where supported; overrides for color, weight and opacity. Show source, version, CRS, units and warnings. Persist registrations, styles and associations across restarts. This is a 2D geographic viewer, not a CAD editor or survey product.

| Entity | Expected result |
| --- | --- |
| Lines and polylines | Preserve vertices, endpoints, closed flags, bulges/curves and layer attributes. |
| Shapes, solids and fills | Render polygon boundaries, holes and solid fills. |
| Hatches/patterns | Preserve supported patterns and boundaries; explicitly report approximations or omissions. Confirm required hatch fidelity with the owner. |
| Arcs, circles, splines and complex curves | Preserve source parameters when practical, tessellate to a declared ground-space tolerance. |
| Native alignment objects | Read horizontal geometry, including straight, circular and transition/spiral segments as applicable, from supported Civil 3D DWG and Bentley OpenRoads DGN custom objects. Preserve IDs, direction and recoverable station metadata. |
| Models and layers | DWG model space, DGN design models, layer/level attributes; select models explicitly. Paper-space/sheet models are excluded unless deliberately georeferenced. |

Confirm source authoring products, actual file versions and required entity types. Proposed initial candidates are recent DWG and DGN V8, with legacy versions evaluated if needed. Flattened linework or exploded objects are a useful explicitly chosen fallback, not evidence that native alignments work. Report unsupported/proxy objects, partial failures and approximations by count; a missing required entity fails acceptance. Handle block/cell transforms and units. Load only local, explicitly approved external references; list missing or remote references without fetching them.

## Coordinate systems and registration

1. Inventory available embedded CRS, datum, units, bounds, origin and transformation metadata. Never assume a coordinate system from magnitude alone.
2. Confirm or select EPSG identifier or WKT, units (meters, international feet or US survey feet as applicable), axes and datum/epoch. Preserve source coordinates and CRS. Apply unit conversion only once.
3. For a local/project grid, allow user-provided control points to register the drawing. Proposed initial transform is 2D translation, rotation and uniform scale (similarity); use at least two noncoincident controls to solve and independent check points to validate. Consider affine registration separately if justified. Report residuals, transform, control count and confidence. Allow preview, correction, reset and undo. Map-picked controls may be approximate, not surveyed.
4. Use local PROJ transformation to WGS84 longitude/latitude for display; explicitly specify axis order and verify the chosen operation. Disable network grids and provide authorized local grid resources. Missing grids/invalid CRS must prevent plotting, not trigger silent fallback. Retain double-precision coordinates and source-to-display provenance.
5. Validate independent known points and plausible bounds; show geographic preview. Unknown or unresolved drawings remain unplotted. Separate mathematical transform accuracy from GPS, aerial imagery and survey/control accuracy. Do not imply accurate elevation from 2D overlay.

Synthetic fixtures should include State Plane in survey feet, UTM in meters and a rotated local grid, with independent expected points. Catch axis swaps, incorrect/double-converted units, wrong origin, missing grids and false default CRS.

## Local reader options

| Option | Assessment |
| --- | --- |
| GDAL CAD/libopencad and legacy DGN | Open-source option for selected basic DWG geometry and old DGN versions. Not sufficient evidence of modern DGN or custom alignment support. |
| GDAL with ODA DWG and DGNv8 drivers | Broader access with licensed build; GDAL does not automatically preserve CRS, all fills/patterns, complex styles or native civil objects. |
| ODA Drawings SDK and Civil SDK | Candidate for native format and Civil 3D object access. ODA advertises OpenRoads support/development; actual DGN native alignment capabilities must be proven with required versions. Assess license and annual SDK costs, offline runtime and supported OS/CPU. No purchase approved. |
| Local export from existing CAD authoring software | Explicit fallback to flattened linework, DXF or georeferenced GIS interchange if approved. Additional user work and potential metadata loss; not a substitute for direct native import. |

Phase 0 must use generated or authorized nonconfidential drawings containing actual native custom objects. Compare geometry and styles, omissions, CRS availability, runtime egress, processing speed, memory, license/internal-use rights and installed packaging across target platforms. Do not select a dependency on marketing claims or a successful basic DWG conversion. If no suitable local reader supports required entities, record the blocker and seek a specific compatibility or budget decision before implementation.

## Rendering, persistence and security

Use a bounded local native helper/worker, no network, constrained file access and validated messages. Never execute drawing macros/scripts or untrusted embedded objects. No remote converter, automatic remote xref loading, hidden diagnostics or unapproved runtime license calls. Validate numeric ranges, topology, geometry complexity and worker results; isolate crashes. Cache geometry by drawing fingerprint, model, registration and reader version; preserve source entity IDs and provenance. Use a spatial index and viewport-based simplification/tiling for large drawings; retain full geometry for high-resolution print and validation. Do not mount a DOM node per entity. Overlays remain in place across basemap switches and photo filtering. Drawing files, controls, transforms and derived geometry are confidential local data.

## Acceptance and research

Verify known geometry/control points, native entity coverage, curve/fill fidelity, layer toggles, original hashes, missing/unresolved CRS, partial failures, persistence/relink, map switching, printing and no CAD/CRS egress. Proposed synthetic transform residual <= 0.5 m where fixtures and grids allow, not a real-world survey claim. Benchmark a proposed 100,000 primitive-equivalent CAD features plus 1,000 photos.

- [GDAL CAD](https://gdal.org/en/stable/drivers/vector/cad.html), [DWG](https://gdal.org/en/stable/drivers/vector/dwg.html), [legacy DGN](https://gdal.org/en/stable/drivers/vector/dgn.html), [DGN V8](https://gdal.org/en/stable/drivers/vector/dgnv8.html), [ODA build requirements](https://gdal.org/en/stable/drivers/vector/oda.html).
- [ODA Civil SDK](https://www.opendesign.com/products/civil).
- [PROJ network configuration](https://proj.org/en/stable/usage/environmentvars.html) and [local resources](https://proj.org/en/stable/resource_files.html).

Research reviewed 2026-12-02; no installed SDK or real-file tests have been performed.
