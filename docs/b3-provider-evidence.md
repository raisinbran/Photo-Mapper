# B3 online basemap: provider evidence (2026-12-06)

Evidence only; not legal advice. The zero-cost gate (dev-plan/03, R18) applies: unknown means blocked.

## OpenStreetMap standard tiles (street)

Source: [OSMF tile usage policy](https://operations.osmfoundation.org/policies/tiles/).

- No key, no charge. Best effort, no SLA, access may be blocked without notice.
- A desktop app must send its own stable User-Agent naming the app, over HTTPS, and show "© OpenStreetMap contributors" visibly.
- Honour `Cache-Control`/`ETag`; if unreadable, cache each tile at least 7 days.
- Only tiles the user is viewing plus modest look-ahead. Prefetch, pre-seeding, `.mbtiles` building and offline download are prohibited.
- Print rights are not established; display only.

Fit: honourable by a native tile boundary with an app-named User-Agent, per-viewed-tile fetch, a bounded disk cache and a fixed host. Fails the plan's note that public OSM is not production infrastructure, so it is acceptable only as an explicit opt-in for a single-owner internal beta.

## USGS imagery (aerial, US)

Source: the service's [REST description](https://basemap.nationalmap.gov/arcgis/rest/services/USGSImageryOnly/MapServer?f=pjson) and [USGS FAQ](https://www.usgs.gov/faqs/what-are-urls-imagery-services-national-map-and-are-they-cached-or-dynamic).

- Cached Web Mercator service, 256 px tiles, LOD 0 to 23. Credit text: "USDA, USGS The National Map: Orthoimagery".
- Mostly 1 m NAIP for the conterminous US (public domain as downloadable data); Alaska is 10 m SPOT under a license that blocks direct download. Imagery dates 2017 to 2021 for CONUS.
- Not found: any statement of service usage limits, quota, or terms for programmatic tile use. Unknown means blocked until confirmed.

## Not eligible

Google Map Tiles, Azure Maps and MapTiler stay excluded by the zero-cost gate (dev-plan/03).

## Consequence for the boundary

A native-only tile fetch with: explicit per-library opt-in, a fixed host and path allowlist per provider, validated z/x/y, redirects rejected, bounded response size, and no photo-derived data in any request. Local blank/graticule fallback stays and is labelled honestly.
