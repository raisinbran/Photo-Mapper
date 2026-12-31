# After V1

Work that is decided, wanted or proposed but is not in V1. The owner asked for every post-V1 to-do to be kept in the repository ("Recc that all to-do's post-V1 are doc'd in the repo in the appropriate location.", 2026-12-30). Add an item here when it is deferred; move it out when it is built or dropped. Nothing here is approved to build until the owner says so.

| Item | Why it is after V1 | Source |
| --- | --- | --- |
| Own map images (GeoTIFF, a picture with a world file) as a map layer | Not supported today; never approved for V1. Owner: "After V1 is fine." | Owner, 2026-12-30; F19 in the [decisions](07-decisions-for-approval.md) list |
| GeoPackage import | Deferred by the owner | [D18](07-decisions-for-approval.md) |
| Linux builds | Deferred past V1 | Owner, 2026-12-19 |
| Printing straight to a printer | Only PDF is built | [Map print and PDF](09-map-print-and-pdf.md) |
| Highlighted photos on the map page: starred photos get large pictures in their pins and the rest get numbered markers, with the map the same size | A proposal for the owner to judge, see below | Proposed 2026-12-30 |
| Freeing disk space by removing originals the library already holds | Not in V1; no automatic freeing | Owner, 2026-12-24 |
| Google terrain with hill shading | The embedded Google map shows no relief; a fix thread was to try Google's own Terrain switch and remove the choice if it gives none | Owner, 2026-12-30 |

## Numbered photo pages and highlights

Photo pages ([D34](07-decisions-for-approval.md)) are built as an option: small numbered markers on the map and pages after the maps with each photo under its number. The owner also asked for a way to feature chosen photos on the map page, since a PDF cannot scroll. One way, not built: a "highlight" star on a photo; starred photos keep large pictures in their pins and every other photo gets a numbered marker. It does not change the map's size, and it needs a star stored per photo, so it waits for the owner's say.
