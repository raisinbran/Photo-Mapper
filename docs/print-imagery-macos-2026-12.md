# macOS check: print areas, multipage PDF and imagery under PDF pages, December 2026

New here: the first native macOS check of print areas, multipage PDF, imagery under PDF
pages and the Google map capture (PR #170, #173, #184, #186, #187).
Already covered and not repeated: on-screen Google, Esri and MapTiler maps
([map-services-macos-2026-12.md](map-services-macos-2026-12.md)), the full workflow and
shutdown (PR #150, #171) and cluster hover (PR #167).

**Printing over Google's map does not work on macOS in this build** (first finding below).

## What was tested

- Commit `84c6cb20045c3b46c1e07d551e37553f93764555` (app 0.8.1), built with
  `npm ci` and `npx tauri build --no-bundle -- --locked`.
- Binary SHA-256 `4f297b6f137cca4430a22e00dd89a6e2ae91b0a57fc24c10d647aec6a8a63fed`.
- macOS 27.0.1, Apple silicon, default window size. The binary ran unchanged inside a
  temporary `.app` wrapper with a fresh `PHOTO_MAPPER_PROFILE`.
- Ten fabricated photos with GPS only and a synthetic DXF drawing.
- Online maps on only for the imagery checks. The owner typed the Esri key.
- PDFs were checked by reading their text and image contents and rendering them with PDFium.

## Results

| Check | Result |
| --- | --- |
| Draw, move and resize three print areas with the mouse | PASS |
| Fit to page, 1" = 100' and 1:1,000, with key page, preview and one saved PDF | PASS |
| Aerial (US), world satellite and street map under one-page and four-page PDFs | PASS |
| Esri imagery under one-page and four-page PDFs | PASS |
| MapTiler print without the "plan includes printing" box | PASS (refused; nothing else tried) |
| Aerial print with the app's network blocked, on an area not viewed before | PASS (refused, with advice) |
| Google: window shows only Google's map and the progress note while capturing | PASS |
| Google: page or set can be printed | **FAIL** (findings 1 and 2) |
| Google: imagery aligned with dots and drawing, and fully drawn | PASS, with local workaround only |
| Google: credit readable, no Google buttons inside the imagery | **FAIL** (finding 2), with workaround |
| Google: several-area set completes | **FAIL** (findings 1 and 2) |
| Google: map returns to where it was | PASS |
| Google: network off gives "did not finish loading" | NOT RUN |
| Originals unchanged (SHA-256 before and after) | PASS |

Details:

- The four-page set had a key page and sheets titled with the area name and scale. Photo
  counts and drawing lines matched the map. A 120 m square in the drawing measured as
  expected on the 1:1,000 and 1:1,200 sheets.
- Each provider's credit was printed, the street map's with its address.
- Google network-off was not run: blocking only the app's process does not block the web
  view's networking, and turning the Mac's network off would have ended the session.

## Findings

### 1. Google capture is always refused on macOS

Every attempt ended with "The window changed size while Google's map was being
captured", with the window untouched. A temporary diagnostic build showed why: the
web view's snapshot is 2560×1600 pixels (1280×800 points) while the page is 1280×768, the
extra 32 points being blank rows at the bottom. `print::google::crop` sees a picture of
another shape and refuses it.

Smallest fix to try: on macOS, limit the snapshot to the page's size, then re-run the Google
rows above.

### 2. Google's credit strip is treated as different in every picture

With the extra rows trimmed in a local build, one page made of four pictures printed four
stacked credit strips over the bottom of the map. The first four-page set was then refused:
"Google credits more than 4 different sets of providers on page 1". The 30-point strip
takes in imagery, the logo and parts of Google's buttons as well as the credit text, so the
text comparison sees a new line each time. The comparison code is shared by all platforms;
only macOS was checked.

Smallest fix to try: compare and print only the credit bar itself.

### 3. Key-page area frames are hard to read over dark imagery

The thin blue frames and "N Area N" labels are nearly invisible on the world satellite,
US aerial and Esri key pages. They read well on white and on the street map. A white casing
under the frames and labels would likely be enough.

## Observations

- Esri, Google and the street map printed sharply. US aerial and, more so, world satellite
  are soft on large-scale sheets, as their deepest tile levels predict.
- Three areas plus key page over Google took roughly one minute, measured with the
  workaround below.

## Local workaround used for the Google rows

Never committed, and not part of the binary above: (a) the rows below the page were cut
from each snapshot before cropping; (b) for the completed four-page set and the timing only,
every credit line was also counted as a repeat of the first. Google results marked "with
workaround" need to be repeated on a fixed build.
