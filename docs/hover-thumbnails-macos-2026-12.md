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

## Recheck on current main (2026-12-14)

A second manual check of a real app window on the same Mac (macOS 27.0.1), measurement only, after
PR #165 and PR #166 were squashed into main at `c1a4ba9`. Same method as above: `npx tauri build
--no-bundle` release binary in a throwaway `.app` wrapper with its own bundle id, an isolated
`PHOTO_MAPPER_PROFILE` in the OS temp directory, online maps off, and no other Photo Mapper process
running before launch. 69 new fabricated 320×240 JPEGs with invented GPS, camera and date tags, all
imported with a location: a stack of 3 photos at one exact point, a 5×4 grid of 20 well-separated
photos from two cameras, 6 + 6 photos either side of the antimeridian, 2 lone photos either side of
it, a 20-photo and a 12-photo cluster. Low Power Mode was **on** for this run, so the map was slow to
respond and no timing is claimed. Driving the pointer and the Open panel needed full-screen control,
held only during the session.

| Check | Result | Notes |
| --- | --- | --- |
| Selected photo in a 3-photo stack gets no picture above the stack dot | PASS | Fixes the earlier FAIL (minor). Selected a stack photo from the list: the map flew to the stack dot, which showed the selection ring and no picture. After zooming out the stack drew as a "3" bubble, again with no picture. Unselected stacks also had none. |
| Thumbnails across the antimeridian | PASS | 12 photos in two columns either side of the line: 12 thumbnails, each above its own dot, none overlapping. |
| Thumbnails across repeated world copies | PASS (see note) | A lone photo drawn in two world copies got a picture on one copy only, the one nearer the map centre; it moved to the other copy when the map was panned. No picture was drawn on a wrong dot. Whether one picture per photo is the intended rule was not checked against the spec. |
| Pictures vanish during pan or zoom and return after | PASS | Pressing and dragging the map removed them; they were back within about 1 s of release. A scroll-wheel zoom did the same and they were back within 3 s. |
| A filter change removes and restores pictures | PASS | A file-name filter with no matches removed every dot and picture; typing the filter back restored all of them within 1 s. A camera-filter change was not repeated. |
| Hover card stays steady on one uncached photo | PASS (limited) | One uncached lone photo was selected and hovered at once; the card showed immediately and stayed unchanged for 7 s. The card hides the picture, so whether a picture loaded beneath it during those 7 s is INCONCLUSIVE. One photo only. |
| Top-edge hover flip | PASS | A lone dot 78 px below the map's top edge, with its picture above it: the card opened below the dot and stayed fully inside the map. The cluster-card case from the first run was not repeated. |

Other observations:

- A freshly selected lone photo had no picture above its dot for at least 7 s after the map flew to
  it; the picture appeared after the map was zoomed. This was seen once, with Low Power Mode on.
  An uncached selection was not repeated with it off.
- Picture borders, selection accent border and the hover card were readable in the dark theme. The
  light theme was not rechecked.
- Antimeridian clusters were not retested for merging; the "3" and "5" overlap in observation 1 above
  was not looked at again.

### Cleanup

The 69 originals hash identically before and after (SHA-256 compared). The profile, the `.app`
wrapper and its LaunchServices entry, its preferences, WebKit data and caches, and the fabricated
photos were deleted. The app was quit by process id; no other application was quit. Three empty
WebKit service folders for the wrapper's bundle id in the OS temp directory could not be removed
(permission refused) and are left for the OS to clear.

## Rerun with Low Power Mode off (2026-12-14)

Same Mac and method as the recheck above, same release build of `c1a4ba9`, Low Power Mode off
(`pmset` showed it off). Fresh isolated profile and 24 new fabricated photos in a 6×4 grid, all
well separated. Cleanup was the same: the 24 originals hash identically before and after, and the
profile, wrapper `.app`, its data and the photos were deleted.

| Check | Result | Notes |
| --- | --- | --- |
| Freshly selected lone photo showed no picture for about 7 s | NOT REPRODUCED (warm cache only) | Selected a photo from the list twice: the map flew in, and the picture appeared about 1 s after the flight ended, without any zoom or other input. Low Power Mode was off, but the photos, profile and cache state were different. The cause of the earlier delay is unknown; an uncached selection was not repeated. |
| Pan/zoom smoothness with 24 pictures | NOT RUN | No frame counter covers the thumbnails and no tool was available to count frames from a screen recording. By eye, pictures vanished during motion and returned when it stopped; that is not a measurement. |
| Built-in scripted bench (`PHOTO_MAPPER_BENCH=1`, 1000 fixture points, no thumbnails) | PASS | `frames=299 p50_ms=17.0 p95_ms=17.0 max_ms=19.0 webgl2=true`, `launch_to_map_ms=1645`, `filter_valid=10/10`. This is the map without photo thumbnails, so it says nothing about 24 pictures. |
| Cached preview appearance time | NOT RUN (upper bounds only) | No latency counter in the release build and screenshots are about a second apart. All 24 pictures were on screen within 5 s of the import finishing, and within about 7 s of relaunching the app on the same profile. |
