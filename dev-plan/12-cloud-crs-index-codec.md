# Additional Phase 0 cloud evidence — 2026-12-03

Executed locally in the cloud container after approval and merge of the planning baseline (main dd1f68e26802d8639a31ad764b052b8b0a30c688). Linux x86_64, Python 3.13.5, NumPy 2.3.5, pyproj 3.7.2/PROJ 9.5.1, SQLite 3.46.1. All inputs are fabricated or published control examples; no confidential data. PROJ_NETWORK=OFF and the PROJ network API disabled.

## CRS and registration

The [published LINZ NZGD1949 to NZGD2000 distortion-grid examples](https://www.linz.govt.nz/guidance/geodetic-system/understanding-coordinate-conversions/geodetic-datum-conversions/transformations-nzgd1949-nzgd2000/geodetic-datum-transformation-examples-nzgd1949-nzgd2000) supply three independent expected values. The default pyproj grid search lacked the best operation. Adding the installed legacy NTv2 grid directory made NZGD49 to NZGD2000 (3) available. Actual grid SHA-256: 116d54c9ad2f7082610d887439106bac23d2df364b48506acf6c82ca8b5aba1d. PROJ's alternative grid name is nz_linz_nzgd2kgrid0005.tif; it resolves the installed legacy resource.

| Check | Result |
| --- | --- |
| Three published control residuals | 0.000050, 0.000059, 0.000089 m; all below 0.01 m |
| Best operation without/with local grid | unavailable/available |
| Reversed axis test | error as expected |
| Area check | all three NZ points accepted; Europe point excluded |
| Unit metadata | EPSG:2227 US survey foot; EPSG:2193 metre |
| Six noisy synthetic control pairs | 0.03748 m RMS residual |
| Three independent held-out points | 0.02150 m maximum error |
| Injected 5 m control outlier | 3.08035 m maximum residual; exceeds proposed 0.5 m threshold |

These are numerical checks against published examples, not surveying accuracy. PROJ states 0.2 m operation accuracy; [LINZ explains](https://www.linz.govt.nz/guidance/geodetic-system/understanding-coordinate-conversions/geodetic-datum-conversions/transformations-nzgd1949-nzgd2000/distortion-grid-transformations-nzgd1949-nzgd2000) that actual datum accuracy is spatially and temporally variable. The code checks availability, a sample axis error, area and unit metadata; it is not a production CRS wizard, comprehensive wrong-unit rejection, or robust outlier-fitting algorithm. Do not silently choose a lower-accuracy fallback when the best required grid is missing.

## Spatial indexing

In-memory SQLite R-trees, 100,000 synthetic line bounding boxes, 10,000 photo records with camera and day fields, 1,000-record plotted subset. 120 seeded viewport queries with metadata filtering, candidate retrieval and exact float64 bounds recheck; all matched independently computed reference sets.

| Metric | Observed |
| --- | ---: |
| Index/table population | 690 ms |
| Query/fetch/exact recheck p50 | 0.988 ms |
| p95 | 1.843 ms |
| Maximum | 6.770 ms |
| Max CAD candidates | 1,166 |
| Max photo matches | 24 |
| Database pages | 6,045,696 bytes |
| Whole process peak RSS | 121,616 KiB |

The first test incorrectly assumed raw R-tree results always matched exact double-precision bounds. It failed because one CAD candidate was an outward-rounded false positive. After correcting the exploratory harness to recheck exact bounds, 120/120 queries passed, with no missing expected results. [SQLite documents the rounding](https://sqlite.org/rtree.html#roundoff_error). Use the R-tree as a candidate index and retain original double-precision positions/bounds for exact filtering; for CAD this still tests bounds, not exact segment intersection. The measured in-memory index is promising but does not prove 10,000 real photo imports, decoding, thumbnails, disk I/O, Electron/MapLibre rendering, map FPS or full application response time. Test those separately.

## Imagery source and reproduction rights

- [USGS National Map supporting themes](https://www.usgs.gov/national-map-supporting-themes) identifies conterminous-US NAIP orthoimagery as public domain, but distinguishes commercial-source coverage elsewhere. [USGS NAIP archive](https://www.usgs.gov/centers/eros/science/usgs-eros-archive-aerial-photography-national-agriculture-imagery-program-naip) documents acquisition from 2003 onward, standard 0.6 m GSD from 2018 (some 0.3 m), and EarthExplorer GeoTIFF/JPEG2000 download. [USGS download overview](https://www.usgs.gov/the-national-map-data-delivery/gis-data-download) identifies the account/download route; [USGS no-charge download statement](https://www.usgs.gov/media/before-after/agriculture-s-changing-footprint-brookings-sd) confirms availability without a purchase. Select an individual NAIP asset and verify its acquisition date, resolution, metadata, rights and source credit before using it in a printable PDF; do not infer rights for a commercial mixed mosaic.
- International example: [LINZ Data Service](https://www.linz.govt.nz/products-services/data/linz-data-service) offers free open-licensed New Zealand aerial data. Its [specific imagery attribution guidance](https://www.linz.govt.nz/products-services/data/licensing-and-using-data/attributing-elevation-or-aerial-imagery-data) lists the layer Auckland 0.125m Urban Aerial Photos (2010-2011), with Auckland Council as licensor, CC BY 4.0 reuse. Use the exact layer URL, licensor, license and capture date in print attribution. This is an example, not a global imagery solution.
- [OpenStreetMap licensing](https://www.openstreetmap.org/copyright/attribution-guide) allows ODbL-derived map data with required attribution/license notice; [OSMF tile policy](https://operations.osmfoundation.org/policies/tiles/) expressly excludes bulk/offline tile harvesting from the standard tile endpoint. Use licensed local datasets/archives rather than scraping public tiles.

These official pages establish plausible lawful local printable imagery paths, not actual asset acquisition or a live adapter approval. Cloud hostname resolution failed for GitHub, the PROJ CDN and the USGS National Map bucket. No real raster was downloaded, georeferenced or printed in this run. The previously tested fabricated-raster PDF remains a separate proof. A local asset-specific download and print check remain open.

## Image decoding and metadata trial

Pillow 12.3.0, Linux x86_64. The trial wrote 500 fabricated 96 x 64 RGB images in a newly allocated temporary directory, reopened actual embedded EXIF and generated previews. No photographs from a library were used.

| Format | Located | Missing GPS | Invalid GPS | Result |
| --- | ---: | ---: | ---: | --- |
| JPEG | 75 | 25 | 25 | PASS |
| PNG | 75 | 25 | 25 | PASS |
| WebP | 75 | 25 | 25 | PASS |
| TIFF | 75 | 25 | 25 | PASS |

The located fixtures covered north/east, south/west and valid zero coordinates. Position error was below 1e-6 degrees. Missing GPS and out-of-range latitude were distinguished and remained unlocated. Camera make/model, EXIF capture date and the explicit UTC offset survived the write/read cycle. Rotated preview dimensions and an asymmetric red marker were checked; all 500 original SHA-256 hashes stayed unchanged. A corrupt JPEG was rejected. Median metadata/decode/preview time was 0.447 ms; p95 0.640 ms; maximum 3.239 ms. These tiny fixtures establish basic codec/metadata behavior, not production import throughput, full-resolution memory usage, diverse real-camera EXIF, timezone ambiguity, malformed metadata security, persistent thumbnails or installed-platform support.

TIFF decoded orientation during load on this version of Pillow and cleared the orientation tag. JPEG, PNG and WebP retained the tag until preview transformation. Use decoder-aware orientation handling and check actual pixels, not just a metadata tag. TIFF writing succeeded with serialized EXIF bytes; the first exploratory attempt using the unbound EXIF object failed. Do not infer general TIFF variant compatibility.

HEIC/HEIF remains unverified. The installed libheif 1.19.8 exposed a libde265 HEVC decoder but no HEVC encoder; synthetic HEIC creation returned code 5. The Pillow HEIF plugin was absent. No actual HEIC fixture was available for this run. Obtain an authorized synthetic or redistributable fixture, then independently verify pixels, orientation, GPS and metadata on target platforms and review the codec licensing before selection. Do not treat decoder registration as successful file import.

## Reproduction

The exact tested sources are [cloud_crs_index_trial.py](feasibility/cloud_crs_index_trial.py) (blob a84e307741aa05254e07131b36efe6625bb89567) and [photo_codec_trial.py](feasibility/photo_codec_trial.py) (blob b073e6791aee607103962d57be0b3abdae5329a3). The first uses the existing Linux NTv2 grid and deliberately checks the starting grid-availability condition; it is optional and environment-specific. The second uses the pinned Pillow dependency and isolated temporary files. Run normal Python with assertions enabled.

```sh
python3 dev-plan/feasibility/photo_codec_trial.py
python3 dev-plan/feasibility/cloud_crs_index_trial.py
```

A second CRS/index execution passed all 120 queries, with index build 640 ms and p95 1.282 ms. Timings are variable, not release acceptance thresholds. No production code or runtime dependency selection is implied by these exploratory scripts.

## Next decisions

This supports further evaluation of D07 (JPEG, PNG, WebP and TIFF local decoding), D08 (indexed filtering), D10 (offline datum transforms and held-out controls), and D11 (eligible imagery). The actual Autodesk export, target-platform package, existing-software trial, real imagery composition, interactive map rendering and OS print remain open. Issue #5 tracks the remaining spatial and imagery work. Issue #6 tracks owner decisions. Do not infer full Phase 0 completion.
