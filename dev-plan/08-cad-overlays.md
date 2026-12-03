# CAD drawing overlays

Status: required feature. Reader, version matrix and fidelity thresholds remain subject to feasibility testing and approval. Zero additional expenditure is mandatory; paid standalone SDKs are excluded.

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

The owner identifies AutoCAD and Civil 3D as the primary authoring products; prioritize their DWG and native alignment objects. Confirm actual file versions and required entity types. DGN remains in scope; do not equate Autodesk's basic DGN conversion with native OpenRoads alignment support. Proposed initial candidates are recent DWG and DGN V8, with legacy versions evaluated if needed. Flattened linework or exploded objects are a useful explicitly chosen fallback, not evidence that native alignments work. Report unsupported/proxy objects, partial failures and approximations by count; a missing required entity fails acceptance. Handle block/cell transforms and units. Load only local, explicitly approved external references; list missing or remote references without fetching them.

## Coordinate systems and registration

1. Inventory available embedded CRS, datum, units, bounds, origin and transformation metadata. Never assume a coordinate system from magnitude alone.
2. Confirm or select EPSG identifier or WKT, units (meters, international feet or US survey feet as applicable), axes and datum/epoch. Preserve source coordinates and CRS. Apply unit conversion only once.
3. For a local/project grid, allow user-provided control points to register the drawing. Proposed initial transform is 2D translation, rotation and uniform scale (similarity); use at least two noncoincident controls to solve and independent check points to validate. Consider affine registration separately if justified. Report residuals, transform, control count and confidence. Allow preview, correction, reset and undo. Map-picked controls may be approximate, not surveyed.
4. Use local PROJ transformation to WGS84 longitude/latitude for display; explicitly specify axis order and verify the chosen operation. Disable network grids and provide authorized local grid resources. Missing grids/invalid CRS must prevent plotting, not trigger silent fallback. Retain double-precision coordinates and source-to-display provenance.
5. Validate independent known points and plausible bounds; show geographic preview. Unknown or unresolved drawings remain unplotted. Separate mathematical transform accuracy from GPS, aerial imagery and survey/control accuracy. Do not imply accurate elevation from 2D overlay.

Synthetic fixtures should include US State Plane in survey feet (multiple datum/zone candidates), northern and southern hemisphere UTM, a non-North-American national grid and a rotated local grid, with independent expected points. Catch axis swaps, incorrect/double-converted units, wrong origin, missing grids and false default CRS.

## Local reader options

| Option | Assessment |
| --- | --- |
| Installed AutoCAD/Civil 3D companion (preferred feasibility path) | User-invoked local C#/.NET command on an already licensed compatible host; native Autodesk object APIs and Civil 3D alignment access. Host is Windows for Civil 3D; no automatic install/launch or license purchase approved. Standard DGN can be converted through DGNIMPORT with documented limitations. |
| Autodesk RealDWG | Separately licensed standalone native DWG/DXF read/write SDK; does not establish DGN or native Civil 3D object support. Published $8,000/year for up to 10,000 end users; excluded under R18. |
| GDAL CAD/libopencad and legacy DGN | Open-source option for selected basic DWG geometry and old DGN versions. Not sufficient evidence of modern DGN or custom alignment support. |
| GDAL with ODA DWG and DGNv8 drivers | Broader access with licensed build; GDAL does not automatically preserve CRS, all fills/patterns, complex styles or native civil objects. |
| ODA Drawings SDK and Civil SDK | Candidate for native format and Civil 3D object access. ODA advertises OpenRoads support/development; actual DGN native alignment capabilities must be proven with required versions. Excluded as a paid SDK under R18. Retained for historical comparison only. |
| Local export from existing CAD authoring software | Explicit fallback to flattened linework, DXF or georeferenced GIS interchange if approved. Additional user work and potential metadata loss; not a substitute for direct native import. |

Phase 0 must use generated or authorized nonconfidential drawings containing actual native custom objects. Compare geometry and styles, omissions, CRS availability, runtime egress, processing speed, memory, license/internal-use rights and installed packaging across target platforms. Do not select a dependency on marketing claims or a successful basic DWG conversion. If no suitable local reader supports required entities, record the blocker and seek a specific compatibility/scope decision or a lawful zero-cost alternative before implementation; no budget exception is contemplated.

## Rendering, persistence and security

