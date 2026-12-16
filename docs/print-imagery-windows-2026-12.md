# Windows check: print areas, imagery under PDF pages, Google capture (2026-12-16)

Windows 11 Home build 26300, WebView2 159, release build of `59d5482` (0.8.1, which includes
`84c6cb2`), isolated temporary profile, three synthetic geotagged photos in central Washington DC.
No drawings. Saved PDFs were rendered with the Windows PDF renderer and looked at.

This covers what had no Windows run: #170, #173, #184, #186, #187 and the Windows items of #181.
The #149 workflow ([record](native-workflow-149-windows.md)) and the macOS checks were not repeated.

## Findings

1. **Google's maps are blank on Windows.** Both Google maps show a white panel with the app's photo
   markers, its "Google" label and its two cover patches. `freezePrototype: true` in
   `tauri.conf.json` freezes `Object.prototype` inside Google's frame too, and Google's script then
   stops with `Cannot assign to read only property 'toString'`. Wry documents that on Windows
   initialization scripts always run in subframes, so macOS does not show this. Checked in the
   frame: `Object.isFrozen(Object.prototype)` was true, and a local build with `freezePrototype`
   false (not committed) showed both maps. Whether to change the setting, or stop offering Google on
   Windows, is an owner decision: it is a security setting.

   **Fixed after this check** in the same pull request: the freeze now applies to the app's page
   only ([security review](freeze-prototype-review.md)). With the fix, the Google street map drew
   and the app's page stayed frozen. The tables below describe the build before the fix; printing
   over Google was not repeated on the fixed build.
2. **#191 reproduces** (diagnostic build only, see below). A page made of four pictures carried four
   stacked credit strips with map content and Google's map-type thumbnail, on street and satellite.
   At the default 1280x800 window a single Letter page was refused: "Google credits more than 4
   different sets of providers on page 1".
3. **#190 does not reproduce.** No Google print was refused for the window changing size, at the
   default window size or maximized.
4. **#192 also seen:** the key page's blue "N Area N" labels are hard to read over USGS imagery.
5. `npm run check` fails one test on a Windows checkout with `core.autocrlf` on:
   `src/lib/about.test.ts` reads `Cargo.lock` with a pattern that expects LF, and gets no version.
6. Minor: after replacing a three-page set the notice says "with the new page". While the Print
   areas panel is open it covers most of the online map's on-screen credit.

## Stock build

| Check | Result | Notes |
|---|---|---|
| `cargo test` | PASS | 540 passed, 1 ignored. |
| `npm run check` | FAIL | 475 passed, 1 failed (finding 5). |
| Draw, resize and move a print area with the mouse | PASS | |
| Add current view; 1:1,000 scale | PASS | The frame shrank to the page's size at that scale. |
| Key page and two sheets, preview and save | PASS | 3 Letter landscape pages; photo counts, titles and scale bars correct; 50 m bar measured right at 1:1,000. |
| Replace an existing PDF | PASS | Windows asks, then the app asks. Cancelling the app's question left the file's time unchanged; Replace wrote it again. No leftover file. |
| USGS under pages | PASS | Markers sat on the Lincoln Memorial and Washington Monument. The 1:1,000 sheet is visibly enlarged pixels, as documented. |
| EOX under a page | PASS | One page, credit printed. |
| OpenStreetMap under a page | PASS | One page, credit printed. |
| Google frame in WebView2 (#181, #182) | FAIL | Finding 1. |
| Google capture with `CapturePreview` | RUNS, BLANK | The frame is white, so the page is white. The preview warned that page 1 looked blank. Not saved. |
| Google's frame and the app's commands | PASS | Calling `app_info` from inside the frame was refused: "not allowed by ACL". Other commands were not tried. |
| `map-keys.json` access | RECORDED | See below. |

### map-keys.json

A made-up value was saved as an Esri key with online maps off, so nothing was sent, then removed
(the file was deleted). The file has no rules of its own: it inherits its folder's. In the temporary
profile that was the signed-in user, SYSTEM and Administrators, plus a local group from other software and
one unresolved account with Modify, both inherited from the temp folder on this PC. The normal app data
folder did not exist here. Its parent, `%APPDATA%`, also lets that group read, so on this PC
a saved key would likely be readable by it.

## Diagnostic build only (`freezePrototype` false)

These say how capture behaves once the frame draws. They do not describe the shipped app.

| Check | Result | Notes |
|---|---|---|
| Capture one page, street and satellite, maximized window | PASS except credit strips | No visible seams or app controls; markers agree with Google's own pins. |
| Three-page set over Google's street map | PASS except credit strips | The 1:1,000 sheet is mostly one colour at Google's last zoom. |
| One page at the default window size | FAIL | Refused (finding 2). |

## Not run

- Esri and MapTiler maps and printing: they need real keys.
- Own imagery source.
- A four-page set over Google (one page was already refused).
- Drawings under or over imagery, portrait and other paper sizes, restore with print sets.
- Timing of large sets, offline or error pages from Google, imagery switched off mid-print.
- Trackpad, touch and keyboard-only drawing of areas.
