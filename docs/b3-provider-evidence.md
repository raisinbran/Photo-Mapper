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
- Mostly 1 m NAIP for the conterminous US (public domain as downloadable data); Alaska is 10 m SPOT provided for viewing only, which the service description says "will not be available for direct download from the National Map due to license restrictions". Imagery dates 2017 to 2021 for CONUS.
- Display versus data: the app shows the map service's tiles and does not download source datasets. The general terms above cover using the public map service; the Alaska download restriction is about the underlying SPOT data, so it does not limit viewing but does mean nothing here may be described as freely downloadable imagery for Alaska.
- Terms (2026-12-15): "There are no restrictions"; USGS asks for the credit "Map services and data available from U.S. Geological Survey, National Geospatial Program." Free of charge and not protected by copyright. No published request limit was found.
- Fit (#11, 2026-12-15): enabled as the default online map, keyless. Fixed host `https://basemap.nationalmap.gov`, path `/arcgis/rest/services/USGSImageryOnly/MapServer/tile/{z}/{y}/{x}`, zoom 0 to 16 (the service shows imagery to about 1:9,028; the map enlarges zoom 16 beyond that). JPEG or PNG accepted ("MIXED"). USGS is the only source that covers part of the world, so only its 404 is reported as a missing tile (not cached, no pause). When it does, the map shows one neutral line for the current view: the service sent no imagery for part of it, and it covers the US only. It does not claim the view is outside coverage, because a 404 may also be a fault. **Unverified:** whether USGS answers outside its coverage with a 404 or with a blank image; the ignored live test prints what it sends for a tile over Paris. Until that is recorded here, the gap handling is by design only. Credit (#196, 2026-12-16): the map, Settings and printed pages show the service's own credit followed by the acknowledgement USGS asks for: "USDA, USGS The National Map: Orthoimagery. Map services and data available from U.S. Geological Survey, National Geospatial Program." The service's credit names USDA, whose NAIP photos it serves; the acknowledgement is what the terms request. Both are kept, rather than one replacing the other, and together they are shorter than the EOX credit, so they fit the page's credit lines.

## EOX Sentinel-2 cloudless 2016 (satellite, worldwide)

Source: [EOX FAQ](https://cloudless.eox.at/documentation/faq), [licence page](https://cloudless.eox.at/documentation/license) and the [WMTS capabilities](https://tiles.maps.eox.at/wmts/1.0.0/WMTSCapabilities.xml) (read 2026-12-15).

- The 2016 mosaic is CC BY 4.0. The FAQ: "Commercial apps may access the free 2016 endpoint under CC BY 4.0, provided traffic is reasonable", with no published numeric limit; it recommends caching tiles on the device.
- EOX's FAQ and its year-by-year licence table (https://cloudless.eox.at/license-non-commercial, read 2026-12-15) name 2018 onward as CC BY-NC-SA 4.0 (non-commercial) or paid; EOX says paid or freemium apps do not qualify for those and public endpoints may not serve commercial production apps. The table has no separate 2017 entry, so a 2017 layer's eligibility is unverified. Only the 2016 layer is used.
- No key or account is mentioned for the public endpoint. About 10 m per pixel (Sentinel-2); good for context, too soft for site detail.
- Credit: the licence table's own line for the 2016 layer, "EOxCloudless https://cloudless.eox.at by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2016 & 2017)", which names data from both years. The app shows it on the map and in Settings with "CC BY 4.0".
- Fit (#11, 2026-12-15): enabled as a choice. Fixed host `https://tiles.maps.eox.at`, layer `s2cloudless_3857` (titled "for 2016" in the capabilities), matrix set GoogleMapsCompatible, JPEG, zoom 0 to 14 (the FAQ gives zoom 0 to 14 for the Web Mercator mosaic, which holds no more detail; the map enlarges zoom 14 beyond that). Same limits and disk cache as the other sources. The worldwide mosaic has no gaps, so a 404 from EOX is reported as a failure, not shown as empty map. **Unverified:** the layer, matrix set and URL template are read from a stored copy of the capabilities, which list `http://` resource URLs; HTTPS, the exact template and zoom 14 have not been fetched from a machine that can reach the host. The ignored live test checks zoom 10 and zoom 14 for each source.

## Other worldwide imagery checked (2026-12-15)

No eligible higher-resolution worldwide option has been identified under the no-account, no-key, no-paid-service constraints. Not finding one does not prove none exists.


- NASA GIBS: keyless, NASA mission data CC0, but mostly hundreds of metres per pixel. Not added.
- Esri `server.arcgisonline.com` World_Imagery without a key: no clear current terms for apps. Not used. Esri's current imagery needs an account and key, which the owner ruled out.

## Google embed, Esri and MapTiler (2026-12-15, owner decisions)

The owner decided (2026-12-15) that use is personal and non-commercial, that Esri may be offered as an optional source with the owner's own free key, and that Google Maps should be an embed working as the map window. The security policy gets one `frame-src` entry, `https://www.google.com/maps`, for that.

- **Google embed.** Google's Geo Guidelines: "If you simply need to embed a Google map on your website, you don't need our permission"; "You may annotate our maps with additional information – like points, lines, or labels"; maps "must not significantly alter how Google Maps … would look online"; "Don't remove, obscure, or crop out the attribution". The app uses the keyless embed page, which needs no key or billing account (the documented Maps Embed API is free but needs a billing account, so it is not used). The Google Maps Platform terms (3.2.3) bar export outside the Services and use with or near non-Google maps; they are written for API customers, and Google imagery is never mixed with another map's tiles. Printing it is covered under "Printing map imagery" below. Google Earth's terms say it "may not be embedded online or in apps", so it is not offered.
- **Esri World Imagery (own key).** Esri's Location Platform agreement: "“Customer” means you"; 3.1(d)(6)(A) allows caching as the HTTP headers allow; (B) allows static output such as PDF "in an unalterable final form"; (d)(1) bars redistributing to third parties. Esri's licensing help asks for a token "for all ArcGIS location service requests". "Pay-as-you-go is turned off by default for new accounts"; enabling it needs a payment method, which the owner must never add. Credit: "Powered by Esri" plus "Esri, Vantor, Earthstar Geographics, and the GIS User Community".
- **MapTiler satellite (own key).** MapTiler's terms: 1.2, the Free plan is "limited to non-commercial use"; 5.7 allows a temporary single-user cache; 5.3 and 6.2 give print and export rights only on paid plans. The Free plan needs the MapTiler logo linking to maptiler.com and "© MapTiler © OpenStreetMap contributors".
- **Checked and not used:** Bing Maps (its pages now point to Azure Maps, which needs a subscription), Apple MapKit JS (needs a paid developer account), Esri's Map Viewer embed (needs an ArcGIS account) and Google Earth (terms bar embedding). OpenStreetMap is already served as tiles. So only Google needs the frame exception.

## Printing map imagery (2026-12-16)

The owner asked (2026-12-15) for every map to go into the app's PDFs where the terms allow. Terms read on 2026-12-15 and 2026-12-16:

- **USGS:** public domain, "no restrictions". Printed, with its credit.
- **EOX 2016:** CC BY 4.0. Printed, with its credit.
- **OpenStreetMap tiles:** the copyright page asks for credit "depending on whether you have created a browsable map, a printed map or a static image" and, "In media where links are not possible (e.g. printed works), please include the full URL on the page", so the printed credit carries `https://www.openstreetmap.org/copyright`. The tile policy does not mention printing. It defines bulk downloading as "any pre-emptive fetching of tiles other than those a user is actively viewing" and bars "Automated scans across wide bounding boxes, especially at high zoom (z≥14)". A print is fetched when the person asks for it, for the area they set up, so it is not pre-emptive; to stay clear of a wide scan, a file asks OpenStreetMap for at most 250 tiles and a large area prints at a coarser zoom.
- **Esri World Imagery (own key):** the Location Platform agreement allows static output such as PDF "in an unalterable final form" for the customer. Printed, with "Powered by Esri" and the imagery credit.
- **MapTiler (own key):** Cloud terms 1.2, "Usage of the Free Plan is limited to non-commercial use and research & development for commercial products applications"; 5.3 Limited Prints, "To produce printed maps for an internal purpose (e.g. company flyers) with a maximum size of A4 at 300 DPI" "with a maximum print circulation as defined by the limits of the selected Subscription"; 6.2, "Unless otherwise agreed in writing with MapTiler, it is prohibited to export map content for usage outside the Service." The pricing page leaves "Map printing" empty for Free and gives "10 prints per month" for Flex and "Custom prints" for Custom. So the Free plan clearly has no print allowance: the print window asks the person to say their plan includes printing, native code refuses MapTiler without that and above A4 (Letter is taken as within A4: smaller in area, 6 mm wider), and prints at 200 DPI. The monthly count is the person's to keep.
- **Own source:** printed with the credit the person entered; the person said they have the right to use it.
- **Google embedded maps:** printed by capturing the app's own window (owner instruction, 2026-12-15: fix the PDF issue for all map providers). Google's Geo Guidelines, read on 2026-12-16: "You may print Google Maps content for non-commercial or personal use"; screenshots are allowed ("capture a screenshot from Google Maps"); "If using screenshots of our imagery outside of direct embeds, include the standard attribution as it appears in the image"; "You may not move the attribution away from the content"; "the text of your attribution must say the name "Google" and the relevant data provider(s)"; "Street View imagery may not be used for any print purposes." The owner says use is non-commercial (2026-12-15). So the page carries Google's credit once, over the bottom right of the page's map: the credit line as captured from the foot of Google's map (which names the providers) with the name "Google" typed beside it, and nothing similar in the footer (owner instruction, 2026-12-18: credits in one place only, the map's bottom right). Where a page's views show different credit lines, every different line is printed side by side in that one corner credit row, no taller than a single line (a repeated line once; scaled to the map's width; only where that would shrink it below 60% of natural size are the narrowest lines left off, which could omit a provider). The app cannot read the names in the captured picture, so it does not shorten or merge them: shortening would alter the credit "as it appears in the image" and could drop a provider name. Street View is never shown. The earlier reading above of the Google Maps Platform terms (3.2.3, no export) is for API customers with a key; the app uses the keyless embed page, not the Platform APIs, and the capture uses only Google's imagery, never mixed with another map's tiles. **Not read:** the Google Maps/Google Earth Additional Terms of Service page, which could not be fetched from the cloud machine (rate limited twice); the owner may want to read it.

## Not eligible

Google Map Tiles and Azure Maps stay excluded: both need a billing account or subscription.

## Consequence for the boundary

A native-only tile fetch with: explicit per-library opt-in, a fixed host and path allowlist per provider, validated z/x/y, redirects rejected, bounded response size, and no photo-derived data in any request. Local blank/graticule fallback stays and is labelled honestly.
