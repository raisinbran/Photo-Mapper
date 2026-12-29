# Decisions for approval

The items below are recommendations. No optional scope is approved by inclusion in the plan. Record the owner's choice and date before implementation. The required baseline in the product requirements remains unchanged.

## Architecture and scope decisions

| ID | Decision | Recommendation | Reason / consequence |
| --- | --- | --- | --- |
| D01 | Build new vs adopt existing software | Trial digiKam and QGIS against full photo, read-only drawing overlay and print scope; build a focused app if meaningful gaps remain. | Avoid unnecessary development; compare map clustering, previews, filtering, export, project workflow, free CAD interchange and actual egress behavior. |
| D02 | Technology | Electron/React/TypeScript, SQLite, MapLibre. | Reuses Scribe patterns and common desktop renderer; test package size, memory and native codec compatibility. |
| D03 | Storage | Referenced originals by default; optional managed copy. | Avoid storage duplication while allowing a self-contained collection. Confirm whether both modes are needed in initial release. |
| D04 | Online/offline policy | Default offline; user explicitly enables online maps per library. | Viewed tile areas can disclose sensitive geographic interests even without photo uploads. Local map packs or blank map always remain available. |
| D05 | Providers | Local OSM-derived street maps and eligible free terrain/imagery first. Online adapters only with verified ongoing internal use and no incremental cost or overages. | Paid subscriptions, APIs and billing-enabled usage are excluded unless the existing entitlement verifiably cannot incur charges. |
| D06 | Platforms | Windows x64 and macOS arm64 first, Linux x64 in the same release gate if resources permit. | User wants OS-neutral design and portability; each needs packaging and installed verification. Confirm whether Windows arm64 or Linux arm64 are also needed. **Intel Mac: out of V1 (DECIDED 2026-12-20).** V1 builds and supports Apple silicon Macs only; there is no Intel Mac to check a build on. Linux deferred past V1 (2026-12-19). |
| D07 | Initial format support | JPEG/PNG, HEIC/HEIF if local decode is proven; evaluate TIFF and WebP. | Phone photos are common; avoid claiming RAW or HEIC coverage before codec tests. |
| D08 | Performance targets | 1,000-photo working set, 10,000 stress target. | Provides headroom beyond several hundred. Targets are proposed pending benchmark and hardware definition. |
| D09 | Drawing import scope (clarified 2026-12-02) | Read-only CAD reference geometry, no CAD authoring or mandatory native DWG/DGN/civil-object decoding. Recommend DXF and LandXML first, GeoPackage for spatial interchange; direct native imports desirable if a free reader suffices. | Existing Autodesk exports acceptable. Exact tested versions, fidelity, optional native-reader coverage and extra formats remain feasibility decisions. No paid SDK, custom companion or Windows host required for initial viewer. |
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
| F17 | Additional GIS interchange | GeoJSON and KML beyond the proposed initial DXF/LandXML/GeoPackage imports; evaluate other useful formats based on demand. | Secondary extension only; core drawing interchange is now part of R14. |
| F18 | Medium | Print layout templates | Reusable title blocks, photo index and legends; basic map print/PDF is required. |
| F19 | Medium | Local georeferenced raster overlays | Add raster plans/images with explicit CRS/registration. |

Prior optional feature decisions remain pending until explicitly submitted.

## Clarifications recorded 2026-12-02

The expected authoring tools are AutoCAD/Civil 3D, and installed licensed hosts are expected to be available for evaluation. An optional installed-host conversion route is recommended, not yet selected by explicit owner approval. International coordinate systems and assisted identification of unknown CRS are part of the required CAD behavior. Satellite/aerial printing is a high-priority preference. The subsequent owner decision prohibits all new expenditure, including paid SDKs and imagery plans. Optional F-series features remain unapproved.

## Owner clarification: read-only CAD (2026-12-02)

CAD drawings are reference overlays only. Direct DWG/DGN import is desirable, not a strict prerequisite when commonly used nonproprietary or publicly documented interchange works. Prioritize open/free readers and existing local exports, not a full CAD engine or custom proprietary-object SDK. Alignment display geometry remains in scope; station/offset analysis (F16) is still optional. D13 remains mandatory. No new expenditure or optional feature approval.

## Owner decisions recorded 2026-12-25

