# B1 macOS verification results (2026-12-05)

Owner's Mac: Apple M5, macOS 27.0.1, built-in Retina display (2880x1864, 60 Hz assumed from the
frame floor; refresh not reported by system_profiler). Head `670b388` for the measured build;
`f13addb` adds only a test fix. Toolchain: rustc 1.100.1, Node 22.23.5, Tauri 2.13.0, Command Line
Tools without full Xcode. Steps: `docs/b1-native-verification.md`.

## Automated

| Check | Result |
| --- | --- |
| `npm run check` | pass (svelte-check clean, vitest 18/18) |
| `cargo fmt --check`, `clippy -D warnings` | pass |
| `cargo test` | 8/9 at `670b388`; the failure was a test assuming `$TMPDIR/../x` did not exist (it does on this Mac), fixed in `f13addb` |
| `tauri build --bundles app,dmg` | pass; binary 4.5 MiB, .app 4.6 MB, .dmg 2.4 MB |
| Launch to usable map | 1,811 ms cold, then 830 and 733 ms |
| Frame interval, scripted pan/zoom | p50 17 ms, p95 18 ms, max 20-22 ms (299 frames / 5 s) |
| Memory, app + WebKit GPU/WebContent/Networking | idle 173 MiB phys_footprint (204 MiB RSS); ~320 MiB footprint right after pan/zoom, ~193 MiB 10 s later |
| WebGL2 / bundled worker | `webgl2=true`, `rendered=6` in all runs |
| Open internet sockets after load | 0 (lsof snapshot; not full egress proof) |

Safari's WebKit helpers were running; only helpers started after the app launched were counted.

## Manual (owner)

All nine checks pass: map clicks, list keyboard use, flag persistence across relaunch, resize and
full screen, Light/Dark following macOS, the 5-second test result, Wi-Fi off, bad test profile
refused with nothing created (run from the command line), and launching the app from the .dmg.

The .dmg was built locally and so carries no quarantine flag; Gatekeeper's warning for a downloaded
unsigned build is still to be checked in B4 packaging.

Windows verification is still open.
