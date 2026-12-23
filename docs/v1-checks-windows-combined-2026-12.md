# Windows combined check of the finished app changes (2026-12-23), partial

Native run on Windows 11, 150% display, app 0.8.1, main `54a7d04`, isolated profiles, made-up photos. Stopped early at the owner's usage limit, so the rows under "Not run" are still open. Driven through the WebView debug port and window messages.

| Build item | Value |
| --- | --- |
| `photo-mapper.exe` SHA-256 | `49e1beb14a96175b7e77a8e847a3711b3f88d020b0b64a081a3735cff38ba3bf` |
| NSIS setup SHA-256 | `50c1a6e1902593e075373b1d586b9d38c292dc96a35c778d8f94ee0820f5c3de` |
| MSI SHA-256 | `f8adf797b1c8fbb23ad49d55abeeb0244de35bb76d0932a29500bd7c604a45d9` |

| Check | Result | Note |
| --- | --- | --- |
| `npm run check` | PASS | 533 tests |
| `cargo test --locked` | PASS | 574 + 1 + 13 + 7, one ignored |
| Google satellite and street, default window size (#256) | PASS | No camera or layers button; logo, credit and "Terms" whole. Show on map reached the Paris photo. |
| Blue theme and title-bar icon, dark and light (#257) | PASS | Map and publish screens seen. |
| Typed date; empty date box stays faint after a screen switch (#261) | PASS | Dark theme. |
| Publish to PDF live preview over Google street (#259) | PASS | Follows paper and orientation. |
| Saved A4 PDF over Google street | PASS | One page, one Google credit. |
| 500-file import into a fresh library | PASS | 480 added (448 located), 10 duplicates, 10 not imported. |
| 500-file import cancelled, imported again, relaunched, imported a third time | PASS | "Import cancelled after 20 of 500 files. Finished files were kept." Then 480 and 448; the third import added nothing. |
| Result banner at 960×600 physical (640×400 CSS) | PARTIAL | Zoom buttons stay clear, but the banner is a narrow column, one word a line, running off the map. Same as the earlier Windows run. |

Also seen: the import banner covers the map picker until dismissed.

## Not run

Google narrow map widths, pan and zoom, and full screen; dark Publish and Projects screens; shorter text on the remaining screens (#258); the rest of the narrow window; unitless DXF, unit override and wrong zone; stopped-export note (#252); full #149 workflow with relink and hashes; synthetic drawing placement; 10,000-photo catalog; offline Google publish; installers, notices and rebuild comparison.
