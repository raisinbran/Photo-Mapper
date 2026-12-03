# Decisions for approval

The items below are recommendations. No optional scope is approved by inclusion in the plan. Record the owner's choice and date before implementation. The required baseline in the product requirements remains unchanged.

## Architecture and scope decisions

| ID | Decision | Recommendation | Reason / consequence |
| --- | --- | --- | --- |
| D01 | Build new vs adopt existing software | Trial digiKam and QGIS against full photo, native CAD and print scope; build a focused app if meaningful gaps remain. | Avoid unnecessary development; compare map clustering, previews, filtering, export, project workflow and actual egress behavior. |
| D02 | Technology | Electron/React/TypeScript, SQLite, MapLibre. | Reuses Scribe patterns and common desktop renderer; test package size, memory and native codec compatibility. |
| D03 | Storage | Referenced originals by default; optional managed copy. | Avoid storage duplication while allowing a self-contained collection. Confirm whether both modes are needed in initial release. |
| D04 | Online/offline policy | Default offline; user explicitly enables online maps per library. | Viewed tile areas can disclose sensitive geographic interests even without photo uploads. Local map packs or blank map always remain available. |
| D05 | Providers | Local OSM-derived street maps and eligible free terrain/imagery first. Online adapters only with verified ongoing internal use and no incremental cost or overages. | Paid subscriptions, APIs and billing-enabled usage are excluded unless the existing entitlement verifiably cannot incur charges. |
| D06 | Platforms | Windows x64 and macOS arm64 first, Linux x64 in the same release gate if resources permit. | User wants OS-neutral design and portability; each needs packaging and installed verification. Confirm whether Intel Mac, Windows arm64 or Linux arm64 are also needed. |
| D07 | Initial format support | JPEG/PNG, HEIC/HEIF if local decode is proven; evaluate TIFF and WebP. | Phone photos are common; avoid claiming RAW or HEIC coverage before codec tests. |
| D08 | Performance targets | 1,000-photo working set, 10,000 stress target. | Provides headroom beyond several hundred. Targets are proposed pending benchmark and hardware definition. |
| D09 | Native CAD reader and versions | Owner clarified primary sources: AutoCAD and Civil 3D; prefer a user-invoked local companion on a licensed installed host. Test native Civil 3D objects and standard DGN V7/V8; preserve the DGN alignment requirement and report unsupported native DGN objects separately. | Paid standalone SDKs are excluded. Confirm host versions, applicable terms, supported platforms, DGN fidelity and acceptance of portable-package import when a host is unavailable. Direct import remains the goal. |
| D10 | Drawing coordinate systems | Owner clarified that coordinates are often unknown, frequently State Plane, and projects may be international. Prioritize a local CRS investigation wizard, with region-filtered candidates, explicit units and control-point registration. | Never hardcode a North American datum; do not commit unverified placement. Confirm accuracy needs and datum/epoch evidence during import. |
| D11 | Print sources | Satellite printing is a major plus. Prioritize freely obtainable public-domain/open-license or already available imagery with confirmed reproduction rights. | Printed map/PDF remains required; printable imagery is a high-priority V1 target, not an exception to R18. Confirm coverage, PDF/distribution rights and paper sizes. Paid imagery plans excluded. |
| D12 | Right-hand list | All photos default (proposed), remember last scope; shared filters in both modes. | The two modes and right-hand placement are required. |
| D13 | Expenditure (DECIDED 2026-12-02) | Zero additional monetary expenditure. Use existing authorized entitlements only if no incremental fees arise; otherwise genuinely free resources. | Hard requirement, not an open budget decision. No paid SDKs, subscriptions, upgrades, purchases, billable APIs, paid services or overages. |

## Suggested features not yet approved

| ID | Priority | Feature | Recommendation and boundary |
| --- | --- | --- | --- |
| F01 | High | Folder and recursive import, drag/drop | Approve; large collections are easier to ingest. Preview count and skip symlinks by default. |
| F02 | High | Duplicate detection and bulk relinking | Approve the proposed hash/relink safety baseline; optional UI for duplicate groups and finding moved folders. |
| F03 | High | Manual location assignment/correction for unlocated photos | Approve app-local override only, with original GPS retained and undo; do not rewrite EXIF. |
| F04 | High | Batch export with GPS/metadata removal option | Approve as an explicit separate copy/export mode; validate stripped metadata including XMP and embedded previews, preserve original bytes in library. |
| F05 | High | Captions, notes and custom tags | Approve short local captions/notes and batch tag editing. Useful for documentation without touching originals. |
| F06 | High | Project backup/restore or self-contained project package | Approve a local package with manifest, selected originals and checksums; encryption and sharing policy separate. Exclude credentials and restricted map tiles. |
| F07 | Medium | Export spatial index | Optional CSV and GeoJSON/KML with file IDs, coordinates and metadata, explicit sensitivity warning and no provider content. Useful in GIS and reporting. |
| F08 | Medium | Map drawing and saved locations | Optional local polygon selection, named areas, saved filter presets and revisit locations. No external geocoder. |
| F09 | Medium | Timeline and photo comparison | Optional date slider and side-by-side pictures for revisiting locations over time. |
| F10 | Medium | Library-level encryption | Consider if OS/full-disk encryption is insufficient, especially portable media. Requires threat model, key recovery and encrypted cache/export strategy; no misleading lock icon. |
| F11 | Medium | Local offline map pack management | Optional approved download/update process separate from browsing; user chooses broad region rather than sending a photo-derived extent. |
| F12 | Low | Photo direction indicator | Show bearing only when reliable direction metadata exists, clearly distinguishing capture heading from location. |
| F13 | Low | Report/contact sheet export | Optional local photo report/contact sheet with selected photos, timestamps and coordinates. Distinct from required map print/PDF; no basemap reproduction unless authorized. |
| F14 | Defer | Shared libraries, cloud sync, automatic image tagging, online address lookup | Do not implement absent an explicit privacy and scope decision. No background telemetry or upload is acceptable. |

Suggested first-release additions: F01-F06 if approved; F02's integrity safeguards are already proposed in the library design. Defer the remaining items until the core map and photo workflow passes acceptance. No paid service, external data transfer, shared library, or direct modification of originals is authorized by this plan.

## Additional CAD/print features for approval

| ID | Priority | Feature | Recommendation |
| --- | --- | --- | --- |
| F15 | High | CAD revision replacement and comparison | Preserve registration/styles when replacing drawings; optionally compare two revisions. |
| F16 | Medium | Alignment stationing and offsets | Show photo chainage and offset only when source alignment data supports it. |
| F17 | Medium | DXF and GIS overlay import | Add DXF, GeoPackage, GeoJSON and KML interchange, not as a substitute for DWG/DGN. |
| F18 | Medium | Print layout templates | Reusable title blocks, photo index and legends; basic map print/PDF is required. |
| F19 | Medium | Local georeferenced raster overlays | Add raster plans/images with explicit CRS/registration. |

Prior optional feature decisions remain pending until explicitly submitted.

## Clarifications recorded 2026-12-02

The expected authoring tools are AutoCAD/Civil 3D, and installed licensed hosts are expected to be available for evaluation. An optional installed-host conversion route is recommended, not yet selected by explicit owner approval. International coordinate systems and assisted identification of unknown CRS are part of the required CAD behavior. Satellite/aerial printing is a high-priority preference. The subsequent owner decision prohibits all new expenditure, including paid SDKs and imagery plans. Optional F-series features remain unapproved.
