# Existing software and architecture

## Existing software

| Candidate | Relevant capabilities | Assessment |
| --- | --- | --- |
| [digiKam](https://docs.digikam.org/en/geolocation_editor/geoeditor_map.html) | Local photo catalog, tags, GPS editing, map thumbnails, zoom-dependent grouping and offline maps; [Windows/macOS/Linux downloads](https://www.digikam.org/download/). | Closest existing application. Trial first with fabricated photos. It may cover much of the requirement without new code; the Scribe-specific workflow and independently enforceable network behavior still need assessment. |
| [QGIS](https://qgis.org/) | General-purpose desktop GIS, spatial filtering and georeferenced layers; investigate its geotagged-photo import workflow. | Useful reference for spatial workflows or an existing GIS deployment, but a heavier interface for photo-first use. Not selected as an application foundation. |
| [Apple Photos](https://support.apple.com/guide/photos/welcome/mac) | Photo-centric map and grouping interaction reference. | Visual/UX reference, not a cross-platform application foundation. |
| [MapLibre GL JS examples](https://maplibre.org/maplibre-gl-js/docs/examples/) | Raster/vector maps, clustering, custom HTML cluster markers and terrain rendering. | Directly relevant implementation building block; it is a renderer, not a provider of licensed basemap imagery. |

Review the licenses of all packages, map assets, and Scribe code before copying, bundling or modifying them. The absence of public distribution does not by itself settle licensing. Prefer implementing Scribe patterns over copying code with unclear reuse rights. Run the digiKam trial before committing to substantial custom implementation; record the actual gaps rather than assuming them.

## Proposed technology

Electron + React + TypeScript offers a consistent Chromium renderer across supported desktop operating systems and is familiar from Scribe. Tauri with Rust and a platform WebView can produce smaller packages, but introduces platform WebView differences and a second main implementation language; it is worth reconsidering only if packaging, memory, or security requirements cannot be met. A native GIS toolkit would impose a separate UI stack. No server or cloud conversion is needed. Use local, bounded, read-only importers for common interchange formats. Prototype free GDAL DXF/GeoPackage drivers and a constrained LandXML reader first; evaluate GDAL/libopencad and other lawfully free readers for optional direct DWG/DGN. Keep the application independent of Autodesk on all platforms; users can export compatible files with existing authoring software. An Autodesk companion is deferred unless the manual export workflow proves insufficient and its scope is approved. Paid SDKs are excluded.

Use SQLite for durable catalog data and indexed queries; benchmark the Node SQLite driver in the Electron runtime before selection. Prefer SQLite R-tree for geographic ranges if supported by the chosen driver, with a tested fallback. Use MapLibre for the map and local overlays. Evaluate a local TypeScript metadata reader against [ExifTool](https://exiftool.org/) on representative files; ExifTool is a possible bundled fallback, with its platform binaries, license and process limits reviewed. Evaluate image decoding and thumbnail generation separately; do not assume that the ability to read metadata implies the ability to decode the image.

## Proposed module boundaries

- apps/desktop: Electron main, preload, renderer, local worker processes and packaging.
- packages/types: shared typed request and response definitions, validation and domain types.
- packages/catalog: SQLite migrations, transactions, search, spatial queries and projects.
- packages/photos: safe metadata extraction, hashing, import/export and thumbnail generation.
- packages/maps: provider capabilities and tile-request policy; renderer-local mapping and clustering.
- packages/cad (proposed): local format/package adapter, model/layer inventory, local coordinate transforms, validated geometry and spatial indexing.
- packages/print (proposed): immutable composition snapshot, provider print eligibility, preview and local output.
- tests/fixtures: deterministic synthetic photographs and local basemap fixtures only.

Start with the smallest runnable shell; split packages only when the separation supports an actual boundary or test. Use strict TypeScript, lockfiles, pinned supported runtimes, clear dependency direction and behavior-focused tests. Keep provider-specific code out of catalog operations.

## Data and process flow

Native file picker -> Electron main validates source paths -> bounded worker reads metadata and generates local thumbnails -> catalog transaction commits a photo record -> renderer receives typed summaries and local media handles -> MapLibre renders GPS overlay.

Online map path is separate: renderer requests a permitted map tile through a restricted adapter -> main checks mode, endpoint, allowed request shape, and provider policy -> authorized map service -> tile response. The service never receives catalog objects or photo image URLs. Offline mode reads local tile archives instead.

CAD/interchange picker -> local read-only importer -> normalized geometry with source provenance and CRS/units -> validated local transformation -> indexed geometry cache -> MapLibre overlay. If the input format is unsupported, show local export instructions (DXF/LandXML/GeoPackage) rather than requiring a host or network converter. Print snapshot -> permitted map resources and local overlays -> local preview -> OS printer or PDF. Neither flow requires uploading a drawing or photo.

The renderer cannot directly access the filesystem, shell, credentials or arbitrary HTTP destinations. Expose narrowly scoped preload operations; validate all arguments and IPC senders. Worker failure must not corrupt the catalog or stall navigation. No hidden backend service is required.

## Key risks and tradeoffs

- Electron packaging and native SQLite/image codec compatibility across OS and CPU types must be proven with installed builds.
- A custom tile adapter may be required for each provider's authentication, cache and attribution rules. Provider support is conditional, not interchangeable by default.
- Full libraries and maps can become large; use bounded workers, lazy previews, indexes, thumbnail cache quotas and pagination rather than loading originals into memory.
- An apparently offline interface is not enough: verify packaged-app network traffic, including background framework and dependency requests.
- If the existing photo manager passes the agreed trial and privacy requirements, reconsider building a separate app before phase 1.

References: [Scribe package setup](https://github.com/raisinbran/scrb/blob/main/package.json), [Electron security guidance](https://www.electronjs.org/docs/latest/tutorial/security/), [MapLibre cluster examples](https://maplibre.org/maplibre-gl-js/docs/examples/display-html-clusters-with-custom-properties/), [SQLite R-tree](https://sqlite.org/rtree.html), [ExifTool](https://exiftool.org/). Sources reviewed 2026-12-02; recheck dependency and provider terms at implementation.

## Revised build-versus-adopt evaluation

CAD overlay and map printing are mandatory. digiKam must demonstrate them before it qualifies as a complete solution; otherwise retain it as a photo UX reference. QGIS is a stronger GIS and print-layout reference and deserves a trial against the complete synthetic workflow. Test its installed GDAL build for supported interchange geometry, fills and exported alignments; direct native format support is a desirable separate compatibility check, not a release requirement. Run the CAD/CRS and print feasibility gates early. See [CAD overlays](08-cad-overlays.md) and [Map printing](09-map-print-and-pdf.md).

Use DXF exported from existing AutoCAD or Civil 3D for ordinary geometry, LandXML for Civil 3D horizontal alignments, and GeoPackage for georeferenced vector data. Autodesk documents export of civil objects as AutoCAD primitives without altering the original drawing; GDAL reads DXF without assuming georeferencing. LandXML preserves alignment lines, curves and spirals and may carry CRS/units, but is not a replacement for full drawing fills/styles. A versioned local geometry cache is sufficient for display and printing. Test geometry fidelity and give explicit warnings about unsupported entities. No native-object editing or CAD engine is needed. See [CAD overlay design](08-cad-overlays.md), [GDAL DXF](https://gdal.org/en/stable/drivers/vector/dxf.html), [Civil 3D LandXML](https://help.autodesk.com/cloudhelp/2026/ENU/Civil3D-UserGuide/files/GUID-4D10ABA5-5EA0-41A8-BB61-C3F446CE7C6B.htm) and [OGC GeoPackage](https://www.ogc.org/standards/geopackage/).

## Cost constraint

R18 is a hard architecture requirement. All dependencies, tooling, deployment resources and data sources must be lawfully available for ongoing internal use at zero additional monetary cost. Existing authorized Autodesk entitlements may be used without incremental fees. Exclude paid SDKs and APIs, subscriptions, trials requiring later purchase, license upgrades, paid signing/build/hosting services and metered overages. A provider must have a verified no-charge limit; otherwise use local maps. Report gaps in required reference geometry or imagery instead of buying a solution; lack of direct proprietary-format decoding alone is not a release blocker when interchange works. Recheck license and cost eligibility before selection and release.

## Initial CAD feasibility evidence (2026-12-03)

The [synthetic trial](10-cad-feasibility-trial.md) demonstrated local GDAL DXF/GeoPackage extraction, ezdxf source style metadata, simple LandXML line/arc/clothoid extraction, legacy DGN line import and PROJ control transformations on Linux x64. DXF had no reader-supplied CRS; explicit registration is necessary. Recommend an importer worker with GDAL plus PROJ for normalized geometry and selective ezdxf source metadata when required, rather than a second full CAD renderer. LandXML needs a bounded custom subset reader; the synthetic prototype is not production code or actual Civil 3D compatibility evidence. Native DWG availability varies by GDAL build; do not select it as a mandatory dependency. Confirm licenses and package footprint before committing to an Electron worker runtime. No host integration, paid library, network service or Windows-only dependency is needed for the demonstrated interchange operations.
