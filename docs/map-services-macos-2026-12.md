# macOS check: Google embed, Esri and MapTiler maps (2026-12-15)

A manual check of a real app window on one developer Mac (arm64, macOS 27.0.1) for the live checks
PR #181 could not run in the cloud. These are observations from one session, not measurements.

## What was tested

- Head `22c97e4` of PR #181, `npx tauri build --no-bundle`. The release binary was copied unchanged
  into a throwaway `.app` wrapper with its own bundle id, on an isolated profile.
- Five fabricated JPEGs with invented GPS: Eiffel Tower, Louvre pyramid, Arc de Triomphe, and one
  each side of the 180° meridian on Taveuni, Fiji.
- Online maps turned on in the throwaway library only. The owner entered their own free Esri and
  MapTiler keys in Settings.
- The scripted checks drove the map by the zoom buttons, arrow keys and "show on map". The owner
  then tried the same test app by hand (see "Owner's hands-on check").
- Low Power Mode was on for the Google checks and off by the end of the session.

## Results

| Check | Result | Notes |
| --- | --- | --- |
| Google satellite shows and lines up with photos | PASS | World view and several street zooms up to the app's deepest. The photo points sat on the Eiffel Tower and the Louvre pyramid. Both Taveuni points were on their correct sides of 180°. |
| Google map while panning and zooming, macOS | PASS, with observations 1 to 4 | The old page slides or scales with the move and the new one replaces it. No blank flash was seen at the swap in captured frames. |
| The same on Windows | NOT RUN | Needs the Windows PC. |
| Esri World Imagery with a free key | PASS | World view and Paris to the deepest zoom; "Powered by Esri" credit shown. |
| MapTiler satellite with a free key | PASS | Tiles in Paris and Fiji to street zoom; logo and both credit links shown. The links were not clicked. |
| Who can open the saved key file on Windows | NOT RUN | Needs the Windows PC. On this Mac `map-keys.json` was owner read/write only (`-rw-------`). |

## Observations

1. While a move waits for the new Google page, grey shows where the old page does not reach: a strip
   after a short pan, most of the map after zooming out two steps. In captured frames a short pan
   settled about 1 s after it stopped.
2. Google's own controls (the "Open in Maps" box, the map-type thumbnail and the pan button) are
   visible but take no clicks. The "Open in Maps" box sits partly under the app's zoom buttons.
3. Google's credit is part of the embedded page, so during a zoom it shrinks with the old page or
   leaves the map until the new page replaces it.
4. Once, after zooming out one step at the 180° meridian, the new page had not replaced the old one
   after about 40 s. A later zoom out at the same place loaded. Not reproduced.
5. The satellite view includes Google's place labels and markers.
6. A blue vertical strip just west of 180° on Taveuni scales with the zoom, so it appears to be in
   Google's imagery and not drawn by the app.
7. After one jump to a new area, MapTiler's map was still blank at 8 s and had loaded by 40 s. Seen
   once; the cause was not investigated.

## Owner's hands-on check

Asked to drag and pinch the Google satellite map with the trackpad and say how it looked, the owner
reported that it looks fine. Drag and pinch were not reported on separately. The owner also noted:

- The "Open in Maps" button (top left) and the layer button (bottom left) look like app buttons but
  do nothing. Covering or removing them would be better if allowed.
- The app's Google credit sentence is too long and blocks a good part of the map.
- The dropdowns, including the map picker, look unlike the rest of the app and sit misaligned. This
  build does not include the dropdown styling in PR #180.
- The Photos search and filter panel takes much space and is cut off when the window covers about
  two thirds of the screen. Not a priority before V1.

## Not covered

The Arc de Triomphe point, refused or exhausted keys, removing a key, and
everything on Windows.
