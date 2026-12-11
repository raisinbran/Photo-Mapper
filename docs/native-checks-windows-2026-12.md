# Windows native checks: export, DXF drawings, large-drawing memory (2026-12-08)

Headless checks on one developer Windows machine, synthetic data only. No window was clicked or typed into. These are observations from one session, not a security audit.

## What was tested

- `main` at `ba3d940875dd9ffad551d685958fc44cef1504c2` (includes #81 export replace and #82 to #88 drawings).
- For the memory comparison also PR #90 head `93eb9ffc1f2c751d77bdcbc19a4748e6f7f04b17`.
- Windows 11 Pro for Workstations build 26300, x64, NTFS on a fixed drive. Xeon W-11855M (12 threads), 63 GiB RAM. rustc 1.99.1, Node v26.13.0, WebView2 158.0.4370.61.
- Behaviour beyond the existing tests was exercised with temporary Rust tests that call the app's own `export`, `drawing_import` and `drawing_store` functions in temporary folders. They are not committed. The native pickers, Tauri commands and the interface were therefore not exercised.

## Existing checks on `main`

| Check | Result |
| --- | --- |
| `cargo test --locked` | 228 passed, 0 failed, 1 ignored (the live tile-server test). Includes 24 export, 64 `cad`, 5 `drawing_import` and 10 `drawing_store` tests |
| `npm run check` | passed; 130 vitest tests in 17 files |
| `npx tauri build --no-bundle` | succeeded; unsigned exe |
| Start the release exe with a temporary profile | window titled "Photo Mapper" was responding after 8 s, created its library, and closed with exit code 0 |

Two export tests are Unix-only and do not run on Windows (redirected root or original; link or folder at the name). Folders, junctions, a file symlink and a root replaced by a junction were exercised below. An original replaced by a file symlink was not.

## Findings

1. **Long file names lose their extension on export.** `safe_name` cuts the name at 200 UTF-8 bytes from the end. A 214-character name ending `.jpg` was exported as 200 characters with no extension. A name of 80 CJK characters plus `.jpg` became 66 characters with no extension. The copy's bytes are correct, but Windows will not know it is a photo.
2. **A forced kill during an export leaves a partial copy.** Killing the process mid-copy left `.pm-export-<pid>-<n>-<n>.part` holding part of the original (64 KiB at the moment of the kill). A later export into the same folder succeeded and left it there. `export-limits.md` does not mention this case.
3. **Minor: reported name differs from the file's name.** When the 200-byte cut leaves a trailing space or dot, Windows drops it from the file, while the result still reports the name with it. "Keep both" then produces names such as `…s  (2)` with a double space.
4. **Minor: a DXF with a UTF-8 byte-order mark is refused** ("The file is not an ASCII DXF drawing."). This is not specific to Windows. Whether real drawings in use carry a mark was not checked.
5. **PR #90 lowers import memory much less than its limits suggest** (see the measurements below).

No case was seen in which an existing destination file was changed other than by an approved Replace.

## Export on NTFS

Skip, keep both and replace were each run unless stated.

| Case | Skip | Keep both | Replace |
| --- | --- | --- | --- |
| Existing file, different bytes | left | `a (2).jpg` | replaced |
| Existing file, identical bytes | left | `a (2).jpg` | left |
| Read-only existing file | left | `a (2).jpg` | **write failed**, file unchanged and still read-only, other photos copied, as documented |
| Hidden existing file | left | `a (2).jpg` | replaced |
| Name differs only in case (also `été` / `ÉTÉ`) | left | numbered copy | replaced; the file **takes the exported photo's casing** |
| Two photos differing only in case, empty folder | second skipped | second numbered | second numbered |
| Two photos with one name plus an existing file | both skipped | `(2)` and `(3)` | first replaces, second `(2)` |
| `(2)` taken by a file and `(3)` by a folder | left | `(4)` | replaced |
| Folder, junction or file symlink at the name | left | `a (2).jpg` | left; the link was not followed |

Other cases:

| Case | Observed |
| --- | --- |
| Existing file held open without delete sharing, Replace | write failed, file unchanged |
| Existing file held open exclusively | preview says unverifiable; left alone |
| Existing file held open with full sharing | replaced |
| Folder where creating files is denied (ACL) | each copy reports write failed; existing file unchanged; nothing left behind. Under Skip the existing name is reported skipped |
| Folder with only the read-only attribute | export works (Windows does not apply it to folders) |
| Destination paths of 377 and 683 characters | copy, skip, keep both and replace all worked |
| Source root replaced by a junction to another folder holding the same bytes | original reported unavailable |
| `con.jpg`, `nul.tar.jpg`, `a:b?.jpg` | saved as `_con.jpg`, `_nul.tar.jpg`, `a_b_.jpg` |
| `CON .jpg`, `COM¹.jpg`, `CONIN$.jpg` | saved unchanged as ordinary files on this Windows build; older versions not tested |
| Cancel while the first of four 200 MiB files was copying, all three policies | that file finished, the other three not started, existing files for them untouched, no `.part` left |

## DXF drawings

Import used `drawing_import::import` on synthetic files with CRLF line endings in a folder with non-ASCII characters.

- A file with `LINE`, closed `LWPOLYLINE`, `CIRCLE`, `ARC` and a scaled, rotated `INSERT` gave 5 features, units metres, no warnings. A switched-off layer was stored as hidden. The inserted block's unit line landed at (20,30) to (20,32), as expected for scale 2 and rotation 90°. Circle and arc were split within the 0.01 m tolerance (50 and 19 points).
- A file with one `HATCH`, two `SPLINE`, a paper-space `LINE` and an `INSERT` of a missing block kept 1 feature and warned: unsupported HATCH 1, unsupported SPLINE 2, paper space 1, bad block reference 1. Spline and hatch bulk data were not modelled.
- Registration: map geometry is refused before placement. One control, coincident controls and a stale revision are refused with plain messages. Three controls about 100 m apart gave scale 0.999998, RMS 0.3 mm. Controls and fit were still there after reopening the library.
- Re-reading the same file keeps the placement, also through a path differing only in case (no duplicate drawing). Re-reading an edited file clears the placement and keeps the controls, as the code intends.
- A file held exclusively by another handle fails to re-import and marks the stored drawing out of date. A read-only file imports and is left unchanged. A drawing in a folder path of 375 characters imports.

## Large drawing: memory and time

Synthetic ASCII DXF: 1,100,000 `LINE` entities on one layer, LF endings, 61,600,036 bytes, SHA-256 `88601afc0d40bd6d748f9dfaa5ff5233ee014e566d1b6679c0c2307f9167bf72`.

Release profile (`cargo test --release`), calling `drawing_import::import` into a new library, one process per run, three runs each, alternating. This is the code the Add drawing command runs after the picker; it is **not** the packaged app, so WebView2 and interface memory are not included. Peaks are the process's own Windows counters (peak working set and peak paged memory, that is private commit). Before the step the process peaked at about 8 MiB working set and 5 MiB private.

| Import | `main` `ba3d940` | PR #90 `93eb9ff` |
| --- | --- | --- |
| Wall time | 1.86 to 2.06 s | 1.42 to 1.45 s |
| Peak working set | 688 MiB | 609 MiB (11% lower) |
| Peak private bytes | 806 MiB | 715 MiB (11% lower) |
| Features stored | 1,100,000, no warning | 500,000, "truncated" warning |
| Library file | 90 MB | 41 MB |

Then, in a separate process, the stored drawing was placed and `drawing_map_geometry` plus JSON serialisation was timed:

| Map geometry | `main` | PR #90 |
| --- | --- | --- |
| Wall time | 6.95 to 7.08 s | 0.13 to 0.14 s |
| Peak working set / private | 300 / 366 MiB | 88 / 85 MiB |
| Result | 131 MB of JSON | refused: too much detail to show on the map |

For PR #90's review:

- The import peak stays above 600 MiB. From reading the code (not profiled), `parse_with` builds a record for every entity in the file (`parse_raw`) before any feature limit applies, so the 64 MiB file size limit, not the feature limit, governs this peak.
- With the new limits this file keeps less than half its lines and still exceeds the 250,000-line map limit, so none of it is shown.
- Only the feature limit was exercised, not the point limit.

For comparison, an earlier Linux run of this size of file was reported at 1.7 s and about 743 MiB peak RSS. That used a different generated file and was not repeated here.

## Smart App Control and other things not checked

- Smart App Control is **off** on this machine (`VerifiedAndReputablePolicyState` = 0), and it was not changed. The unsigned exe starting here says nothing about a machine with it on. The open items in the `b3`/`b4` result documents (Smart App Control, SmartScreen, installing and uninstalling) remain open.
- FAT, exFAT and network shares: only NTFS volumes are present. The hard-link limit in `export-limits.md` is still unverified on Windows.
- A full disk, a `.part` removal failure, power loss, and macOS.
- Export into a folder that holds originals already in the library.

## Needs a person at the interface

1. Export: pick a folder, read the conflict preview, try each of skip, keep both and replace (include a read-only file), press Cancel during a large export, and read the final messages.
2. Drawings: add a DXF with the picker and read the card, including warnings for unsupported entities.
3. Drawings: place a drawing with control points and check that the map overlay sits at the right position, rotation and scale; check layer switches, opacity and hide.
4. Drawings: edit the file, reload, and confirm the app asks for the placement to be confirmed again.
5. Large drawing in the real app: memory including WebView2, responsiveness while the map draws it, and with PR #90 the refusal message on the drawing card.
6. Smart App Control and SmartScreen on a machine where they are active.
