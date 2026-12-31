# Map providers and privacy

## Important distinction

An online basemap necessarily exposes some requested geographic areas to its service operator, along with network identifiers, request timing and any provider authentication or session identifiers. Zooming to a private photo collection can therefore reveal the general or fine-grained area of interest even when the image files never leave the computer. Online mapping cannot be promised to be location-private. Provider processing and retention are governed by that provider's terms and settings. Do not use online maps where the viewed geography itself cannot be disclosed.

Default (owner, 2026-12-24, replacing the earlier proposal of offline by default): the online map is on for a new library and for one where the setting was never changed, so opening the Map screen asks the selected provider for the area in view, which can reveal where the photos were taken. A per-library setting turns it off, and a saved off stays off. Keep the mode and provider visible; allow the user to go offline without restarting. Do not silently switch providers, and do not turn maps back on after the person turns them off.

## Provider matrix

| Provider | Street | Satellite/aerial | Terrain | Recommendation |
| --- | --- | --- | --- | --- |
| Local licensed PMTiles/MBTiles | Yes, if supplied | Only with separately licensed local imagery | With suitable local elevation or hillshade data | First baseline; no runtime network. |
| OpenStreetMap-derived licensed tiles | Yes | Not by default | Only from suitable separate source | Use locally prepared regional Protomaps archives or an approved hosted service. Do not prefetch public OSM tiles. |
| Google Maps Platform Map Tiles API | Yes | Yes | Yes | Excluded unless lawful zero-incremental-cost access with no possible overage is demonstrated; privacy, licensing and attribution also required. |
| Azure Maps | Road | Imagery/hybrid | Limited relief availability; verify coverage | Successor to Bing Maps; excluded unless lawful zero-cost access without chargeable overages is established. Verify tileset, authentication and attribution. |
| MapTiler Cloud | Yes | Yes | Yes | Paid plans excluded; any free access requires verified ongoing internal use, no possible charges and separately confirmed print rights. |
| Locally supplied georeferenced aerial/satellite imagery | No | Yes | No | Preferred printable imagery route when source data have sufficient resolution and reproduction rights; zero runtime egress. |
| Bing Maps for Enterprise | Legacy | Legacy | Legacy | Do not build new support: basic service retired; enterprise retirement June 30, 2028. |
| Waze | Traffic-oriented embedded map | No documented suitable imagery feed | No documented suitable feed | Exclude from core adapter. Official integration is a hosted iframe or deep link, not a general photo-overlay tile feed. |

The recommended initial feature set includes street, satellite and terrain choices across the approved sources, not fictional options on every source. Verify imagery coverage and zoom limits in a representative region. Satellite and terrain offline availability depends on the rights and data supplied, not on MapLibre.

## Provider implementation

For the Esri attribution correction in #333, keep every working map available (owner, 2026-12-31, “Disabling maps that are functional is forbidden.”). See [per-style credit evidence](../docs/b3-provider-evidence.md).

- Use documented APIs only. No undocumented tile endpoints, browser scraping, credential sharing, or bypassing quotas.
- Define provider ID, supported layer IDs, bounds/zoom, attribution, auth, required network origins and cache rules. Switch styles without reimporting photos; reattach local overlay and selection.
- Google Map Tiles API supports documented 2D roadmap, satellite and terrain for custom renderers. It requires authentication, a map session, required attribution and compliance with terms. Use only permitted cache behavior; no offline or bulk storage of Google content. Azure's tile service requires appropriate attribution calls and credentials. Use an approved service or locally licensed OSM data, not a production dependency on free community infrastructure.
- Do not expose API keys to source control, renderer logs, project export, or error messages. Use OS secure storage for installed mode; portable mode prompts or uses an approved credential mechanism, never silently copies credentials. Do not enable billable access. Require provider-enforced no-charge limits; a budget alert or client-side request counter alone is insufficient. Stop at the free limit; no paid fallback or app-operated proxy.
- Validate map styles and all referenced tile, sprite, font and glyph resources against a fixed origin and path allowlist. Prefer locally bundled styles/assets; do not load remote executable code. Reject redirects outside the allowlist. No remote HTML map iframe in the trusted app renderer. No hidden provider calls for geocoding, traffic, place search or analytics.

## Offline basemaps

Evaluate PMTiles using licensed regional extracts derived from OpenStreetMap, with required attribution. Import an independently obtained local archive via a file picker; do not automatically transmit the catalog's extent to a map download service. Bundle or import a compatible style, sprite and glyph set so offline really means no network. A broad low-detail world map plus optional detailed regional packs is a proposed useful configuration. Satellite imagery and elevation packs must have explicit offline rights and provenance. Provide a blank coordinate map if no pack is installed. Do not mislabel stale imagery as current.

## Data protection rules

| Data | Default handling |
| --- | --- |
| Original photos, thumbnails, EXIF/XMP and exact GPS | Local only; never part of map requests. |
| CAD drawings, model/layer names, source geometry, control points and transforms | Local only; never send to conversion, geocoding, map or SDK diagnostic endpoints. |
| Map prints and PDFs | Compose locally; warn about sensitive destinations, printer queues and network printers. |
| Project names, tags, filenames, hashes, paths and filters | Local only. |
| Map viewport, tile coordinates, session/key and IP | Only as required for the chosen explicitly enabled provider; disclose before enabling. |
| Crash dumps, diagnostics, performance metrics and usage history | No automatic collection or transfer; local minimal operational logs only, with no photo paths or coordinates by default. |
| Exports and backups | User-initiated to a chosen local destination; warn about sensitive metadata and externally synchronized folders. |

