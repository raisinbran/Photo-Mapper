# Map printing and PDF

Status: required map print/PDF feature. Owner identifies printable satellite/aerial imagery as a major plus; prioritize a lawful, local printable imagery path in V1. Provider rights, composition method and exact output options must be verified. Optional photo reports/contact sheets are separate.

## Owner requirements (recorded 2026-12-25)

These override the proposed behavior below where they differ. This section holds only the owner's own words or choices as received on 2026-12-25. Earlier wording that could not be checked at source is kept apart, under "Reported, not confirmed".

### Confirmed

- The Publish panel (owner, 2026-12-29):
  - "Why does printing one page create that \"dismiss\" button and then, when clicking it, it forces you back to the Map page? seems weird to do that."
  - "The \"not on the map\" should be in a warning icon and tooltip or idk--but it definitely is not important enough to take up a bunch of rows on the right panel of the Publish page, when vertical space is so precious."
  - "What is \"search fil\" in the search text box? the descrip is cut off so idk what it wants to say."
- Google's credit on a PDF (owner, 2026-12-29): "The Google name next to the copyright 2026 map data google credit is really goofy looking. it is redundant and just silly in an app that is supposed to be serious. come on. just fix it." and "The byline/credit literally is its attribution." Google's [Geo Guidelines](https://about.google/brand-resource-center/products-and-services/geo-guidelines/) accept attribution as text naming Google and the data providers, near the map and legible.
- Publish panel (owner, 2026-12-29): "The buttons and filters and controls hidden by the \"more filters\" toggle in the Publish page need their own card. Also, this card currently has too little spacing/padding with the buttons outside it (e.g. the search field, the \"274 of 274 match\" text) that they almost look like they're touching. Also, are the buttons and filters and controls not able to be compressed into fewer rows? It takes up more vertical space than it may need to.."; "Is there a reason for the \"on the page\" toggle hiding the page settings? I would also place this below the Map setting."; "\"Map under the page\" is very redundant and unnecessary right underneath the \"Map\" setting name. This is an example of ai/claude UI slop you should not be doing. \"Include the map imagery\" is not a necessary permanent description next to the checkbox. and the checkbox should be an on/off toggle, with a tooltip describing in 1 short sentence or 1 phrase what it does."
- PDF layout (owner, 2026-12-29): "in the screenshot of the print preview example, the logo user inserted seems to not obey the margin rule. also, there is no control for the size of the logo. i dont think a custom text field is needed--too much freedom for user--but maybe some preset logo size limits the user can pick from"; "why are the photo count and print date (see one of the screenshots), when they are set to \"Right\", aren't actually right-justified on the pdf, but rather have an invisible offset?"; "when the space above the logo isn't occupied (e.g. the photo count and print date aren't set to \"Right\" and aren't using that space), the logo looks really weird having that large blank space between it and the map."; "more than 1 logo should be allowed to be added. allowed to limit number of logos that can be added, if you want"; "There appears to be character limits on the text fields e.g. the \"caption box\". if so, there needs to be a character count e.g. \"4/250\" in the text box."; "I had imagined \"captions\" to be on the bottom of the pdf, probably on the same row as the logo? rather than in the map window itself. The map window can have its own text box (i can't recall the correct term for that specific text box; it should be called the same as the notes that are on civil engineering drawings typically in the top left or top right corner) too if you think it is needed and makes sense."; "Photo count, print date, etc. should have the option to be on the top center or top right above the map window as well, not just the options for below the map window."

- 2026-12-18, on credits (checked in the project chat): "Never add credit lines outside the map."
- Point 14: "It appears several requested features of the PDF publisher are entirely missing now....... uh ok? pretty sure this was explicitly documented and affirmed by you earlier too. this includes at least 1 custom logo (typ placed on bottom left corner or bottom right corner of sheet), photo timespan range, print date, etc."
- Point 25: "why are there only 5 available paper sizes in Publish? There were way, way more that we agreed to..."
- Point 11: "The North arrow should be in the map window of the pdf, typically in the top right corner and ideally smart enough to not overlap photo pins in which case it can choose the top left corner or bottom left corner, with some leeway for some minor offset if none of those corner positions are perfectly clear. Obviously, this should not actually touch the borders/edges of the map, but have a bit of spacing in between."
- Point 13: "map credits in the PDF are unacceptably long. Also, they should be in the bottom left or bottom right corners of the map, not outside the map."
- Later, on credits and the scale bar: "Credits can occupy the very bottom right corner, with the scale bar somewhat above it (justified to the right side of the map window, of course)"
- Point 24: "there MUST be a way for the map view to be rotated and for the map in the PDF to be rotated too". Print bounds "should be freely rotatable and somewhat freely sizable".
- Later, on rotation: "If you think this is not practical to implement, that is fine; but it MUST be possible to rotate the map in the publisher/output PDF."

- 2026-12-25, asked "Are these on the PDF? They're only known through Duet: a last revised date, a caption box, turning each layout item on or off and placing it, and custom paper size." The owner answered: "All of them--yes."
- On the scale bar's look, with two example images of checkered two-row engineering scales: "clarification: that scale bar is supposed to NOT have a white background. only the scale should be there. the scale graphic--the actual lines and text of the scale--can have a white outline to make it stick out more against a dark map background. Attached are some examples of what your scale should look like. It should be designed comparably to a standard north american civil/survey engineering drawing's scale, which some of the examples sort of approximate." (2026-12-27)
- On its numbers: "it must always use round numbers [...] numbers divisible by 5, 10, and especially 25 and 100 should take primacy on the scale's labels and breakpoints." (2026-12-27)
- On widening the map to reach a round written scale: "That's not what I said. What I said is the scale is allowed to have slight variability in size to match the map. NEVER resize the map beyond the exact locations and dimensions specified by the user." (2026-12-27)
- On areas and their page, asked whether fit-to-page maps should stop filling the page with extra map: "No, do not bring blank margins." "The way to prevent this situation from ever arising is, when the user is setting up the print area(s), the user selects the paper size to use for each print area, and the print area they place down or that is hovering on their mouse corresponds to the pdf map window with the exact aspect ratio matching that of the pdf paper." (2026-12-27)
- "NEVER resize the map beyond the exact locations and dimensions specified by the user." (2026-12-27)
- "the map window's dimensions in the pdf should always have mathematically clean divisible numbers e.g. 9.500" by 16.000"; don't use decimal number intervals lower than 0.125". This applies to the metric sizes as well, e.g. 240mm by 320mm, except in the metric's case should use intervals no smaller than integer millimeters." (2026-12-27)
- On placing areas: "orientation is irrelevant while the user is choose print area; do not add this." "scale will be be adjusted by the user mainly via the print area boundary mouse controls, similar to the controls available when configuring a crop box in a photo editor application e.g. photoshop, macos photos, etc." "Before V1, it is required that i have the opportunity to review the print area feature to make sure it is implemented properly." (2026-12-27)
- On typing a scale: "the user is welcome to enter the scale as well in a text/number field as well. when they do this, the print area rectangle/boundary should dynamically adjust to the new values while staying centered on the prior print area's centerpoint; this will cause the least confusion to the user." (2026-12-27)

- Publish keeps its work (owner, 2026-12-29): "switching between any other page and the Publish Page should NOT wipe all ongoing work on the Publish Page; the Publish page should keep its ongoing task/work, as if the user had never switched away from it."

### Reported, not confirmed

Another planning agent (Claude Duet) summarised these from the project chat, and the owner passed that summary on. The wording and dates have not been re-read at source, so none is quoted here as the owner's. Confirm each before relying on it.

- 2026-12-17: title, print date and last revised date, logo, caption box, each optional and possibly positionable; paper sizes such as ANSI A to D, 8.5x11, 11x17, A4 and B3, with the map scaling to the paper; all in the PDF export menu.
- 2026-12-18: all standard construction and engineering sizes, North American and global, plus a custom size.
- 2026-12-17 and 21: the map is the centre of the app and of any print, and page items should not take space from it.
- 2026-12-18: credits appear once, bottom right of the map; a preview is always visible.
- Undated: the user controls orientation and margins (0.25 to 1.25 in, and metric); menus show labels and controls only; a print is not refused for having several credit lines.

### Agent proposals, not confirmed by the owner

- Print date fills in automatically; last revised date is picked and saved with the set; the logo is PNG or JPEG and the app keeps its own copy; none of these items shrinks the map.
- Paper list: every ANSI, Arch, ISO A, ISO B and JIS B size, plus custom width and height from 4 to 200 in.
- Photo date range covers the photos printed on that page.

### Known technical constraints

- Saved areas accept only five paper values (`src-tauri/src/db.rs`), so more sizes need a schema migration.
- MapTiler's terms allow prints up to A4 ([print limits](../docs/print-limits.md)).
- A Google file takes at most 600 pictures, so large pages reach the limit sooner, and imagery gets less sharp on large sheets.
- Google's embedded map is not known to support rotation on screen; how a rotated Google page is made is untested.

- Owner, 2026-12-30: "Red dots should NOT appear on top of pins, it looks like mistaken z-axis display
  setting design. However, i guess the dots are important to show fully and geographically
  accurately. so idk the solution." Agent choice, not the owner's words: dots are drawn under the
  pins, and each pin's own spot is marked again where no pin's picture lies over it. A photo that
  shares a pin, or sits behind another, can have its dot covered.
- Owner, 2026-12-30: "The logo needs more spacing/padding around it. it gets too close to other
  elements, noticeably on its top side." Agent choice: 6 points over a logo and beside the caption.
  The footer and the map keep their size, so a large logo under a detail line prints a little smaller.
- The caption under the map is left justified (owner, 2026-12-30; quoted in
  [UI and UX](04-ui-ux.md#text-alignment-and-settings-rows)).
- The preview does not remake the map for text and logo changes (owner, 2026-12-29): "why does changing anything in the print preview not actually involved with the map, such as changing the title or changing the logo, cause the entire map to have to re-render? don't like that. adds friction to the printing process."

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
