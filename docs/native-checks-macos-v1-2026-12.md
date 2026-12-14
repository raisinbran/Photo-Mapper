# macOS native V1 checks, 2026-12 (partial)

Build: main `404aea22411a22df88056e451253a2494dc42839`, `npx tauri build --no-bundle` (one build).
Release binary SHA-256: `7dce8df57df97abdfd7e67e02543073f271f16cb63ca1a5698b00aead5d8cee3`.
The window was driven from a throwaway `.app` wrapper holding a copy of the same binary, ad-hoc re-signed (so its hash differs from the above).
Environment: macOS 27.0.1 (26A434), Apple M5, WebKit 22625.1.29.11.28. Online maps off, fresh `<profile>` in `<temp>`.
Fixtures: synthetic 96x80 JPEGs with invented EXIF, made by a generator kept outside the repo. All originals hashed before import.
The first session stopped after the section 1 import; a second session ran the rest. Timings, where given, are single observations, not p95.

## Section 1 (#143)
- macOS · setup: import of 60 synthetic photos (50 with GPS, 10 without) PASS — file picker, one import, message "60 new photos added. 60 photos in the library, 50 with location."; panel showed "10 photos without a usable location" and "60 of 60 shown". Imported twice (first and second session, fresh `<profile>` each time) with the same message.
- macOS · originals unchanged after import PASS — re-hashed the 60 section-1 originals; identical to the pre-import hashes.
- macOS · 1a layout PASS — 1 project and 2 tags added (names of 125, 110 and 92 characters). Checked by eye at 1280x800 Light, 1280x800 Dark, 960x600 Light and 960x600 Dark: no overlap, long tag names end in an ellipsis (full name in a tooltip), the filter panel scrolls vertically, no horizontal scrollbar in the list panel. At 960x600 the filter area is only about four fields tall above the pinned photo list, so the date row is cut off until scrolled (not an overlap). 1280x800 Dark was obtained by relaunching the app, which opens at that size; the other sizes by dragging the window edge. Screenshots were viewed during the run, not committed. Project and tag filters show only as the project select and tag buttons; no photo had a project or tag assigned.
- macOS · 1b keyboard-only focus order PASS — Tab order with a filter active: file-name search, camera, project, From (month, day, year), To (month, day, year), No date, "Use map view as area", tag filter 1, tag filter 2, Clear, All, In current view, Sort, project/tag select, scope select, Add, Remove, Manage…, Export originals, Remove from library, photo list. Disabled controls (Clear with no filter, Add and Remove with no selected photo) are skipped, so the stop count shifts by one. Enter on Clear moved focus to the file-name box. Opening Remove from library moved focus to the scope select; cancelling it returned focus to Remove from library. Dark theme, 1280x800.
- macOS · 1c removal PASS — selected photo removed from the keyboard: "Removed 1 photo from the library. Their files were not changed." and focus returned to Remove from library (59 left). Filtered to 9 photos ("synth_05") and removed all listed: "Removed 9 photos from the library. Their files were not changed." with focus on the result line (50 left). Cleared the filter and removed all 50: same wording with 50, focus on the result line, library empty and the app showed its labelled synthetic fixture points. Re-hashed the 60 originals afterwards: all unchanged. Dark theme.
- macOS · 1d date line PASS — imported 6 photos at +/-179.50, 179.75, 179.99 longitude (latitude 10) plus the 60 section-1 photos (about -100 longitude) as distant photos, so 66 in the library. Centred the map on the date line at high zoom, "Use map view as area": "6 of 66 match", exactly dl_0 to dl_5; the 50 distant photos were excluded. Dark theme.

## Section 2 (backup, restore, relink)
- macOS · backup, restore and relink NOT RUN

## Section 3 (#101 export safety on APFS)
- macOS · export collisions, read-only originals, cancel partway NOT RUN

## Section 4 (10,000-photo catalog)
- macOS · import time, search, sort, filters, scrolling NOT RUN
