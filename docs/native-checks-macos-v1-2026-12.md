# macOS native V1 checks, 2026-12 (partial)

Build: main `404aea22411a22df88056e451253a2494dc42839`, `npx tauri build --no-bundle` (one build).
Release binary SHA-256: `7dce8df57df97abdfd7e67e02543073f271f16cb63ca1a5698b00aead5d8cee3`.
The window was driven from a throwaway `.app` wrapper holding a copy of the same binary, ad-hoc re-signed (so its hash differs from the above).
Environment: macOS 27.0.1 (26A434), Apple M5, WebKit 22625.1.29.11.28. Online maps off, fresh `<profile>` in `<temp>`.
Fixtures: synthetic 96x80 JPEGs with invented EXIF, made by a generator kept outside the repo. All originals hashed before import.
Run stopped early to stay inside the usage budget. Timings, where given, are single observations, not p95.

## Section 1 (#143)
- macOS · setup: import of 60 synthetic photos (50 with GPS, 10 without) PASS — file picker, one import, message "60 new photos added. 60 photos in the library, 50 with location."; panel showed "10 photos without a usable location" and "60 of 60 shown". Dark theme only.
- macOS · originals unchanged after import PASS — re-hashed the 66 fixture files (60 plus the 6 date-line files, which were not imported); all identical to the pre-import hashes.
- macOS · 1a layout (long names, 3 screenshots) NOT RUN — no project or tags added.
- macOS · 1b keyboard-only focus order NOT RUN
- macOS · 1c removal and focus return NOT RUN (so the 60-original re-hash after removal is also NOT RUN)
- macOS · 1d date line, 6 photos at +/-179.50, 179.75, 179.99 NOT RUN — fixtures were generated, not imported

## Section 2 (backup, restore, relink)
- macOS · backup, restore and relink NOT RUN

## Section 3 (#101 export safety on APFS)
- macOS · export collisions, read-only originals, cancel partway NOT RUN

## Section 4 (10,000-photo catalog)
- macOS · import time, search, sort, filters, scrolling NOT RUN
