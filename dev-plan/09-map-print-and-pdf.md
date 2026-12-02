# Map printing and PDF

Status: required feature. Provider rights, composition method and exact output options must be verified. Optional photo reports/contact sheets are separate.

## Workflow

Print / Save as PDF on Map opens a Scribe-style local print preview. Choose Current view (snapshot of actual visible map extent, excluding application chrome/right-hand list) or Select area (draw or adjust a rectangular print frame). Do not change the live map simply to preview. Fit the entire selected geographic extent within the printable page while maintaining aspect ratio; use padding where necessary. If a scale/aspect-ratio change would crop or alter the extent, show the change and obtain explicit confirmation. Keep preview stable until deliberately refreshed.

| Control | Proposed initial behavior |
| --- | --- |
| Destination | OS printer dialog or local PDF file picker. |
| Extent | Current map view or independently selected map area. |
| Paper | Letter, Legal, Tabloid/11x17, A4, A3 where supported; portrait/landscape and margins. |
| Scale | Fit to page by default; accurate scale bar and north arrow; numeric scale only when projection/page dimensions support it. Do not imply Web Mercator has constant ground scale. |
| Content | Eligible basemap, visible CAD drawings/layers and matching photo markers/clusters; independent inclusion switches. |
| Markers | Default clustered thumbnail representation matching preview; optional pin/number-only mode for dense views. No transient hover tooltips or application sidebar. |
| Layout | Title/date, legend and required attribution; attribution never obscured. |
| Quality | Proposed 150/300 dpi for raster components; show source-resolution limits. Preserve CAD vectors/text where possible rather than rasterizing everything. |

Both extent modes honor current project and all shared photo filters. A custom area can include matching photos outside the live viewport; query anchors inside the selected extent and cluster at print scale. Right-hand list scope does not limit custom-area print. Exclude filtered-out photos. Inherit CAD visibility/styles, with explicit changes in preview if offered. Clip at boundary, preserve layer order and polygon holes. Display matching photo count, included drawing layers, missing resources and output size. Do not silently omit requested content. Always allow basemap-free printing of the user's overlays and photo locations.

## Basemap print rights

Display permission is not print/export permission. Keep a provider-and-layer-specific print capability with approved composition method, limits, attribution and applicable terms. Unknown means denied.

- Prefer licensed local map data with appropriate reproduction rights and attribution, including OSM-derived maps. Offline imagery needs its own reproduction rights. Blank coordinate grid is an alternative.
- Google Map Tiles API restricts use of content outside its services and prohibits Street View printing. Verify exact map product and composition rights before enabling other Google map print/PDF output. Do not use screen capture or Static API to circumvent restrictions.
- Azure Maps terms permit certain road and satellite prints but impose attribution, copy-count, raw-tile, screenshot alteration and other restrictions. Verify whether the exact intended composite and applicable customer agreement permit it; do not assume arbitrary editing of a screenshot is allowed.
- When a source is ineligible, explain why and let users explicitly select a permitted source or basemap-free output; never substitute silently.

References: [Google tile policies](https://developers.google.com/maps/documentation/tile/policies), [Azure product terms](https://www.microsoft.com/licensing/terms/product/MicrosoftAzure/all), [OSM attribution](https://www.openstreetmap.org/copyright). Recheck terms for the actual account, region and imagery before implementation; research is not rights clearance.

## Local composition and privacy

Freeze extent, page dimensions, orientation, matching IDs, drawing layers/styles, basemap/rights, attribution, camera/projection, marker mode and quality in a local job snapshot. Use the same composition state for preview and output, not a generic screenshot or separately mutable view. Evaluate an offscreen map renderer and local vector overlay/text compositor, Electron print/printToPDF and dedicated PDF library based on fidelity and installed OS tests. Bound image resolution and memory. Wait for permitted tile readiness; show incomplete preview if resources fail, and allow cancel or explicit acceptance rather than silent omission.

No hosted PDF rendering, cloud CAD/photo processing or app-managed network printing. Print-only online tiles, if needed and permitted, must satisfy existing provider and egress policy. Offline mode remains zero application egress. Warn that OS-managed network printers/spoolers and externally synchronized destinations may expose confidential content. Protect temporary files, clean up after completion/cancel/failure, write final PDF atomically, and avoid retaining sensitive job history. Do not embed hidden EXIF, absolute paths or coordinates beyond the selected output. A survey-certified/georeferenced PDF is not required; GeoPDF may be considered separately.

## Acceptance

Using synthetic photos/drawings and a licensed local or blank basemap, compare preview, generated PDF and OS print for both extent modes, orientation/sizes, scale, margins, clipping, attribution, markers, fills and layer switches. Custom area beyond viewport must include only matching photos; no hidden/filtered markers or missing required geometry. Inspect rendered PDF for legibility, verify vector content if promised, and exercise dense clusters, missing tiles, provider denial, cancellation, unavailable printer, disk full, invalid destination and termination. Verify no unauthorized egress and test installed OS print dialogs on all supported platforms.
