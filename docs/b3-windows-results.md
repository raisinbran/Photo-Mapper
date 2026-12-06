# B3 Windows results (BCHEN-W10, 2026-12-06)

Build: branch `claude/b3-scope-toggle-fit` at 0a61b52 (main's code plus the scope toggle fit fix, PR
#36), `npx tauri build --no-bundle`. Windows x64, WebView2 (msedgewebview2), WebGL2 through ANGLE on
Intel UHD (D3D11). Isolated temporary profiles with synthetic photos only.

## Measurements

`tools/measure_b1.py` has no Windows path (it needs process groups, `/proc` and `strace`), so a
throwaway harness with the same environment variables (`PHOTO_MAPPER_PROFILE`,
`PHOTO_MAPPER_FIXTURES`, `PHOTO_MAPPER_BENCH=1`) and the same `[pm-metrics]` line was used and then
deleted. Three runs per size. Points confirmed in every run; WebGL2 true; 6 rendered features.

| Photos | Frame p50 | Frame p95 | Max frame | Launch to map | Working set / private after pan/zoom | 10 s later |
| --- | --- | --- | --- | --- | --- | --- |
| 1,000 | 8.3 ms | 8.7–8.8 ms | 9.2–9.8 ms | 1,527–1,617 ms (median 1,602) | 532–547 / 308–312 MiB | 509–524 / 285–289 MiB |
| 10,000 | 8.3 ms | 8.7–8.9 ms | 9.9–10.1 ms | 1,623–1,688 ms (median 1,652) | 561–567 / 337–344 MiB | 542–545 / 318–321 MiB |

The 8.3 ms frame interval means the display refreshes at about 120 Hz. Memory is the app plus its
WebView2 helper processes; Windows has no PSS, so these figures are not comparable with the Linux
and macOS ones. Open sockets were not measured (no `strace` or `lsof` on Windows). The frame target is
33 ms.

## Interactive checks (computer use, 1,000 synthetic photos)

| Check | Result |
| --- | --- |
| Hover a single marker | Card "No preview" with the file name. |
| Hover a stack of six | Card "6 photos at this spot"; click opens the stack list (Fixtures 0004–0009). |
| Escape; move away | Escape hides the hover card and the stack popover; moving away hides the card. |
| Hover or click a cluster bubble | No card; click zooms in (as designed). |
| Online maps on | Real OpenStreetMap tiles drew under the markers; credit visible bottom right. |
| Click the credit | Opened https://www.openstreetmap.org/copyright in Microsoft Edge, the default browser. |
| Clear cached map tiles | "No cached map tiles to delete." before tiles loaded; "Deleted 16 cached map tiles (0.5 MiB)." after. |
| 1,280×720 and about 1,000 px wide, light and dark | Map, list column and Settings render without clipping. The "All / In current view" toggle fits on one line at every size (the fix under test). |
| Hover card near the right edge, light and dark | Card shifted left and stayed inside the map. |

Window sizes were set with the Win32 API (client area 1,280×720 and 1,000×720 CSS px) and the theme
with the app's own Theme select. No Windows settings were changed.

## Findings and limits

- Cosmetic: the Settings online-map help text wraps in a column of about 370 px inside a wider card,
  and the licence address breaks mid-word. Not fixed here.
- The launches were from a script (`Start-Process`), so SmartScreen, Smart App Control and WebView2
  behaviour on a double-click launch is untested. None appeared on the scripted launches.
- **Unintended non-isolated launch.** A computer-use `open_application` call started a second copy
  of this build for about 30 seconds without the temporary-profile environment variable. At this
  build, startup with no profile variable automatically opens or creates the default profile's
  SQLite library (`lib.rs` `open_library`, `db.rs` `Store::open`), which sets WAL mode and runs the
  schema migrations; it seeds no fixture photos into a non-isolated profile. So, whether or not a
  person touched anything, the following may have happened to the regular profile: the profile
  folder and library file were created if absent, or an existing library was opened and, if it was
  on an older schema, migrated to the current one, with WAL side files created. It is unknown
  whether startup reached that point before the process was killed, and which of those happened if
  so. What is known from the session: no photo import was started (one Import click opened a file
  dialog that was cancelled), no photos were deleted or edited, and no library contents were read
  out, copied or published. Nothing was done to check the regular profile, on purpose: proving the
  negative would mean opening the real library. If a real library exists on this PC, a local check
  by its owner of the library file's modified time and the app's own Settings schema version is the
  proportionate way to learn more; this report makes no claim of damage.
- **Prevention for interactive tests.** Launch only through a script that sets the isolated profile
  and fixture variables and confirm the Settings page says "Isolated temporary profile" before any
  other step. Do not use an application-launch tool that starts the executable without that
  environment; if a second window is needed, use the already running instance. Kill any instance that
  starts without the isolated-profile banner before touching it. Running these checks from an
  account or profile location with no real library would remove the risk altogether.
- Not covered: a dedicated filter bar check (only the scope toggle was seen), the Import page, real
  image hover previews, filter-to-redraw and cached-hover latency numbers.
