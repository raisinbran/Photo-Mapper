# Windows native workflow for issue #149

Windows 11 x64, Photo Mapper 0.4.0 at 14ff7295163c8164ff23690887f9e9d8b545423b. Reused the locked release executable and verified SHA-256 348B396C9A4AC537366C8CCA1F7D3C053D93D4DB1C421758A464BAE09FE3CCCA.

| Step | Result | Evidence |
| --- | --- | --- |
| Launch | PASS | Fresh temporary profile, offline map, online maps left off throughout. |
| Mixed import | PASS | Two added from three selected. Synthetic 320 × 240 JPEG with GPS and PNG without GPS retained. Broken JPEG named as unreadable. |
| Preview | PASS | JPEG displayed the expected orange circle on blue. |
| Filter and pan | PASS | Current view showed one of two, then zero after dragging the point outside the view. All restored both. |
| Export | PASS | Two of two copied into an empty folder. Both SHA-256 hashes matched the originals. |
| CAD | PASS | Synthetic ASCII DXF imported as one line without a declared unit. |
| PDF preparation | PASS | The print preview reported one photo, the only one with GPS. |
| PDF save | PASS | The app confirmed the save. The file was 1,354 bytes with a PDF header and EOF marker. No independent visual comparison of the saved page. |
| Backup | PASS | The app checked a 112 KiB backup with two photos. SQLite quick_check returned ok. |
| Restore and restart | PASS | Two staged restores reported success on restart and kept the previous library aside. The first restored both photo entries and the DXF with the chosen metres override. |
| Relink data | PASS | Renamed the synthetic folder while closed before the second restart. Settings showed two missing photos. Choosing the new folder updated the root. Read-only database checks showed two present photos, one present drawing and the metres override. Schema 9, quick_check ok. |
| Relink message | FAIL | The root listed two photos but the confirmation said three photos matched. It included the DXF in the photo count. See [#155](https://github.com/raisinbran/Photo-Mapper/issues/155). |
| Quit and lock release | PASS | See the four single trials below. |
| Originals | PASS | SHA-256 before import and after final exit matched for the JPEG, PNG, broken JPEG and DXF, including after moving the folder. |
| macOS | NOT RUN here | Reported separately in [PR #150](https://github.com/raisinbran/Photo-Mapper/pull/150). |

## Windows shutdown retest

Each row used the same isolated test library across restarts. The two staged rows used the same verified backup. Close was a mouse click on the title-bar X. Alt+F4 was the standard Windows quit shortcut. No process was killed.

| Order | Restore staged | Input | Exit (s) | Lock available (s) | Exclusive reopen |
| --- | --- | --- | ---: | ---: | --- |
| 1 | No | Mouse Close | 0.27 | 0.25 | PASS |
| 2 | Yes | Alt+F4 | 0.25 | 0.24 | PASS |
| 3 | Yes | Mouse Close | 0.26 | 0.24 | PASS |
| 4 | No | Alt+F4 | 0.24 | 0.23 | PASS |

Times start immediately before dispatching input, so they include automation latency. A separate observer polled the process handle and attempted a nonblocking exclusive lock on the first byte of library.lock about every 10 ms. The lock column gives the first observed success. After each exit the observer reopened and locked the file and a separate read/write open with sharing disabled succeeded. The earlier ten-second persistence after an accessibility invocation did not recur with these inputs. One trial per case cannot rule out intermittent delays.

## Scope

The initial checkpoint covered the preview, pan and filter. The continuation recreated the synthetic inputs in a new temporary profile on the same frozen build and repeated mixed import, CAD import and export before printing, backup and restore. The DXF was left unplaced. Both export runs produced byte-identical copies. All temporary test profiles and fixtures were removed. This small workflow does not cover the full R02, R09 or R11 acceptance matrix or later versions.
