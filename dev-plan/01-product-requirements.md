# Product requirements

## Users and core workflow

A user may have several hundred photographs distributed over multiple sites and dates. File names and folders alone do not answer where a picture was taken, which pictures cover a location, or which collection contains the relevant records. The application should let the user import a collection, inspect the plotted images, narrow the collection, organize it and export selected photographs without uploading it.

| ID | Required behavior |
| --- | --- |
| R01 | Run on a local computer; no account or hosted photo service required. Target Windows, macOS and Linux, with platform-specific packages and portability tests. |
| R02 | Import multiple photographs at once through native file selection. Show per-file results and keep successfully imported items when another file fails. |
| R03 | Read embedded GPS and capture metadata locally. Plot valid coordinates accurately; preserve photos without usable GPS in the list and clearly identify them. |
| R04 | Switch among supported map providers and street, satellite, terrain or hybrid layers where actually available and licensed. Do not imply every provider offers every layer. |
| R05 | Show small photo thumbnails anchored at locations. Zooming out combines nearby photos into a thumbnail cluster with the exact count of matching photos; zooming in separates them where possible. |
| R06 | Clicking a pin or keyboard interaction shows the larger local preview; a shared pin opens up into its photos. Pins open no hover popup (owner decision, 2026-12-25: "Do option A", click only, replacing the hover preview). |
| R07 | Provide a list view of all imported photos with search, sorting and filters for geographic location, capture date and camera model. Filters apply consistently across the map and list. |
| R08 | Create, rename and delete user-defined projects and tags; assign or remove multiple photos in a batch. A photo can belong to multiple projects without duplicating its original. |
| R09 | Export multiple selected photos locally to a user-chosen folder, with progress, collision handling and clear failure reporting. Preserve original bytes by default. |
| R10 | No application analytics, advertising, crash upload, background update check, user tracking or photo upload. The only permitted application network use is the user-enabled map functionality and its required service requests. |
| R11 | Preserve imported files and metadata across restart. Never change or delete a source photo merely because the user removes its library entry or deletes a project. |
| R12 | Support hundreds of photos comfortably, with a proposed stress target of 10,000 cataloged items; see the acceptance plan for performance targets. |
| R13 | Use Scribe's calm, tonal, keyboard-accessible visual language and shared interaction patterns. |
| R14 | Read and display locally imported drawing/reference geometry (lines, polylines, curves, closed shapes, fills and alignment linework) over the map. Support practical zero-cost CAD/interchange import; direct DWG/DGN is desirable but not mandatory where a compatible local export is available. No CAD authoring, native civil-object semantics or round-trip editing required. Report omissions and approximations. |
| R15 | Support multiple drawings, independent layer/level visibility and appropriate styling. Resolve CRS and units before plotting, including local coordinate registration; preserve original files. |
| R16 | Print a map portion or save as PDF from the current view or a user-selected extent, with layout preview, page options and permitted basemap, CAD and photo content. |
| R17 | Provide a standard right-hand photo list on Map, with All photos and In current view modes. Full filters apply to both modes, the map, cluster counts/previews and print output; filtered-out photos must be hidden. |
| R18 | Zero additional monetary expenditure for development, deployment and operation. Only existing authorized entitlements or genuinely no-cost licensed dependencies, data and services. No new licenses, subscriptions, paid SDKs, upgrades, billable APIs or chargeable overages. Free quotas must fail closed without billing. |

## Filters and sorting

- Location: current map bounds, an explicitly selected bounding rectangle, or a center and distance in kilometers/meters; filter missing GPS separately. All spatial queries are local.
- Date taken: inclusive start and end dates, unknown-date filter; distinguish capture date from file modification and import timestamps. Display timezone uncertainty.
- Camera make and model; project(s); tags; file format; filename; GPS available/missing; file availability. These additional metadata filters are proposed as the initial implementation of the requested broader filtering.
- Proposed useful filters: orientation, focal length, dimensions and camera/lens model, if present. No image analysis or cloud tagging.
- Sort by capture date, import date, filename and camera model. Stable sorting and visible active filters. A filter can be removed individually or cleared as a group.
- All photos lists every matching photo across the active project/library, including unlocated items when filters permit. In current view lists only matching located photo anchors inside the viewport, including individual cluster members. The scope toggle affects list scope only; the map always plots the located filtered set. An explicit geographic filter remains independent of the scope toggle. Display matching, in-view and unlocated counts separately.

## Non-goals

No editing of image pixels, CAD authoring or survey certification, navigation or routing, remote photo hosting, user accounts, live collaboration, cloud synchronization, location tracking, face recognition, automatic AI analysis, commercial distribution or geocoding requests by default. See the separate decisions document for suggested enhancements.

## Example acceptance workflow

Import 500 fabricated photographs with mixed metadata. Organize 100 in two projects, filter by capture date and camera, select a geographic rectangle, zoom out until clusters appear, preview a cluster, then select three items and export their exact original bytes. Restart the app, reopen the project and repeat the filter. Disconnect the network: the list, projects, previews and offline map must remain usable under the proposed offline baseline.

## Extended acceptance workflow

Import synthetic DXF and LandXML drawings/alignments (or supported DWG/DGN), confirm CRS and units, check alignment against independent coordinates and toggle individual layers. Switch the right-hand list between All photos and In current view; pan, zoom and combine location, capture date, camera and project filters. Verify excluded photos are absent from map, clusters and output. Preview and save a PDF of both the current and custom extent using a permitted basemap. Check CAD styles and visible markers against the preview.

## Owner clarifications (2026-12-02)

Prioritize read-only AutoCAD/Civil 3D reference geometry. As clarified 2026-12-02, direct DWG/DGN and/or commonly used interchange formats are acceptable; native civil-object decoding is not a required release gate. Recommend DXF for linework/fills, LandXML for alignment geometry and GeoPackage for georeferenced vectors. Use local exports from existing CAD tools as needed. Unknown CRS investigation, international coverage, zero cost and desirable printable aerial imagery remain unchanged. See [CAD](08-cad-overlays.md) and [Print](09-map-print-and-pdf.md).

## Cost acceptance

Demonstrate the workflow with existing equipment and entitlements and no-cost lawful resources. Reject services that can incur charges, or free trials/tiers whose ongoing internal use is not permitted. Report gaps in supported CAD geometry/format coverage and desirable satellite printing rather than purchasing a dependency or silently removing scope.
