# macOS native checks: export, DXF drawings, large-drawing memory (2026-12-08)

Headless checks on one developer Mac, synthetic data only. No window was clicked or typed into. These are observations from one session, not a security audit. The layout follows the Windows report (PR #92).

## What was tested

- `main` at `ba3d940875dd9ffad551d685958fc44cef1504c2`.
- For the DXF and memory comparison also PR #90 head `70bf84e54f36314c3bc141d9616511acd65b3978`. This is newer than the head measured on Windows (`93eb9ff`) and reads entities in chunks.
- macOS 27.0.1 (26A434), Apple M5 (10 cores), 16 GiB RAM. rustc 1.100.1, Node 22.23.5.
- All files were on the internal Data volume: APFS, **case-insensitive** (the default).
- Behaviour beyond the existing tests was exercised with temporary Rust tests that call the app's own `export`, `drawing_import` and `drawing_store` functions in temporary folders. They are not committed. The native pickers, Tauri commands and the interface were therefore not exercised.

## Existing checks on `main`

| Check | Result |
| --- | --- |
| `cargo test --locked` | 242 passed, 0 failed, 1 ignored (the live tile-server test) |
| `npm run check` | passed; 130 vitest tests in 17 files |
| `npx tauri build --no-bundle` | succeeded; thin arm64, ad-hoc (linker) signature |
| Start the release binary with a temporary profile | after 8 s one on-screen 1280×800 window titled "Photo Mapper" and a new library; after an `NSRunningApplication` quit request it exited with code 0 and printed nothing |

## Findings

1. **Replace overwrites a read-only file.** An existing file with mode 0444 was replaced, and the new file has mode 0644. `export-limits.md` says a read-only target fails safely; that held on Windows but not here, because a rename needs write access to the folder, not to the file. A file marked Locked in Finder (`uchg`) was not replaced.
2. **Long file names lose their extension on export** (as on Windows). `safe_name` cuts at 200 UTF-8 bytes from the end, although APFS accepts 255. A 214-byte name ending `.jpg` was saved without an extension, as were an 80-character CJK name and a 208-byte decomposed (NFD) name. The bytes are correct.
3. **A forced kill during an export leaves a partial copy** (as on Windows). After `SIGKILL`, `.pm-export-<pid>-<n>-<n>.part` held part of the original. A later export succeeded and left it there. The leading dot hides it from Finder by default, and it can hold private photo data.
4. **Two photos whose names APFS treats as one are not recognised as sharing a name.** Tried: `café.jpg` composed and decomposed, `straße.jpg`/`STRASSE.jpg`, and Greek `σ`/`ς`. The preview counts no shared name. With Replace, the second photo is skipped instead of saved as `(2)`. When a file already exists, the preview lists it once per photo; the first photo replaces it and the second is reported skipped, and the result text then says the file in the folder was left as it was. Skip and Keep both behaved correctly, and no existing file was lost beyond the approved replacement.
5. **Minor: after a Replace the file keeps its old spelling.** If the existing name differs only in case or Unicode normalisation, the new bytes appear under the existing name, while the result reports the photo's name. NTFS takes the new casing instead.
6. **Minor: a DXF with a UTF-8 byte-order mark is refused on `main`** ("The file is not an ASCII DXF drawing."). It imports at the #90 head.

No case was seen in which an existing destination file was changed other than by a chosen Replace of a file the preview listed as different.

## Export on APFS

| Case | Skip | Keep both | Replace |
| --- | --- | --- | --- |
| Existing file, different bytes | left | `a (2).jpg` | replaced |
| Existing file, identical bytes | left | `a (2).jpg` | left |
| Existing file, mode 0444 | left | `a (2).jpg` | **replaced** (finding 1) |
| Existing file, Finder-locked (`uchg`) | left | `a (2).jpg` | write failed, file unchanged, other photos copied |
| Existing file, mode 0000 | left | `a (2).jpg` | left (preview: unverifiable) |
| Existing file with the hidden flag | left | `a (2).jpg` | replaced |
| Name differs only in case (`a.jpg`/`A.JPG`, `été`/`ÉTÉ`) | left | numbered copy | replaced; old spelling kept |
| Name differs only in NFC/NFD, either way round | left | numbered copy | replaced; old spelling kept |
| Two photos differing only in case, empty folder | second skipped | second numbered | second numbered |
| Two photos differing only in NFC/NFD, empty folder | second skipped | second numbered | **second skipped** (finding 4) |
| Two photos with one name plus an existing file | both skipped | `(2)` and `(3)` | first replaces, second `(2)` |
| `(2)` taken by a file and `(3)` by a folder | left | `(4)` | replaced |
| Folder, symlink or dangling symlink at the name | left | `a (2).jpg` | left; the link was not followed |

Other cases:

| Case | Observed |
| --- | --- |
| Destination folder mode 0555 | existing name skipped under Skip; every attempted write failed; existing file unchanged; nothing left behind |
| Destination folder path of 900 bytes | copy, skip, keep both and replace worked |
| Destination folder path of 990 or 1010 bytes | every write failed, existing file unchanged (the temporary name passes macOS's 1024-byte path limit) |
| Existing file with the full 214-byte name | not seen as a conflict; the copy is saved beside it under the cut name |
| Two long names sharing their first 200 bytes | treated as one name; keep both and replace number the second |
| `con.jpg`, `a:b?.jpg`, `x.jpg. ` | saved as `_con.jpg`, `a_b_.jpg`, `x.jpg` |
| Replaced file with mode 0600 and an extended attribute | result is mode 0644 without the attribute |
| Cancel while the first of four 200 MiB files was copying, all three policies | that file finished, the other three not started, existing files for them untouched, no `.part` left |
| `SIGKILL` while copying, with and without an existing target | `.part` left (finding 3); an existing target stayed complete and unchanged |

## DXF drawings

Import used `drawing_import::import` on synthetic files with CRLF line endings in a folder with non-ASCII characters. Results were the same on `main` and the #90 head except the byte-order mark.

- A file with `LINE`, closed `LWPOLYLINE`, `CIRCLE`, `ARC` and a scaled, rotated `INSERT` gave 5 features, units metres, no warnings. A switched-off layer was stored as hidden. The inserted unit line landed at (20,30) to (20,32), as expected for scale 2 and rotation 90°.
- A file with one `HATCH`, two `SPLINE`, a paper-space `LINE` and an `INSERT` of a missing block kept 1 feature and warned: unsupported HATCH 1, unsupported SPLINE 2, paper space 1, bad block reference 1. Spline and hatch bulk data were not modelled.
- Registration storage: map geometry is refused before placement. One control, coincident controls and a stale revision are refused with plain messages. Three controls about 100 m apart gave scale 1.000002 and RMS 0.24 mm. Controls and fit were still there after reopening the library.
- Re-reading the same file keeps the placement and makes no duplicate, also through a path differing in file-name case, folder case or folder NFC/NFD.
- Re-reading an edited file clears the placement and keeps the controls, as the code intends.
- A mode 0000 file fails to re-import and marks the stored drawing out of date. A read-only file imports.

## Large drawing: memory and time

Synthetic ASCII DXF: 1,100,000 `LINE` entities on one layer, 13.2M text lines, LF endings, 61,600,036 bytes, SHA-256 `a0157b2fc5fadfcb9cf8bf4e09f9a2b0de47e33b293ed8e87190cc530ac953b4`. Same size and entity count as the Windows file, not the same bytes.

Release profile (`cargo test --release`), the test binary run directly under `/usr/bin/time -l`, calling `drawing_import::import` into a new library, one process per run, three runs each, alternating. This is the code the Add drawing command runs after the picker; it is **not** the packaged app, so WebKit and interface memory are not included. An empty run of the same binary peaked at about 11 MiB RSS. The machine was in ordinary use (1-minute load average about 3.5).

| Import | `main` `ba3d940` | PR #90 `70bf84e` |
| --- | --- | --- |
| Wall time of the import call | 0.59 to 0.65 s | 0.35 to 0.37 s |
| Maximum resident set size | 671 to 691 MiB | 184 MiB |
| Peak memory footprint | 645 MiB | 176 MiB |
| Features stored | 1,100,000, no warning | 500,000, "truncated" warning |
| Library file | 45 MB | 21 MB |

Then, in a separate process, the stored drawing was placed and `drawing_map_geometry` plus JSON serialisation was timed:

| Map geometry | `main` | PR #90 |
| --- | --- | --- |
| Wall time | 4.21 to 4.23 s | 0.002 s |
| Maximum resident set size / peak footprint | 240 to 257 / 233 MiB | 52 / 44 MiB |
| Result | 135 MB of JSON | refused: too much detail to show on the map |

As on Windows, at the #90 limits this file keeps less than half its lines and still exceeds the 250,000-line map limit, so none of it is shown. Only the feature limit was exercised, not the point limit, and not a file that lists `ENTITIES` before `BLOCKS` (#90 reads those whole).

## Not checked

- **Intel Macs.** This is an Apple silicon machine, so nothing here shows how an x86_64 build starts or behaves on Intel hardware: launch, WebKit rendering, the minimum-OS setting (10.13), Gatekeeper first open, speed and memory. The x86_64 target is not installed and was not built or run under Rosetta this time. The last x86_64 cross-build is in `b4-macos-results.md` (never run), and `b4-real-download-results.md` also leaves Intel untested.
- macOS older than 27.0.1.
- Case-sensitive APFS, HFS+, exFAT, FAT, network shares and iCloud-synced folders: only the volume above was used.
- Folders protected by macOS privacy controls (Desktop, Documents, removable volumes): temporary folders do not prompt.
- A full disk, a `.part` removal failure, power loss.
- Export into a folder that holds originals already in the library.
- Bundling, signing, Gatekeeper and installation (`--no-bundle` only).

## Needs a person at the interface

1. Export: pick a folder, read the conflict preview, try each of skip, keep both and replace (include a read-only and a Locked file), press Cancel during a large export, and read the final messages.
2. Export into Desktop or Documents and onto an external drive, and answer the macOS permission prompts.
3. Drawings: add a DXF with the picker and read the card, including warnings for unsupported entities.
4. Drawings: place a drawing with control points and check the map overlay's position, rotation and scale; check layer switches, opacity and hide.
5. Drawings: edit the file, reload, and confirm the app asks for the placement to be confirmed again.
6. Large drawing in the real app: memory including WebKit processes, responsiveness while the map draws it, and with PR #90 the refusal message on the drawing card.
7. Intel Mac: open an x86_64 build and repeat the above.
