# Photo Mapper V1 final checks on Windows (December 2026)

Partial run. Sections marked NOT RUN were not reached in this run; none of them is a pass.
All data is synthetic. Paths are written as `<temp>`, `<profile>` and `<fixtures>`.

## Build identity

| Item | Value |
| --- | --- |
| Commit | `97779357165066889bfc45e94418d4128863c666` (main, includes #241) |
| Windows | build 26300 (Windows 10 Pro for Workstations) |
| WebView2 | 159.0.4402.72 |
| Node / rustc | v26.13.0 / 1.99.1 |
| `npm run check` | 50 test files, 524 tests passed |
| `cargo test` | 562 + 1 + 12 + 7 passed, 1 ignored, 0 failed |
| Build | `npx tauri build --bundles nsis,msi -- --locked` |

| File | SHA-256 |
| --- | --- |
| `photo-mapper.exe` (8,359,424 bytes) | `a6e5f22d1fa9418ddb40e8c0d9a736513f178ce7d9c422d4c5c4afe3ecdb0f2e` |
| NSIS setup (0.8.1) | `8970537f77722c99b8c54f5c58a2e5bbba91b7da7c523d6922aa21a909cb6dcb` |
| MSI (0.8.1) | `c137227c2024e207efad5fbcd8679e99894ab0e4e423553b6df404ce191c6d0e` |


Fixture sets written and verified, each "0 mismatches": `places` (6), `import-60` (60), `town-1000` (1000), `workflow-40` (41), and the CAD set (3).

## 2. Google map on screen (#204) — partly run

Test library: `places` set imported (6 photos added, 6 with a location). Online maps on.

| Check | Result | Note |
| --- | --- | --- |
| Google street, maximized: layers button hidden, camera button greyed, logo and links row whole | PASS | |
| Camera button tooltip starts "Nonfunctional:" | PASS | text begins "Nonfunctional: Google's camera ..." |
| Google street at the default size (window client 1280×720, not maximized) | FAIL | layers thumbnail visible at bottom left and camera button not greyed about 8 s after load; may be the page still settling after a resize, not re-checked |
| Google satellite, maximized, world view | FAIL | links row shows "Keyboard shortcuts", map data credit and "Terms"; "Report a map error" is not shown |
| 700–723 px width sweep (#234) | NOT RUN | |
| Pan/zoom covers, rounded centre (#229), "Sheet set" names (#230) | NOT RUN | |

## 3. Narrow window (#227), 4. Map readiness (#228, #219), 5. 180° meridian (#218), 6. Workflow and restore-close (#149), 7. PDF publishing (#103) — NOT RUN

Reason: not reached in this run. They need long scripted UI sequences.

## 8. Installed app and notices (R18) — partly run

| Check | Result | Note |
| --- | --- | --- |
| MSI extracted; `THIRD_PARTY_NOTICES.md` and `THIRD_PARTY_LICENSES.txt` match the checkout | PASS | both SHA-256 identical |
| NSIS install, launch from Start menu, About, uninstall, leftovers | NOT RUN | |
| Notices in the NSIS install folder | NOT RUN | |

## 9. CAD drawings — NOT RUN (set generated and verified only)

## 9b. Terrain and hybrid maps (#241) — partly run

| Check | Result | Note |
| --- | --- | --- |
| Esri and MapTiler maps (imagery with labels, outdoor, hybrid, topo) | NOT RUN | no Esri or MapTiler keys were entered, so these maps are not in the picker; picker lists only Aerial photos (US), Satellite (world, 2016), Google satellite, Street map, Google street map, Google terrain |
| Google terrain over Yosemite at zoom 8, 10, 12, 14 | INCONCLUSIVE | at a world view and at about street-level zoom over Yosemite Valley the page showed a plain street-style map with no shaded relief; the four named zooms were not each checked, so the "remove the choice" verdict is not given |
| Publish over Esri, Google terrain, MapTiler topo | NOT RUN | |

## 9c. Rebuild comparison

A second clone at the same commit was built with the same command. Result: **different**.

| File | Result |
| --- | --- |
| `photo-mapper.exe` | RESULT: different (several 2-byte ranges, first at offset 0x100, others near 0x7a6c94, one 16-byte range at 0x7a7530) |
| NSIS setup | RESULT: different (sizes differ: 3,560,085 vs 3,560,304 bytes) |
| MSI | RESULT: different (many ranges from offset 0x4071) |

The cause is not identified. The two clones sit in different folders, so a compiled-in path is one candidate, as is a build-time stamp. The build is not called reproducible.
