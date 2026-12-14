# macOS check: cluster hover card and thumbnail markers (2026-12-14)

A manual check of a real app window on one developer Mac (Apple M5, macOS 27.0.1, Low Power Mode
off). Fabricated photos only, online maps off (the default; the Settings box was seen unticked).
These are observations from one session, not measurements.

## What was tested

- Head `bc56d60` of PR #166 (R05 thumbnail markers), which contains PR #165 (cluster hover card).
- `npx tauri build --no-bundle`, release binary. The binary was copied unchanged into a throwaway
  `.app` wrapper with its own bundle id so the window could be driven; it was started on its own
  isolated profile (`PHOTO_MAPPER_PROFILE`, a folder in the OS temp directory). No other Photo
  Mapper process was running before launch.
- 113 fabricated 320×240 JPEGs with invented GPS, camera and date tags, imported through the native
  Open panel: a 30-photo and a 14-photo cluster, 8 photos near the antimeridian, 8 at 78°N, a
  7×6 grid of 42 well-separated photos, 3 photos at one exact point, and 6 photos 0.003° apart.
  Two Fiji photos got GPS seconds of 60 from the generator and were imported as having no location,
  so that group had 8 located photos; this is a data fault, not an app fault.
- Driving the pointer needed full-screen control, which was held only during the session.

## Results

| Check | Result | Notes |
| --- | --- | --- |
| Hover card appears over a cluster and follows the pointer to another cluster | PASS | Four clusters (counts 8, 14, 33, 42); text and counts matched ("30 photos, 27 more not shown"). |
| Placement at the top edge | PASS | A cluster 107 px below the map's top edge got a card fully inside the map. The map would not pan further, so a flip below the cluster was not reached: INCONCLUSIVE for that case. |
| Placement at the right and left edges | PASS | The card stays inside the map and does not cover the side panel. At the left edge it covers the zoom buttons while it is shown. |
| Antimeridian and world copies | PASS | Hovering a cluster in a repeated world copy shows the right photos and count. See observations 1 and 2. |
| Dark and light themes | PASS | Card, cluster dots and thumbnails were legible in both. |
| Hides on pan | PASS | Dragging the map hid the card. |
| Hides on zoom | PASS | Scroll-wheel zoom hid it. The zoom buttons were not tried with a card showing. |
| Hides on click | PASS | Clicking the cluster hid it at once and zoomed in. |
| Hides on Escape | PASS | It stayed hidden while the pointer stayed on that cluster and came back on a different one. |
| Hides when a coincident-photo popover opens | PASS | The "3 photos at this spot" popover replaced the hover tip. See observation 3. |
| Overlapping markers and cursor continuity | INCONCLUSIVE | Screenshots do not show the pointer cursor. A thumbnail takes no pointer events: hovering a thumbnail gave no card, and hovering the dot under it gave the photo's card, drawn over the thumbnail. |
| Filters change cards and thumbnails | PASS | A camera filter turned a "30 photos" card into "15 photos" and removed the other camera's cluster; a file-name filter showed thumbnails only for matching photos. Clearing the filters while a card was up removed the card. |
| Thumbnails only above lone dots | FAIL (minor) | A selected photo that belongs to a 3-photo stack got a thumbnail above the stack's dot (observation 3). Unselected stacks were not checked. Clusters never had one. |
| At most 24 thumbnails | PASS | Of 42 lone dots in view, exactly 24 had a thumbnail: the selected photo first, then those nearest the centre. |
| Thumbnails do not overlap | PASS | None overlapped in the grid or the row. Dots closer than 56 px could not be shown as lone dots here, because the map clusters them first, so the spacing rule itself was not exercised. |
| Selected photo highlighted | PASS | A thicker accent border in both themes; subtle but visible. |
| Pan/zoom performance with 24 markers | NOT RUN | No frame times were taken. The built-in scripted bench jumps to fixed places that do not include the thumbnail grid. Nothing looked slow, but that is not a measurement. |
| Cached preview latency p95 ≤ 150 ms | NOT RUN | The release build has no latency counter and screenshots are about a second apart. When every preview was already cached, all six thumbnails and the selection were on screen within about 1 s of jumping to the photos. |

## Observations

1. Clusters on either side of the antimeridian do not merge. At low zoom the "3" and "5" labels
   are drawn on top of each other and read as "8". The card is for the one cluster under the
   pointer, so it shows 3 or 5 photos, not 8.
2. In a repeated world copy the cluster bubble has no count label; only the home copy does. The
   card still works there.
3. The selected photo in a stack gets a thumbnail above the stack's dot, and both the hover tip
   and the stack popover are drawn over it.
4. Uncached thumbnails load one at a time: after jumping to six uncached photos the first
   screenshot at 4 s still showed none, and all six were up by about 7 s. They did appear without
   any further input.

## Not covered

Real photos, large libraries, trackpad gestures, keyboard-only use, and zoom-button zoom while a
card is showing.

## Cleanup

The original files hash identically before and after (113 SHA-256 values compared). The temporary
profile, the `.app` wrapper and its LaunchServices entry, its preferences, WebKit data and caches,
the fabricated photos and the generator were deleted. The app was quit by process id; no other
application was quit.
