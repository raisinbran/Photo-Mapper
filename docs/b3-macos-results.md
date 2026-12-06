# B3 macOS measurements

No-Book (Mac17,4, Apple M5), macOS 27.0.1 (26A434), 2026-12-06. Head `e29abd0` (main after B3
PRs #21–#27 plus #28), release binary from `npx tauri build --no-bundle` (5.9 MiB). cargo/rustc
1.100.1, node 22.23.5. Run with `tools/measure_b1.py` on isolated temporary profiles of synthetic
points, which the script and the follow-up cleanup removed.

**Caveats.** Safari was not running, but WebKit processes from other open apps (Mail, Messages,
Notes, the Claude app) were, so the machine was not clean; memory is the sum over the app and its
WebKit helpers. The point count is set by `PM_FIXTURES`, and the script does not print the count it seeded, so a
typo would silently give 1,000. Both rows differ only by that variable and both report `rendered=6`
(clusters at the fitted view), so the counts are as requested rather than independently confirmed.

## Pan and zoom, 3 launches each

| Synthetic points | p50 | p95 | max | Launch to map (first / median) | Footprint after pan/zoom | Footprint idle | Internet sockets |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1,000 (2 attempts of 3 runs) | 17 ms | 18 ms | 18–22 ms | 1,595 ms / 885–911 ms | 302–332 MiB | 177–179 MiB | 0 |
| 10,000 (3 runs) | 17 ms | 18 ms | 19–23 ms | 1,435 ms / 1,066 ms | 332–346 MiB | 210 MiB | 0 |

Against the provisional 33 ms frame target, p95 is 18 ms at both sizes (the display refreshes at
60 Hz, so 17 ms is the floor). The extra 9,000 points cost about 30 MiB idle and about 180 ms median
launch time.

One earlier attempt at 1,000 points ended with "no metrics line within 90 s: the map did not become
ready" and was run right after a fresh build; it did not reproduce in two further attempts of three
launches each. Treat it as a first-launch stall of unknown cause and watch for it in B4.

## Filter logic at 10,000 photos (Node, not a WebView, indicative only)

`applyFilters` p95 0.39 ms; in-view listing p95 0.47 ms; GeoJSON build p95 2.03 ms; the whole chain
p95 0.44 ms (50 runs each, cloud container). The 250 ms filter target is far from these numbers, but
the WebView redraw after `setData` was not measured.

## Not measured

- Filter-to-visible-update in the real WebView, and cached-hover latency (hover previews are not
  implemented; selection previews are).
- 1,280×720 versus 1,000 px layouts and both themes, which need a manual pass.
- Real OpenStreetMap tiles drawing inside the app. A standalone TLS fetch of tile 0/0/0 passed on
  this Mac on 2026-12-06 (`cargo test live -- --ignored`).

## Re-run on main after the B3 interaction work (2026-12-06, same Mac)

Build: `npx tauri build --no-bundle` at main 312264b (includes the undated filter, clear-cache action,
OSM credit link and hover preview). Isolated profile, 3 runs per size, fixtures confirmed by the
metrics line (`points` 1000 and 10000). WebGL2 true on every run; a single socket snapshot taken after load showed no open internet sockets (this is not proof of zero outbound traffic during the run).

| Fixtures | Frame p50 | Frame p95 | Max frame | Launch to map (first / median) | Footprint after pan/zoom | Footprint 10 s later | Idle footprint |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1,000 | 17 ms | 18 ms | 19–21 ms | 2,741 / 1,162 ms | about 310 MiB | 196–208 MiB | 181 MiB |
| 10,000 | 17 ms | 18 ms | 19–28 ms | 1,181 / 1,017 ms | about 335 MiB | 211–218 MiB | 211 MiB |

p95 stays at 18 ms against the 33 ms target. The first launch at 1,000 points was slower (2.7 s)
and later ones were about 1 s, consistent with the earlier first-launch note; no failures this time.

## Interactive acceptance on main (2026-12-06, same Mac, macOS dark appearance)

Run with the release binary from main 312264b, an isolated temporary profile with 1,000 synthetic
photos, and the app driven by computer use. The bare binary cannot be driven that way, so it was
copied into a throwaway `.app` wrapper (binary unchanged) and removed afterwards. The app's own
Theme setting (System, Light, Dark) was used inside the temporary profile; macOS appearance was not
changed.

| Check | Result |
| --- | --- |
| Hover on a single marker | Card with the file name appears as soon as the pointer is on it ("No preview" for fixtures, which have no image file). |
| Hover on a stack of six co-located photos | Card reads "6 photos at this spot". |
| Escape on a card; moving the pointer away | Escape hides it (the selection ring stays); moving away hides it. |
| Online maps on (Settings) | Real OpenStreetMap tiles drew under the markers; "© OpenStreetMap contributors" showed bottom right. |
| Click the credit | Opened Google Chrome (the default https handler) at https://www.openstreetmap.org/copyright. Tab closed afterwards. |
| Clear cached map tiles | "Deleted 16 cached map tiles (0.5 MiB)." |
| 1,280×720, light and dark | No clipping or overlap in the map, list, filter bar, Settings or sidebar. |
| Hover card near the top and right edges (1,280 and about 1,000 px) | Card stayed inside the map (checked in dark at both widths, light at 1,280). |
| About 1,000 px wide, Settings and map, light and dark | Fine. |
| About 1,000 px wide, list scope toggle | **Fault:** "In current view" wrapped to two lines and the second line was clipped over the next row, in both themes. Fixed separately by letting the buttons size to their labels without wrapping (verified at 900, 1,000 and 1,280 px in both themes in a mocked-backend browser run; not re-run in the desktop app). |

Not covered: the Import page at these sizes, hover on an uncached photo with a real image (fixtures
have none), the light-theme hover card at about 1,000 px, and a re-run of the scope toggle fix in the
desktop app. Filter-to-redraw and cached-hover latency still have no measurement; the measuring tool
does not report them. The earlier socket result above is one snapshot after load.

## Filter timing on main (2026-12-06, same Mac)

Build: main c9632ea (includes the bench filter timing from #38), `npx tauri build --no-bundle`,
`tools/measure_b1.py` with an isolated profile and synthetic photos, three invocations of three runs at
each size (9 runs per size). Every run reported `filter_valid=10/10` (a hide-all and restore cycle
repeated 5 times; each sample started from a settled map, offline, and ended with the right counts), no
timeouts and no -1 values. Frame interval p95 was 18 ms in every run. One socket snapshot after load
showed no open internet sockets.

| Photos | Filter change to updated list and counts (p50 of 10 samples) | Filter change to map settled (p50) |
| --- | --- | --- |
| 1,000 | 16–17 ms (one frame) | 16–18 ms |
| 10,000 | 19.5–20 ms | 33–34 ms (about two frames) |

Launch to map was about 0.9 s at both sizes (1.57 s on the first, cold launch). Footprint 10 s after
the metrics line was about 200–230 MiB at 1,000 and 215–235 MiB at 10,000. The tool takes its
first memory reading when the metrics line arrives, which now comes after the filter timing as well
as the pan/zoom run, so these readings are not directly comparable with the earlier tables.

Limits: these are medians of 10 samples on synthetic points, not a p95 on a warm real 10,000-photo
library, and the filter being timed hides or restores every photo at once rather than a typical
selective filter. They are diagnostics against the 250 ms filter target, not proof of it. Cached-hover
latency is still unmeasured because fixture photos have no image files.
