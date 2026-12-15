# B3 online basemap: provider evidence (2026-12-06)

Evidence only; not legal advice. The zero-cost gate (dev-plan/03, R18) applies: unknown means blocked.

## OpenStreetMap standard tiles (street)

Source: [OSMF tile usage policy](https://operations.osmfoundation.org/policies/tiles/).

- No key, no charge. Best effort, no SLA, access may be blocked without notice.
- A desktop app must send its own stable User-Agent naming the app, over HTTPS, and show "© OpenStreetMap contributors" visibly.
- Honour `Cache-Control`; if unreadable, cache each tile at least 7 days. Use conditional requests (`If-None-Match`, `If-Modified-Since`) for expired tiles, and do not send `no-cache` or `Pragma: no-cache` by default.
- Only tiles the user is viewing plus modest look-ahead. Prefetch, pre-seeding, `.mbtiles` building and offline download are prohibited.
- Print rights are not established; display only.

Fit: the native tile boundary (#25) implements the app-named User-Agent, per-viewed-tile fetch, a bounded disk cache honouring `Cache-Control`, conditional requests for stale tiles, a pause after 429/403/5xx or network failure, and a fixed host. Its limit of two simultaneous requests is our own conservative choice; the policy page states no connection figure. Compliance is by design and tests, not yet observed against the live service. Fails the plan's note that public OSM is not production infrastructure, so it is acceptable only as an explicit opt-in for a single-owner internal beta.

## USGS imagery (aerial, US)

Source: the service's [REST description](https://basemap.nationalmap.gov/arcgis/rest/services/USGSImageryOnly/MapServer?f=pjson), [USGS FAQ](https://www.usgs.gov/faqs/what-are-urls-imagery-services-national-map-and-are-they-cached-or-dynamic) and [terms of use for The National Map](https://www.usgs.gov/faqs/what-are-terms-uselicensing-map-services-and-data-national-map) (read 2026-12-15).

- The details below come from the service's `?f=pjson` description and the USGS FAQ. They were not re-checked from a machine that can reach the service (blocked from the cloud environment), so treat them as unverified until then.
- Cached Web Mercator service, 256 px tiles, LOD 0 to 23. Credit text: "USDA, USGS The National Map: Orthoimagery".
- Mostly 1 m NAIP for the conterminous US (public domain as downloadable data); Alaska is 10 m SPOT under a license that blocks direct download. Imagery dates 2017 to 2021 for CONUS.
- Terms (2026-12-15): "There are no restrictions"; USGS asks for the credit "Map services and data available from U.S. Geological Survey, National Geospatial Program." Free of charge and not protected by copyright. No published request limit was found.
- Fit (#11, 2026-12-15): enabled as the default online map, keyless. Fixed host `https://basemap.nationalmap.gov`, path `/arcgis/rest/services/USGSImageryOnly/MapServer/tile/{z}/{y}/{x}`, zoom 0 to 16 (the service shows imagery to about 1:9,028; the map enlarges zoom 16 beyond that). JPEG or PNG accepted ("MIXED"). A 404 is a gap in coverage: shown as nothing, not cached, no pause. The map shows the service's own credit; Settings shows the requested acknowledgement's sources.

## EOX Sentinel-2 cloudless 2016 (satellite, worldwide)

Source: [EOX FAQ](https://cloudless.eox.at/documentation/faq), [licence page](https://cloudless.eox.at/documentation/license) and the [WMTS capabilities](https://tiles.maps.eox.at/wmts/1.0.0/WMTSCapabilities.xml) (read 2026-12-15).

- The 2016 mosaic is CC BY 4.0. The FAQ: "Commercial apps may access the free 2016 endpoint under CC BY 4.0, provided traffic is reasonable", with no published numeric limit; it recommends caching tiles on the device.
- Later years (2017 onward) are CC BY-NC-SA 4.0 or paid; EOX says paid or freemium apps do not qualify and public endpoints may not serve commercial production apps. Not used.
- No key or account is mentioned for the public endpoint. About 10 m per pixel (Sentinel-2); good for context, too soft for site detail.
- Credit: "EOxCloudless https://cloudless.eox.at by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2016)".
- Fit (#11, 2026-12-15): enabled as a choice. Fixed host `https://tiles.maps.eox.at`, layer `s2cloudless_3857` (titled "for 2016" in the capabilities), matrix set GoogleMapsCompatible, JPEG, zoom 0 to 15 (the data holds no more detail above that, so higher levels would only add traffic). Same limits and disk cache as the other sources. The capabilities list `http://` resource URLs; HTTPS is required here and is unverified from a machine that can reach the host.

## Other worldwide imagery checked (2026-12-15)

- NASA GIBS: keyless, NASA mission data CC0, but mostly hundreds of metres per pixel. Not added.
- Esri `server.arcgisonline.com` World_Imagery without a key: no clear current terms for apps. Not used. Esri's current imagery needs an account and key, which the owner ruled out.

## Not eligible

Google Map Tiles, Azure Maps and MapTiler stay excluded by the zero-cost gate (dev-plan/03).

## Consequence for the boundary

A native-only tile fetch with: explicit per-library opt-in, a fixed host and path allowlist per provider, validated z/x/y, redirects rejected, bounded response size, and no photo-derived data in any request. Local blank/graticule fallback stays and is labelled honestly.