Disable analytics SDKs, crashReporter upload, automatic update checks, remote fonts, CDN scripts, external link previews, and background fetching. App permissions default to deny, including OS geolocation; the app reads file GPS, not the computer's position. Electron renderers are sandboxed and isolated with Node disabled, strict CSP, restricted navigation/new windows, custom local media protocol, and validated IPC. Local thumbnail identifiers must not reveal arbitrary filesystem paths. Use bounded decoding and validate malformed files. Reject unsupported input without executing it.

Protect the library with OS file permissions and recommend device/full-disk encryption; the proposed initial SQLite catalog is not independently encrypted. Portable drives, caches, exports and backups also contain sensitive data. Do not put live catalog databases in synchronized folders. Removal deletes app-owned thumbnail/cache data where feasible; backups, filesystem copies and secure erasure are separate concerns.

Test offline with an egress-deny monitor on packaged applications and controlled online requests with synthetic coordinates. Inspect URLs, headers, bodies and DNS/network activity; failures include unauthorized domains, content/metadata leaks or any fallback network request in offline mode. Tests must fail closed. No real restricted images or coordinates in remote builds, tests, screenshots or support reports. A real-data local acceptance trial, if needed, requires explicit authorization and cannot send content out of the approved environment.

## Primary sources (reviewed 2026-12-02)

- [Google Map Tiles API themes](https://developers.google.com/maps/documentation/tile/2d-tiles-overview) and [policies](https://developers.google.com/maps/documentation/tile/policies).
- [Bing retirement](https://learn.microsoft.com/en-us/bingmaps/rest-services), [Azure Get Map Tile](https://learn.microsoft.com/en-us/rest/api/maps/render/get-map-tile?view=rest-maps-2026-01-01), [Azure attribution](https://learn.microsoft.com/en-us/rest/api/maps/render/get-map-attribution?view=rest-maps-2025-01-01).
- [Waze iframe](https://developers.google.com/waze/iframe) and [deep links](https://developers.google.com/waze/deeplinks).
- [OSM tile usage policy](https://operations.osmfoundation.org/policies/tiles/), [Protomaps regional basemap downloads and license](https://docs.protomaps.com/basemaps/downloads).
- [Electron security](https://www.electronjs.org/docs/latest/tutorial/security/).

Provider eligibility remains outstanding; any additional cost disqualifies a service. These references are technical inputs, not legal or confidentiality clearance.

## CAD and print controls

Explicitly disable PROJ remote grids (`PROJ_NETWORK=OFF` and context-level disable); bundle/import permitted local grids and fail closed if a required resource is missing. CAD readers must not open remote references, execute embedded code or make runtime licensing/diagnostic requests. Assess SDK activation separately; reject unapproved runtime egress. No hosted CAD conversion or PDF rendering.

Basemap display rights do not imply print rights. Track eligibility by provider and layer; unknown means blocked. Google Street View print is prohibited and other Google API reproduction rights require specific verification. Azure road/satellite print rights have attribution, screenshot alteration and usage restrictions; do not assume custom composition is authorized. Offer a permitted local or basemap-free print, chosen explicitly. See [print specification](09-map-print-and-pdf.md), [Google tile policies](https://developers.google.com/maps/documentation/tile/policies), [Azure product terms](https://www.microsoft.com/licensing/terms/product/MicrosoftAzure/all) and [PROJ settings](https://proj.org/en/stable/usage/environmentvars.html).

## Prioritized satellite printing and host isolation

The owner identifies printing satellite imagery as a major plus. Prioritize local georeferenced imagery (GeoTIFF or a prepared local tile archive) with recorded imagery license/attribution, CRS, date, coverage and resolution. Evaluate actual NAIP source data for the contiguous US and jurisdiction-specific open or licensed imagery internationally; do not assume a hosted mosaic or commercial inset has the same rights as a public dataset. The [USGS imagery guidance](https://www.usgs.gov/national-map-supporting-themes) distinguishes public-domain NAIP from commercial imagery in other areas. See [printing](09-map-print-and-pdf.md) for MapTiler limits and PDF-specific approval. Import local basemap imagery does not authorize arbitrary engineering raster overlay features (F19).

For user-performed local CAD exports from existing authorized Autodesk software, distinguish Photo Mapper's zero-egress import behavior from the independently installed author's software, licensing, sign-in, analytics and other network features. The initial viewer does not launch or depend on Autodesk. If a custom host companion is considered later, its scope, no-cost entitlement and host network behavior must be separately verified; do not assume host software is offline. No remote CAD conversion or CAD data transmission is permitted.

## Zero-cost provider gate

R18 overrides earlier provider research. Prefer local OSM-derived maps, eligible free terrain data, public-domain/open-license aerial imagery or imagery already lawfully available at no incremental cost. Do not assume public OSM tile servers are free production infrastructure. Online services remain disabled unless ongoing internal/business use and absence of any charge are documented. Do not attach a payment method or activate billable APIs for this project. Trials, promotional credits, paid overages and automatic upgrades are ineligible. On quota exhaustion or lost entitlement, stop requests and offer a local or blank map. Record current cost, license and privacy evidence before enabling each provider.