Use a bounded local native helper/worker, no network, constrained file access and validated messages. Never execute drawing macros/scripts or untrusted embedded objects. No remote converter, automatic remote xref loading, hidden diagnostics or unapproved runtime license calls. Validate numeric ranges, topology, geometry complexity and worker results; isolate crashes. Cache geometry by drawing fingerprint, model, registration and reader version; preserve source entity IDs and provenance. Use a spatial index and viewport-based simplification/tiling for large drawings; retain full geometry for high-resolution print and validation. Do not mount a DOM node per entity. Overlays remain in place across basemap switches and photo filtering. Drawing files, controls, transforms and derived geometry are confidential local data.

## Acceptance and research

Verify known geometry/control points, native entity coverage, curve/fill fidelity, layer toggles, original hashes, missing/unresolved CRS, partial failures, persistence/relink, map switching, printing and no CAD/CRS egress. Proposed synthetic transform residual <= 0.5 m where fixtures and grids allow, not a real-world survey claim. Benchmark a proposed 100,000 primitive-equivalent CAD features plus 1,000 photos.

- [GDAL CAD](https://gdal.org/en/stable/drivers/vector/cad.html), [DWG](https://gdal.org/en/stable/drivers/vector/dwg.html), [legacy DGN](https://gdal.org/en/stable/drivers/vector/dgn.html), [DGN V8](https://gdal.org/en/stable/drivers/vector/dgnv8.html), [ODA build requirements](https://gdal.org/en/stable/drivers/vector/oda.html).
- [ODA Civil SDK](https://www.opendesign.com/products/civil).
- [PROJ network configuration](https://proj.org/en/stable/usage/environmentvars.html) and [local resources](https://proj.org/en/stable/resource_files.html).

Research reviewed 2026-12-02; no installed SDK, companion plug-in or real-file tests have been performed.

## Preferred installed-host extraction path

Autodesk [ObjectARX SDK](https://aps.autodesk.com/developer/overview/objectarx-autocad-sdk) is available at no charge for host-based development. [RealDWG](https://aps.autodesk.com/developer/overview/realdwg-api) is separately licensed for standalone hosts; an AutoCAD subscription is not a standalone SDK license. The [Civil 3D 2026 system requirements](https://help.autodesk.com/view/CIV3D/2026/ENU/?caas=caas%2Fsfdcarticles%2Fsfdcarticles%2FSystem-requirements-for-Autodesk-Civil-3D-2026.html) specify Windows x64. Verify the installed product, version-specific API/runtime, internal-use entitlement, plug-in signing and authorized deployment before development. Use only documented public APIs. Never distribute Autodesk DLLs as our standalone reader, relax SECURELOAD/TRUSTEDPATHS, automatically use another license seat or change the user's active document or host settings.

Start with a user-invoked command on a read-only source/scratch copy with explicit selected models/entities and local output. Native CAD APIs extract vertices, bulges, fill boundaries, attributes, block transforms, drawing settings and stable source handles; Civil 3D APIs extract alignment geometry and stations, including curves, spirals and station equations where supported. Civil 3D's [LandXML export](https://help.autodesk.com/cloudhelp/2026/ENU/Civil3D-UserGuide/files/GUID-4D10ABA5-5EA0-41A8-BB61-C3F446CE7C6B.htm) provides an early no-custom-plug-in alignment trial, not complete ordinary CAD geometry/fill coverage. [Drawing settings](https://help.autodesk.com/cloudhelp/2026/ENU/Civil3D-API/files/html/ac98c598-df08-3d2e-2898-b9081c889712.htm) expose zone and transformation settings; distinguish WCS/grid/ground and apply any transformation exactly once. [DGNIMPORT](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT/files/GUID-3F4F7D09-E6A7-444F-B9C3-CA6A6E466DB1.htm) translates V7/V8 standard geometry and levels with approximations; validate DGN fills and custom alignment objects separately, retaining the native DGN requirement.

Write a versioned local portable package (proposed manifest plus GeoPackage or structured local geometry files) containing drawing/source hash, format/host version, native CRS/units or unresolved status, raw source coordinates, layer/entity IDs, styles, alignments and omission report. Preserve precision and provenance; do not put projected meter/foot coordinates into WGS84 GeoJSON. Validate package schema, limits, paths and hashes before local import. The viewer reuses the package on Windows/macOS/Linux without Autodesk installed. Where an authorized compatible reader is available, direct source-file import can invoke the approved local flow with explicit user action; first prove the manual command and package. On computers without the required reader, offer package import and explain the limitation, pending owner approval; do not claim universal standalone DWG/DGN import. No remote converter, no app-managed host license calls. Assess Autodesk's independently configured host egress as a separate prerequisite; confidential extraction must meet the required policy or remain disabled.

### Historical SDK cost comparison (2026-12-02; paid options excluded by R18)

| SDK | Published USD price and scope |
| --- | --- |
| ODA Commercial core DWG/DGN | $3,000 first year / $2,250 renewal; limited distribution, no Civil extensions. |
| ODA Sustaining + Civil for DWG | $7,500 first year / $4,500 renewal for membership, plus $10,000/year Civil for DWG: $17,500 / $14,500. |
| ODA Civil for DGN | Listed at $33,333; requires Civil for DWG plus eligible membership. Confirm quote, native OpenRoads support and actual terms. |
| ODA Non-Commercial | $375 first year / $150 renewal, two-year in-house R&D limit, no Civil extensions. Do not presume ongoing internal production qualifies. |
| RealDWG | $8,000/year for up to 10,000 end users; DWG/DXF API, additional custom-object and OS support unverified. |
| Existing host command | ObjectARX SDK no charge; existing licensed host required, subject to permitted use. Development, signing, packaging and host maintenance still cost effort. |

Sources: [ODA membership](https://www.opendesign.com/oda-membership), [ODA pricing](https://www.opendesign.com/pricing), [R&D pricing](https://www.opendesign.com/pricing/individual), [Civil SDK](https://www.opendesign.com/products/civil), [RealDWG pricing](https://www.techsoft3d.com/oem/realdwg/). Paid proprietary SDKs are excluded from implementation, not deferred purchases.

## Unknown coordinate-system investigation

Coordinate metadata may be absent or wrong. A local wizard should show drawing extents, representative easting/northing, unit hints, Civil 3D Units and Zone and grid-to-ground settings, and any supplied project notes or CRS. Ask the user for approximate region (optionally use selected photo bounds locally) and known controls; search local PROJ/EPSG database area-of-use, datum, projection and units. Rank candidates by evidence and transformed bounds plausibility, including legacy US State Plane NAD27/NAD83 realizations, international foot versus US survey foot, UTM in both hemispheres, national grids, other datums and custom WKT2 definitions. Never default to a North American datum or treat WGS84 as the source simply because photo GPS uses it. Allow manual search and explicit source CRS overrides without modifying drawings.

Show candidate overlays on a permitted local basemap or blank grid, competing CRS names/authority codes, units, datum, expected transformation accuracy, missing-grid warnings and available control residuals. No automatic geographic fit is evidence of correctness; multiple systems may fit visually. Require confirmation against independent control/evidence; unresolved status remains unplotted. If an approximate visual registration is deliberately accepted, label it approximate and retain residual/control provenance; never label it surveyed. Persist confirmed per-project CRS/registration as a suggested preset for subsequent imports, not a silent assumption for every new drawing. Do not query external geocoders, coordinate APIs or maps based on candidate locations without explicit online-map authorization. [PROJ CRS database and area-of-use API](https://proj.org/en/stable/development/reference/datatypes.html), [PROJ CRS FAQ](https://proj.org/en/stable/faq.html), [Civil 3D Units and Zone](https://help.autodesk.com/cloudhelp/2024/ENU/Civil3D-UserGuide/files/GUID-6EB81465-9560-4550-B7E6-13756CE66BCB.htm).

## Zero-expenditure reader selection

Prioritize a local user-invoked extraction command using existing authorized AutoCAD/Civil 3D seats and freely available ObjectARX/.NET development tools, with no new seats, upgrades or redistribution fees. Free/open-source readers may supplement the host for standard geometry if lawful for ongoing internal use and verified against required formats. Paid RealDWG/ODA commercial and Civil options are excluded. Do not use an R&D/evaluation license for production outside its terms or depend on a time-limited trial. Native DGN alignment fidelity remains unproven; if no qualifying free route exists, report the limitation and seek a scope decision rather than buying a reader. A portable converted geometry package does not by itself prove direct DWG/DGN import.
