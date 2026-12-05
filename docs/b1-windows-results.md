# B1 Windows verification results (2026-12-05)

Owner's laptop: Windows 11 Pro for Workstations 10.0.26300, Intel Xeon W-11855M (6C/12T), Intel
UHD Graphics driving a 3840x2160 120 Hz display at 150% scaling (an NVIDIA RTX A3000 Laptop GPU is
also present). WebView2 runtime 158.0.4370.61. Head `1fa51ee`. Toolchain already installed: VS
Build Tools 2022 17.14 (MSVC 14.44, SDK 10.0.26100), Rust 1.99.1 MSVC, Node 26.13.0. No admin
prompt was needed. `tools/measure_b1.py` does not support Windows yet, so measurements were taken
with an equivalent PowerShell procedure (same bench line; process tree via `Win32_Process`).

## Results

| Check | Result |
| --- | --- |
| `npm run check` | pass (svelte-check clean, vitest 18/18) |
| `cargo fmt --check`, `clippy -D warnings`, `cargo test` | pass (8/8 before the TMPDIR-sibling test fix) |
| `tauri build --bundles nsis` | pass in 167 s; exe 4.59 MiB, NSIS installer 2.04 MiB (not run) |
| Launch to usable map | 4,230 ms first (cold WebView2 caches), then 1,286 / 1,272 / 1,228 ms |
| Frame interval, scripted pan/zoom | p50 8.3 ms, p95 8.8-8.9 ms, max 9-21 ms (about 600 frames / 5 s at 120 Hz) |
| WebGL2 / bundled worker | `webgl2=true`, `rendered=6` in every run (worker runs under `http://tauri.localhost`) |
| Memory, photo-mapper.exe + 6 msedgewebview2.exe | idle 240 MiB private bytes (465 MiB working set); 296 MiB private right after pan/zoom, 280 MiB 10 s later |
| Network | 0 TCP connections (loopback included) and 0 UDP endpoints owned by the app tree, bench and idle runs |
| Bad test profile | refused, nothing created; it was a panic abort (0xC0000409) at `1fa51ee`, now a clean exit code 2 with the message |

Working sets double-count pages shared between WebView2 processes; private bytes is the better
figure. Memory was sampled on one bench run and one idle run only.

## Finding fixed after this run

With `PHOTO_MAPPER_PROFILE` set, the library went to the test profile but WebView2 still created
its user-data folder (`%LOCALAPPDATA%\app.photomapper.desktop\EBWebView`, caches only, no library
database). The main window is now built in code and, for an isolated profile, its WebView data
directory is `<profile>\webview`. Verified on Linux (WebKitGTK data now inside the profile; nothing
app-specific under `HOME`) and re-verified on this Windows laptop at `22e56c7`: the profile holds
`library.sqlite3*` and a `webview` folder, no `app.photomapper.desktop` folder appears under
`%LOCALAPPDATA%` or `%APPDATA%`, the bench line is unchanged (launch 1,323 ms, p95 8.8 ms,
`rendered=6`), and a missing profile exits in 51 ms with code 2 and the message. The earlier
leftover folder was renamed to `app.photomapper.desktop.before-fix`, not deleted. Tauri's `data_directory` does not apply on macOS, where WKWebView keeps
its own per-app store; check `~/Library/WebKit` and `~/Library/Caches` on the next Mac run.

## Owner checks

The owner installed the NSIS build and used the app on this laptop: it works. The pre-fix cache
folder was deleted by the owner. SmartScreen wording for a downloaded unsigned installer belongs to
B4 packaging (a locally built installer carries no download mark).

## Follow-ups (not blocking B1)

- Cluster count labels can lag about a second behind a fast zoom-out: counts are DOM labels
  refreshed on `moveend`/`idle`. Refine in B3 (refresh during zoom, throttled, or local glyphs so
  MapLibre draws the counts itself).
