# B2 macOS results

No-Book (Apple M5), 2026-12-05, head `38662bc` of `claude/b2-thumbs` (all B2 slices #16–#20),
following [b2-native-verification.md](b2-native-verification.md). Synthetic photos and a temporary
profile only; both were deleted afterwards.

## Checks and build

| Check | Result |
| --- | --- |
| `npm ci`, `npm run check` | pass: svelte-check 0 errors / 0 warnings, vitest 23/23 |
| `cargo fmt --check`, `clippy --all-targets -D warnings` | pass |
| `cargo test` | 45 passed, 0 failed |
| `npx tauri build` | pass; `Photo Mapper.app` 5.1 MiB (B1: 4.6 MB) |
| `measure_b1.py` (fixtures, 3 runs) | p50 17 ms, p95 18 ms, max 19 ms, webgl2; launch-to-map 2,860 ms first, 983 ms median; idle footprint 174 MiB; 0 internet sockets |

## Import through the native picker (owner)

- The macOS picker opened with the JPEG/PNG filter; 12 files selected.
- Summary: *Import finished for 12 selected files. 10 new photos added. 1 duplicate skipped. 1 file
  could not be imported. 10 photos in the library, 8 with a location.* "Files not imported (2)".
- The picker returned `copy-of-north-east.jpg` before `north-east.jpg`, so the copy was kept and the
  original reported as the duplicate. Identical bytes are one photo either way; the step list now
  allows either name.
- List **Photos**, 8 of 8, note *Not on the map: 2 photos without a usable location.* Map: 8 points
  (two clusters of two, four singles).
- Previews: 2 cached (the two selected photos), 0 containing EXIF. `turned.jpg` (orientation 6) is
  213×320 portrait with the red block top right; an orientation-1 photo is 320×213 with red top left.

## Restart with a moved original

`south-west.jpg` renamed, app restarted on the same profile: list 7 of 7, note *Not on the map: 2
photos without a usable location; 1 photo whose original is missing.* The flag on the kept
north-east file persisted.

## Library check (`b2_check`, after restart)

Schema 2; 10 photos. `south-west.jpg` `file=missing`; `zero.jpg` 0,0; southern and western
coordinates negative; `turned.jpg` orientation 6; `no-location.jpg` and `plain.png` `gps=absent`;
UTC `2024-06-01T12:30:05Z` on all JPEGs; `plain.png` has no capture time; one flagged photo.

## Not covered

Gatekeeper on a downloaded copy (B4). The large-import benchmark.
