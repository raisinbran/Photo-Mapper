# Synthetic test photos

Every native check and test that needs photos uses the shared generator,
`src-tauri/examples/b2_fixtures.rs`. **Do not hand-build photos** (a script of your own, a
Python EXIF writer, copies of real pictures). Hand-built photos cost whole runs in the past: a
wrong EXIF tag looked like an app bug. If you need a shape the generator lacks, add a named set to
it in a PR. All images are generated blocks with invented positions; none comes from a camera.

```sh
cd src-tauri
cargo run --example b2_fixtures -- <empty folder> --set <name>   # write a set, then verify it
cargo run --example b2_fixtures -- <folder> --verify --set <name> # re-check an existing folder
```

Without `--set`, `b2` is used, so older instructions still work. Writing a set always ends with a
verify pass; `--verify` alone writes nothing. Verify re-reads each file with the app's own metadata
reader (the one the importer uses) and compares position (to within one half-step of the EXIF encoding), GPS state, orientation, size, camera and
UTC capture time with what the set promises. It prints the mismatches and exits 1 if there are any.
Run it before blaming the app for a surprising import result.

| Set | Files | Use |
| --- | --- | --- |
| `b2` | 13 | The original import check: four hemispheres, 0,0, a rotated photo, a PNG, a duplicate, a fake `.jpg`, a `.txt`. Counts in `docs/b2-native-verification.md`. |
| `import-60` | 60 | 50 with a location, 10 without; two camera models; 600x400 pictures. |
| `import-500` | 500 | The mixed 500-file import: 438 photos with a location, 32 without, 10 unusual names (spaces, accents, CJK, Cyrillic, emoji, mixed-case extensions), 10 exact duplicates, 5 JPEGs cut off at 60 percent and 5 text files named `.jpg`. Into an empty library: 480 added (448 with a location), 10 duplicates skipped, 10 not imported. 3000x2000 pictures, so an import can be cancelled part-way; use `--release`. |
| `bulk-10000` | 10,000 | Three cameras, random positions, tiny pictures. About 15 seconds to write and verify on a laptop. |
| `names` | 13 (12 on macOS) | A 145-character name, spaces, `&`, `#`, parentheses, NFC and NFD accents, CJK, Cyrillic, emoji, `.JPG`, `.jpeg`, and one read-only file. macOS folds NFC and NFD names into one file, so the NFD twin is skipped there. |
| `truncated` | 12 | 5 whole JPEGs, 5 JPEGs cut off at 60 percent of their bytes with the EXIF intact, one text file named `.jpg`, one `.txt` (hidden by the import dialog's filter). The importer refuses cut-off files (#214), so the 11 files the dialog offers give 5 added and 6 not imported; a test runs the importer on the set. |
| `export-cancel` | 40 | 4 MiB each (160 MiB), so an import or export can be cancelled part-way. |
| `places` | 6 | Named places for the desktop checks: three in central Paris, two either side of the 180° meridian at Taveuni (Fiji, +179.95 and −179.95), one in Yosemite Valley. |
| `town-1000` | 1,000 | Full-size 4000x3000 photos over a town-sized area (about 2 km across), for map readiness during a large import and stopping a large export. About 325 MB; a few minutes to write and verify. |
| `workflow-40` | 41 | The full-workflow check: 40 photos at 1200x800, 30 with a location, and `broken.jpg`, cut off at 60 percent, which the importer refuses. |

Notes:

- Sets are deterministic (fixed seeds), so two machines produce the same photos.
- The folder must be empty, and a name collision fails loudly instead of overwriting. Delete a set with the usual tools; on Windows clear the read-only flag
  of `read-only.jpg` first.
- Use an isolated profile (`PHOTO_MAPPER_PROFILE`), never a real library.
- `cargo test` runs the generator's tests: each small set is written and verified, and a wrong
  file must be reported.

## Synthetic CAD drawings

Checks that need Civil 3D-style drawings use `src-tauri/examples/cad_fixtures.rs`, not real
exports, which can hold proprietary work (owner decision, 2026-12-19).

```sh
cd src-tauri
cargo run --example cad_fixtures -- <empty folder>            # write the set, then verify it
cargo run --example cad_fixtures -- <folder> --verify          # re-check an existing folder
```

| File | What it holds |
| --- | --- |
| `c3d-alignments-metric.xml` | LandXML 1.2 in metres, EPSG 32610 hint: two alignments with lines, clothoid spirals (straight to curve and back), circular curves both ways, a reverse curve and a station equation. |
| `c3d-alignments-ussurveyfeet.xml` | The same layout in US survey feet, EPSG 2227 hint. |
| `c3d-site-feet.dxf` | ASCII DXF in feet with Civil 3D-style layers: a road centreline with a bulged (arc) segment, a closed property line, a manhole block nested in a structure block (inserted three times) and a contour line. |
| `c3d-site-unitless.dxf` | The same plan with no unit in its header, so the app reads it as unitless and offers its DXF unit override. |

Every number is invented; nothing comes from Autodesk software. Verify reads each file with the
app's own readers and compares the drawn points with the true path worked out in the generator by
its own integration (within 1 mm), plus units, layers, rings, the arc radius and the bounds.
`cargo test` runs the generator's tests, including one that breaks a spiral and expects verify to
notice.
