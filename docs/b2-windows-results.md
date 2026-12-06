# B2 Windows results

BCHEN-W10 (Windows 10, MSVC toolchain from the B1 run), 2026-12-05, head `1da4f3c` of
`claude/b2-thumbs` (all B2 slices #16–#20), following
[b2-native-verification.md](b2-native-verification.md). Synthetic photos and a temporary profile
only; both were deleted afterwards.

## Checks and build

| Check | Result |
| --- | --- |
| `npm ci`, `npm run check` | pass: svelte-check 0 errors / 0 warnings, vitest 23/23 |
| `cargo fmt --check`, `clippy --all-targets -D warnings` | pass |
| `cargo test` | 42 passed, 0 failed (3 tests are Unix-only and do not build on Windows: two import tests, for a linked file and ':' in a name, and one profile test) |
| `npx tauri build` | pass; `photo-mapper.exe` 5.19 MiB (B1: 4.59 MiB), NSIS installer 2.04 MiB |

## Import through the native picker (owner)

- The owner imported the 12 visible files through the Windows picker. The library then held 10
  photos; as on macOS, the picker handed over `copy-of-north-east.jpg` first, so the copy was kept.
- The owner confirmed the summary read 10 added, 1 duplicate skipped and 1 file not imported, and
  that a preview appeared when selecting `turned.jpg` (its orientation was not noted). The cached
  previews: 2 cached, 0 containing EXIF; `turned.jpg` is stored with orientation 6. Preview rotation
  itself is verified on macOS and by the Rust tests.

## Restart with a moved original

`south-west.jpg` renamed, app restarted on the same profile: list **Photos**, 7 of 7, note *Not on
the map: 2 photos without a usable location; 1 photo whose original is missing.* Map: 7 points.
The flag on the kept north-east file persisted.

## Library check (`b2_check`, after restart)

Schema 2; 10 photos. `south-west.jpg` `file=missing`; `zero.jpg` 0,0; southern and western
coordinates negative; `turned.jpg` orientation 6; `no-location.jpg` and `plain.png` `gps=absent`;
UTC `2024-06-01T12:30:05Z` on all JPEGs; one flagged photo; cached previews 2, containing EXIF 0.

## WebView2 data

The isolated profile held its own `webview` and `thumbs` folders. No folder for the app identifier
under `%LOCALAPPDATA%` or `%APPDATA%` was created or modified during this run (the only matches
date from an earlier run that morning).
