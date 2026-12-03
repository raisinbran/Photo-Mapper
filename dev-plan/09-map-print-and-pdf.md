# Map printing and PDF

Status: required map print/PDF feature. Owner identifies printable satellite/aerial imagery as a major plus; prioritize a lawful, local printable imagery path in V1. Provider rights, composition method and exact output options must be verified. Optional photo reports/contact sheets are separate.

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

## Satellite and aerial imagery priority

| Candidate | Assessment |
| --- | --- |
| USGS/USDA NAIP source imagery | Public-domain aerial imagery for contiguous US; locally download/obtain separately with verified dataset rights, then import GeoTIFF or prepare an authorized local tile archive. Inspect date, coverage and effective ground resolution. Do not assume commercial content in blended hosted products is public domain. |
| International open or licensed local imagery | Prefer regional government or organization-supplied orthophotos with verified reproduction rights; support local raster basemap import independently of photo/CAD content. Coverage, dates and rights vary. |
| MapTiler Satellite | Paid plans excluded. An existing entitlement or genuinely free tier is eligible only if ongoing internal use, no possible charges and exact print/PDF and distribution rights are proven. Do not rely on a paid plan or custom agreement. |
| Azure Maps imagery | Excluded unless existing/no-cost non-billable eligibility and exact print/composition rights are demonstrated. |
| Google Satellite | Do not assume Google Earth/consumer imagery or Maps API tiles can be used in business engineering PDFs; verify exact product rights. |
| Copernicus Sentinel-2 | Broad international coverage; 10 m visible bands generally too coarse for detailed site mapping. |

A local raster basemap path (proposed GeoTIFF and existing authorized PMTiles/MBTiles) can deliver printable imagery without exposing project locations to a map service. Record imagery source, acquisition date, CRS, resolution, area, attribution and permission for local storage/printing/PDF and distribution; fail closed on unknown rights for reproduction. Use local GDAL/PROJ or validated equivalent to prepare tiles or render the selected extent; no uploaded raster processing, no automatic download based on photo/CAD bounds. Do not imply imagery resolution improves at 300 DPI. For print acceptance, use a synthetic project and a permitted sample of detailed aerial imagery, with CAD vectors and filtered markers; inspect a larger engineering sheet where rights allow. Keep blank-map and street-map output as alternatives. No paid provider may be enabled. If qualifying imagery is unavailable, document the coverage/rights gap and retain street-map or basemap-free printing.

References: [USGS imagery guidance](https://www.usgs.gov/national-map-supporting-themes), [NAIP downloads](https://www.usgs.gov/centers/eros/science/usgs-eros-archive-aerial-photography-national-agriculture-imagery-program-naip), [MapTiler Cloud terms](https://www.maptiler.com/terms/cloud/), [MapTiler Cloud plans](https://www.maptiler.com/cloud/pricing/), [Google Geo Guidelines](https://about.google/brand-resource-center/products-and-services/geo-guidelines/), [Sentinel-2 specifications](https://documentation.dataspace.copernicus.eu/Data/SentinelMissions/Sentinel2.html). Verify actual imagery licenses and terms again at selection; these are research findings as of 2026-12-02.

## Zero-cost printable imagery

R18 is mandatory. First test freely obtainable NAIP source imagery for the contiguous US and local government/open-license orthophotos or already available licensed imagery elsewhere, subject to reproduction rights and no incremental fees. Use free local raster preparation and PDF/OS printing tools. Do not purchase imagery, map subscriptions, print credits or signing/printing software. Satellite printing is a high-priority preference; do not incur fees to satisfy it. International high-resolution coverage is not guaranteed; identify gaps honestly and offer eligible street maps or a blank map with photo/CAD overlays.

## Local composition feasibility (2026-12-03)

The [synthetic PDF proof](11-crs-and-print-proof.md) imported a real generated DXF and EXIF-tagged JPEGs, cropped a fabricated georeferenced GeoTIFF to two extents, and produced two Tabloid landscape PDF pages with CAD vector paths, a polygon hole and matching photo thumbnails. Filtered-out items, the unlocated item and a hidden drawing layer were excluded. Both pages were rendered and inspected. This validates a local composition concept only: it does not establish MapLibre preview parity, real imagery rights/coverage, OS printer output, large-set performance or the final PDF library choice.