| ID | Decision | Owner's words or choice | Notes |
| --- | --- | --- | --- |
| D14 | PDF layout, paper sizes, credits and scale bar | Points 11 to 14 and 25, the later credit comment, and "All of them--yes." to last revised date, caption box, per-item on/off and placement and custom paper size, quoted in [Owner requirements](09-map-print-and-pdf.md#owner-requirements-recorded-2026-12-25). | In V1. Items listed there as reported, not confirmed, are not part of this decision. |
| D15 | DWG import | Chose "Trial LibreDWG, then add". | In V1. The owner also wrote that DWG compatibility without licensing fees "should have been part of this app along" and that they had raised it before. The trial reports which DWG versions open, what geometry is lost, the licence effect (LibreDWG is GPLv3 or later) and the installer size. GDAL's CAD driver (libopencad) is not a substitute: it [reads only R2000 DWG](https://github.com/nextgis-borsch/lib_opencad). |
| D16 | Rotation | First: "there MUST be a way for the map view to be rotated and for the map in the PDF to be rotated too". Later the same day: "If you think this is not practical to implement, that is fine; but it MUST be possible to rotate the map in the publisher/output PDF." | Single-page Publish turns the page to the map's bearing (imagery and north arrow with it); each sheet area can be turned too (schema v16). PDF rotation is required in V1. On-screen rotation and its compass stay on the V1 list but may be left out if impractical. |
| D17 | Sheet sets and projects | Chose "Yes, belongs to a project" when asked "Should a saved sheet set belong to a project and remember its filters, map and title text?" | Replaces the reading of the 2026-12-15 handoff that sets are not linked to projects. The earlier reading is reported to rest on a remark about unrelated projects not affecting each other (not confirmed at source). |
| D19 | Photos on the PDF map | First: "it is still important that pins are at their exact locations, so grouping them isn't that good in the preview". Then chose "B: pictures, with C when crowded" when asked "How should photos show on the PDF map?" (2026-12-25) | Each dot stays on its exact spot; pictures stand beside the dots with leader lines; a page too crowded for that numbers the dots and adds a key. The map view keeps grouping. |
| D18 | GeoPackage import | "Defer it to after V1. ArcGIS or similar equivalents' use is not actively used or anticipated in the near future at the moment." (2026-12-25) | Deferred to after V1. Proposed in [drawing overlays](08-cad-overlays.md), not implemented. |
| D20 | Progress while pages are made | "the request was that the progress bar match what Scribe's (see scrb repo) progress bar does during the final processing stage, when it has an estimated percentage progress and estimated time remaining with the progress bar filling up with that progress over time, and with a slight animation in the bar to show it is still working and not frozen or glitched." (2026-12-25) | Applies to the bar shown while a sheet set's pages are made. |
| D21 | Look of the PDF scale bar | "clarification: that scale bar is supposed to NOT have a white background. only the scale should be there. the scale graphic--the actual lines and text of the scale--can have a white outline to make it stick out more against a dark map background. Attached are some examples of what your scale should look like. It should be designed comparably to a standard north american civil/survey engineering drawing's scale, which some of the examples sort of approximate." (2026-12-27) | No box; black lines and lettering with a white outline; two-row checkered bar, figures above, written scale below. All its numbers are round (2026-12-27: "The scale is allowed to have slight variability in size; it must always use round numbers--not sure if there is a niche case when a user needs a specific non-integer number. numbers divisible by 5, 10, and especially 25 and 100 should take primacy on the scale's labels and breakpoints."), and the map is never resized for it: "That's not what I said. What I said is the scale is allowed to have slight variability in size to match the map. NEVER resize the map beyond the exact locations and dimensions specified by the user." (2026-12-27). The bar's length flexes; the written scale appears only when its true value is round. Agent choices, not the owner's words: feet (miles from a mile up, metres on 1:500 and 1:1,000 sheets), and a latitude note in place of the written scale where the scale varies 1% or more across the map. |
| D23 | When #302's remaining Windows and Mac checks run | Chose "In the final V1 runs", over finishing them before the merge, when asked when the remaining checks should run (2026-12-26) | #302 can merge without them. Google's map over open sea and a coast, with no network, and the colour of its empty page are checked in section 7 of both final runs, before the release PR. The whole-world pages passed on Windows first. |
| D24 | When #309's Windows and Mac checks run | Chose "In the final V1 runs", over running them before the merge, when asked "When should PR 309's Windows and Mac checks run?" (2026-12-28) | #309 can merge without them. How fast the preview is after a small move of Google's map, how it looks, its credit and the sharpness of the saved PDF are checked in section 7 of both final runs, before the release PR. |
| D25 | When #300's Windows and Mac icon checks run | Chose "In the final V1 runs", over running them before the merge, when asked "When should PR 300's Windows and Mac icon checks run?" (2026-12-29) | #300 can merge without them. The taskbar, Alt+Tab and title bar at 100% and 150% on Windows, and the Dock on macOS, are checked on the built app in section 8 of both final runs, before the release PR. |

