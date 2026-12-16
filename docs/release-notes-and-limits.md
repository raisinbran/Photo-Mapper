# Internal beta release notes and limits

Scope: implementation on main at `802221e5d6234ebf326e02239eada6ba343f48db` (2026-12-10), updated at `8c2cae464a9108326614ddb8c7505952e70ad3d4` (version 0.4.0) for print to PDF and the DXF unit override only. The other sections were not inspected again at that commit.
The version shown in Settings > About follows [Version numbering](versioning.md); these notes are a feature summary, not a declaration that the beta acceptance gate has passed or that a public release exists. See [Help](help.md) for instructions. Code and earlier test records were inspected; no new native, build, performance or live-service tests were run for these notes. **Unverified** means the stated evidence does not establish the behavior on the relevant system or current revision.

## Included in this beta

- Local JPEG/PNG catalog with GPS, camera and capture metadata; duplicate detection, missing-original state, local previews and flags.
- Interactive map with clustered markers, a photo list, All/In current view scopes, and shared camera/date filters including undated photos.
- Export of unchanged originals from a fixed snapshot of the filtered list, with a name-conflict preview, skip, keep both, opt-in replace and cancellation.
- Checked library backup, staged restore on restart, preservation of the previous library, and source-folder relinking for photos and drawings.
- Read-only ASCII DXF and LandXML alignment linework overlays, placement by a limited coordinate-system list or matched control points, visibility, opacity and layer controls, and a unit choice for a DXF that declares none.
- Print of the current map view to a one-page vector PDF (photos and drawings, no background map), with a preview read back from the PDF itself.
- Optional online maps with no account or key: USGS aerial photos for the US, EOX's 2016 worldwide satellite map (about 10 m per pixel), Google's embedded satellite and street maps, and OpenStreetMap street tiles, with a local tile cache and a clear-cache control. Esri World Imagery and MapTiler satellite are optional extras for an owner who saves their own free key. Local map display is the default.

Not included: direct DWG/DGN or binary DXF import, full CAD drawing/editing, general coordinate-system support, terrain or sharper worldwide imagery, bulk offline tile downloads, a background map on printed pages, and printing more than one page at a time. The app is for internal use; no automatic updater or public distribution is claimed.

## Photo and map limits

Source: [import.rs](../src-tauri/src/import.rs), [decode.rs](../src-tauri/src/decode.rs), [thumbs.rs](../src-tauri/src/thumbs.rs), [filters.ts](../src/lib/filters.ts), [MapView.svelte](../src/lib/MapView.svelte).

| Limit | Value or effect |
| --- | --- |
| Photo formats | `.jpg`, `.jpeg`, `.png` only. Invalid or unreadable images are refused. |
| File size | 512 MB in the UI; exactly 512 * 1024 * 1024 bytes in code. Larger files are skipped. |
| Decoder limits | 30,000 pixels per edge; 768 * 1024 * 1024 bytes for decoder allocation. A smaller file can still be too large to decode. |
| Import problem report | Up to 200 problems listed by name; the rest are counted. |
| Cached previews | Longest edge 320 pixels, not full-resolution originals. |
| Marker clusters | Cluster maximum zoom 14. Identical coordinates may remain grouped for selection. |

Photos without usable GPS can be listed but not mapped. Date filters compare camera calendar dates inclusively, without time-zone conversion. Original bytes are not stored in the catalog. Missing originals may have a cached preview but cannot be exported from the cache. Large real-world catalogs and responsiveness on the current native build are unverified; historical benchmark evidence is not an acceptance result for this revision.

Removing photos deletes no files: each removed photo's cached preview stays, a small copy of the picture without its location or camera details. Within one library, a removed photo's internal number is never given to another photo, so a request that still names it is refused. Restoring a backup returns the library to that backup's numbers, so a photo added after the restore can get the number of one added after the backup was made; a restore applies on restart, so nothing opened before it carries over. Native keyboard focus after a removal empties the list, and the schema 11 upgrade time on a large library, are unverified.

## Export limits

Source: [Export: known limits](export-limits.md) and [export.rs](../src-tauri/src/export.rs). The constraints below apply to original-file export, not map printing.

- Skip is the default. A final name is created by a hard link that fails if the name already exists; there is no check-then-rename fallback. The destination must support hard links. NTFS, APFS, HFS+ and common Linux file systems support them; FAT, exFAT (including many removable drives/SD cards) and some network shares do not. A failed file is reported as "could not be written" without a final name. A successful copy whose temporary name could not be removed is listed as copied, and the result immediately warns with that file name that it can hold private photo data and should be deleted by hand.
- Nothing is written to final names until the folder preview has been reviewed and export started. The preview distinguishes identical files, different files, folders/links and other unverifiable names. Keep both tries the original name, then numbered alternatives such as `name (2).ext` if the file system reports it taken. Skip leaves conflicts alone.
- Replace must be selected explicitly. It is limited to regular files listed as different that still match the preview exactly: size, modified time, change time, file identity (device/inode on Unix, volume serial/file index on Windows), and SHA-256 of contents. These are checked through one open handle, checked against the name afterwards, and checked again just before replacing. Files without reliable metadata or reads, files changed or swapped during those checks, links, folders, read-only files, identical files and files created after the preview are not replaced. The second photo with a shared name never replaces the first. The checked new copy replaces the old one by a single rename in the destination folder. The instant between the last check and rename is not race-free; privileged operations or unusual file systems can also affect the reliability of change time. A replaced file is not retained and cannot be recovered using the app.
- Unicode NFC/NFD and case (including ß/SS) are treated as equivalent on every platform for the batch-name check. Later matching names cannot replace an earlier copy: under Skip they are skipped; under Keep both or Replace they use numbered alternatives when the file system reports a clash. Other file-system-specific folding rules are not covered by the batch check, but a clash there does not overwrite a file.
- Before anything is written, each original is read and hashed through one open handle and must still match its recorded size and SHA-256; only then is the same handle read again into the temporary file and rechecked. A file whose content differs (for example a link swapped in at the path) is not written; a redirection to a file with the recorded content is not detected. This is partial protection, not confinement to the source folder: the first read still reads whatever the path leads to, and a file outside the folder with the recorded content could be rewritten between the two reads; a root-confined no-follow open is not built. Windows junctions and macOS are untested for this.
- Names longer than **200 bytes** are shortened at the stem to retain the extension (up to **16 bytes**, including the dot in code). These are byte limits, not character counts.
- A forced stop can leave `.pm-export-<pid>-<nanos>-<n>.part` in the destination. The next start says the last export did not finish (from a marker the export keeps in the library folder, best effort) and lists files in that folder named like that export's unfinished copies, without deleting them. Later exports also report matching names **over an hour old** (`leftoverTemps` in the report, names only); the app never deletes those possible leftovers automatically or offers to delete them. A matching name and age do not prove ownership. Delete by hand only after confirming no export is running and the file is not needed.

Verification: [export-limits.md](export-limits.md) records native Windows/macOS destination behavior and cancel/failure cleanup as unverified. A historical [Windows trial](windows-export-backup-restore-trial.md) on NTFS did verify skip/keep both, cancellation and normal cleanup; it did not cover FAT/exFAT, another drive, network/cloud-synced destinations, forced-stop leftovers or cleanup failure. Native Replace on real file systems is unverified for the current code. The earlier APFS trial found that a read-only file could be replaced and NFC/NFD or ß/SS names were not treated as one; the fixes are covered in code/unit tests but, per the limits document, have not been rerun there. Neither that older trial nor the unit tests establish the behavior of the current build.

## Library backup, restore and relink limits

Source: [Library backup](library-backup.md), [Relinking source folders](relink-source-folders.md), [relink.rs](../src-tauri/src/relink.rs), [Settings.svelte](../src/lib/Settings.svelte), and the [Windows trial](windows-export-backup-restore-trial.md).

- One backup runs at a time; the library is locked while the consistent catalog copy is made. Large catalogs have not been timed. The destination must support hard links; an existing backup is never overwritten (a clash adds ` (2)` and so on). A temporary copy that cannot be removed is reported by name and contains private catalog data.
- Backups include the catalog (including locations, local source-folder paths, flags, settings, and drawing geometry and placement). Original photos, source CAD files and preview cache are separate. Keep the backup private. Restore only trusted backups: source-folder paths in a restored catalog are not re-authorized, and the app can read files there. A restore clears every recorded file stamp, so the first check re-reads and re-hashes each original and marks it present only if its content matches; large libraries are untimed. It never writes to those source folders as part of restoration.
- Only one app instance may use a library, and only one restore may be staged. Applying a restore requires a restart. The prior database and its side files are kept together in a previous-library folder. The interrupted swap is designed to resume or stop safely when its checks fail; do not manually replace the running library or delete the prior files to clear a startup error.
- Relink checks both photo and drawing files by relative name, size and SHA-256. A matching name with different content, no matching files, or a location already used by another source folder prevents the change. Absent files stay missing. It cannot be cancelled or merge folders and it neither moves nor copies originals.
- Unverified: native current-build backup/restore and relink behavior on Windows/macOS, cross-OS restore, large-catalog backup timing, hard-link failures on removable/network file systems, durability across power loss (directory flushing is Unix-only), and relink/file-job overlap in a native run. The older Windows trial covered normal backup, staged restore, forced process interruption, retained old files, and the second-instance startup dialog; this is not verification of the current head. The other startup-error dialog paths and macOS startup dialog remain unverified in the cited record.

## CAD overlay limits

Sources: [DXF reader](../src-tauri/src/cad/dxf.rs), [curve handling](../src-tauri/src/cad/mod.rs), [drawing import](../src-tauri/src/drawing_import.rs), [geometry codec](../src-tauri/src/cad/codec.rs), and [drawing store](../src-tauri/src/drawing_store.rs). Reader version **2** reduces expansion limits compared with earlier stored drawings. Import and map display have separate ceilings.

| DXF reader limit | Value |
| --- | --- |
| File size | 64 MiB (64 * 1024 * 1024 bytes) |
| Expanded features | 500,000 |
| Generated points | 4,000,000 |
| Layer-name bytes in reader | 32 * 1024 * 1024 bytes (32 MiB) |
| Expanded block references | 1,000,000 |
| Entities visited including block expansions | 20,000,000 |
| Block nesting depth | 16 |
| Cells per block array | 10,000 |
| Model-space expansion batch | 4096 entities |
| Curve segment cap | 4096 |
| Curve approximation target | 0.01 m for known drawing units; 0.01 drawing units if unknown, subject to the segment cap |
| Stored geometry decoder expanded layer names | 256 * 1024 * 1024 bytes (256 MiB) |
| Map display features per drawing | 250,000 |
| Map display points per drawing | 1,500,000 |
| Map stored geometry bytes per drawing | 32 * 1024 * 1024 bytes (32 MiB) |
| Map expanded layer-name bytes per drawing | 64 * 1024 * 1024 bytes (64 MiB) |

Only ASCII DXF model-space linework and solid fills are read: LINE, LWPOLYLINE, supported POLYLINE (including curved bulges), ARC, CIRCLE, supported nested INSERT block references, SOLID and TRACE shapes, and solid-filled HATCH areas. A filled hatch is drawn only when its boundary is clear: each loop is built from polyline, line or circular-arc edges that join within the curve tolerance, a polyline loop is flagged closed or already ends where it starts, and no loop touches or crosses itself or another loop. Loops inside loops become holes by the hatch's own island style; nothing is joined, guessed or repaired. Patterned hatches, ellipse and spline edges, and boundaries over 20,000 points are listed as not drawn, and a hatch or SOLID with an unclear shape is listed as damaged. Checking fill shapes has a work limit for the whole file; once it is used up, later fills are listed as cut short and are not drawn. Fills are shown lightly shaded under the drawing's lines, in one colour; hatch colours, gradients and patterns are not reproduced. Geometry is flattened to 2D; it is not a full CAD renderer. Paper-space items, unsupported entities (including meshes, patterned hatches, text and splines), tilted-plane entities, bad block references and damaged items can be omitted. Oversized input files are refused; expanded drawings may be truncated or have block references omitted when limits are hit, with warnings. A successfully read drawing can still exceed a map-display ceiling and be refused for display. Reduce unneeded geometry or shorten layer names in a separate DXF, reimport and check the warnings. The app does not alter source drawings. Stored geometry is not automatically a fresh read of the source: add the file again to reload, and reconfirm placement if required.

LandXML 1.x files are read for the straight lines, circular curves and clothoid spirals of horizontal alignments, in the file's own coordinates (northing and easting are swapped into x and y). Sources: [LandXML reader](../src-tauri/src/cad/landxml.rs) (reader version **2**).

| LandXML reader limit | Value |
| --- | --- |
| File size | 64 MiB (64 * 1024 * 1024 bytes) |
| Features (one per unbroken run of segments) | 500,000 |
| Generated points | 4,000,000 |
| Alignment-name bytes in reader | 32 * 1024 * 1024 bytes (32 MiB) |
| XML events read | 20,000,000 |
| XML nesting depth | 64 |
| Spiral heading evaluations per file, refused spirals included | 50,000,000 |
| Spiral turn | at most one full turn |
| Curve and spiral segment cap | 4096 |
| Curve approximation target | 0.01 m for known units; 0.01 file units if unknown, subject to the segment cap |

The map display ceilings in the table above apply to LandXML drawings too. File size, XML nesting depth and XML event count are hard limits: a file over one is refused and nothing is stored. Features, points, name bytes and spiral work are budgets: when one is spent, reading stops, what was read so far is kept, and a truncation warning is shown. The segment cap can leave a very long, gently curving curve or spiral coarser than the approximation target; no warning is given for that.

Two kinds of content are left out in different ways:
- **Reported with a warning:** spiral types other than clothoid, chains, irregular lines, segments given by point references, and segments that contradict themselves (for example an end point that does not match the curve). A gap between segments starts a new line instead of being bridged.
- **Not read, with no warning:** elevations, stations and station equations, profiles, cant, and anything outside the horizontal alignments, such as surfaces and parcels.

A file with a DTD is refused. A coordinate system named in the file is kept only as a hint and shown beside the placement controls; it never places the drawing by itself.

### Placement limits

Sources: [register.rs](../src-tauri/src/cad/register.rs), [crs.rs](../src-tauri/src/cad/crs.rs), [DrawingCard.svelte](../src/lib/DrawingCard.svelte), [KnownCrsPicker.svelte](../src/lib/KnownCrsPicker.svelte), and [drawings.ts](../src/lib/drawings.ts).

| Limit | Value or effect |
| --- | --- |
| Local control fit | At least 2 distinct controls, with a third recommended to check the fit; 12 rows maximum in the UI, 1000 controls maximum in the solver. |
| Local fit radius | 50,000.0 m from the tangent point; local-plane error is about half a metre there. Not intended for drawings spanning regions. |
| Local fit warning | More than 0.5 m largest control miss prompts checking; scale disagreement of more than 2% from a declared unit prompts a warning. These are not survey accuracy guarantees. |
| Known coordinate systems | About 2,000 projected systems, listed in `src-tauri/src/cad/crs_catalog.tsv` (made by `tools/gen_crs_catalog.py` from the EPSG registry as shipped with PROJ) and in `cad/crs.rs`: WGS84 UTM zones 1-60 north and south; US State Plane (NAD83, NAD83(HARN) and NAD83(2011), in metres and US survey feet, by zone); NAD83(CSRS) and Canadian MTM; ETRS89 UTM, Lambert-93 and other ETRS89 national grids; GDA94 and GDA2020 MGA; NZGD2000 including NZTM; SIRGAS, MAGNA-SIRGAS, JGD2000/2011 where easting and northing are listed, CGCS2000, and other modern-datum grids. Their datums are treated as identical to WGS84 and no datum grid is applied, so a real survey can differ by a metre or more depending on the datum realization and epoch. A short curated list on older datums (British National Grid, Irish Grid, RD New, Swiss and German Gauss-Kruger) is moved to WGS84 with one published Helmert shift (the app's own approximation, not EPSG data), which can be several metres off. Not included: systems that need a shift grid (NAD27, ETRS89-to-ED50, Pulkovo and similar), oblique Mercator systems (proj4rs does not reproduce them), local urban grids, and systems whose axes are not easting and northing. Every generated system is checked against PROJ at three points in the tests, and each code keeps its own area of use. The catalog is reproducible with `tools/gen_crs_catalog.py --check` using the pinned versions in `tools/crs-catalog-requirements.txt`. "Suggest from my photos" ranks them by how near the drawing lands to places where photos were taken: it compares up to 100,000 distinct places (about 100 m cells), says so when the library had more, supports drawings in metres, feet or US survey feet only, and is a guess that still needs a region or known places to confirm. Unknown units prevent known-system placement unless a DXF unit override is chosen. |
| Known-system region confirmation | At most 2 degrees on each side; checks the drawing's center against the box. |
| Known-system control confirmation | At least 1 place; UI maximum 8 rows, backend maximum 20 controls; every control must land within 50 m. |
| Datum approximation | NAD83 is treated as identical to WGS84; they differ by about one to two metres in North America, and no datum grid is applied. |
| Drawing opacity | 10% to 100%, in 5% steps in the UI. |

Region confirmation and a successful mathematical fit are not proof that a coordinate system or controls are correct. Local fitting is translation, rotation and uniform scale, not rubber-sheeting. Check known independent locations. No survey-grade accuracy is claimed. Real project drawing compatibility, large-overlay performance and native display/reload/placement at the current head are unverified.

### DXF unit override

Sources: [drawing store](../src-tauri/src/drawing_store.rs), [db.rs](../src-tauri/src/db.rs) (library schema **9**) and [DrawingCard.svelte](../src/lib/DrawingCard.svelte).

- Offered only for a DXF whose unit is unknown. The choices are metres, international feet and US survey feet, or no override. LandXML drawings and DXF files that declare a unit cannot be overridden.
- The choice is stored in the library catalog with the drawing, so a catalog backup carries it. It is never written to the source file. The app cannot check that the chosen unit is the one the drawing was made in; a wrong choice scales the drawing wrongly.
- Curves keep the detail they were read with (0.01 drawing units for a file without a unit). Changing the unit does not read the file again or recalculate that detail.
- Changing the unit changes the drawing's revision. A placed drawing is taken off the map after a confirmation: a known-system placement is cleared, and control points are kept as a proposal to check and save again.
- Unverified: native display and placement after a unit change, and restoring a library with an override on another operating system.

## Print to PDF limits

Sources: [Print to PDF: known limits](print-limits.md), the [print module](../src-tauri/src/print/) and [PrintPanel.svelte](../src/lib/PrintPanel.svelte).

- One page at a time, on Letter, Legal, Tabloid, A4 or A3, landscape or portrait, with half-inch margins. The page prints the map's current area as read from the map when **Preview page** is pressed; it is refused while the map is loading, moving, turned or tilted. A view wider than one world is printed as one world.
- Vector drawing of photos and drawings only: each photo is its own dot, drawings are orange with light fills whatever their map opacity, and no background map (local or online) is printed.
- A page holds at most 100,000 drawing lines and 2,000,000 drawing points in all; a larger page is refused.
- The page is rebuilt from the library and refused if a photo or drawing no longer matches what the map showed. The preview is read back from the PDF bytes that Save writes, and Save is offered only once the preview has been shown.
- Saving uses a hard link like export, so FAT, exFAT and some network shares are refused. An existing file is replaced only after the app's own confirmation and only while it is still that exact file.
- Unverified: native save and replace dialogs on Windows and macOS, and that the preview matches the saved file on those systems.

## Online maps and privacy

Sources: [provider evidence](b3-provider-evidence.md), [tiles.rs](../src-tauri/src/tiles.rs) and [Settings.svelte](../src/lib/Settings.svelte).

- Three keyless sources are enabled, each from one fixed host: USGS The National Map Imagery Only (`https://basemap.nationalmap.gov`, public domain, about 1 m in the lower 48), EOX Sentinel-2 cloudless 2016 (`https://tiles.maps.eox.at`, CC BY 4.0, about 10 m) and OpenStreetMap standard street tiles (`https://tile.openstreetmap.org`). No charge, best effort, no SLA; any provider may refuse access. EOX allows commercial apps on the free 2016 endpoint "provided traffic is reasonable" and names 2018 onward as non-commercial or paid, so only 2016 is used. No eligible higher-resolution worldwide option has been identified under the no-account, no-key, no-paid-service constraints. No prefetch, pre-seeding, `.mbtiles` creation or offline download; online maps are display only and never printed. The USGS and EOX hosts, EOX over HTTPS at zoom 14, and what USGS sends outside its coverage have not yet been checked from a desktop build (tests use a local server).
- Google satellite and street maps are Google's plain embedded map page (`https://www.google.com/maps?...&output=embed`, an address format Google does not document), loaded in a frame under the app's transparent map. The security policy's `frame-src` allows that one page and nothing else; everything else in the window stays as before. The frame is not clickable, has no referrer, is sandboxed to scripts and its own origin (no pop-ups, forms or top-level navigation) and is shown only with the library's full online-maps consent, which the window checks; native code does not see these requests. While Google is shown the map keeps whole zoom steps, up to zoom 19, so Google's page lines up; it is reloaded for each new view, so moving the map shows the old page shifted and scaled until the new one loads. Google's logo and copyright, along the bottom of its page, are never covered or cropped at rest; a 56 px strip along the top of the page is clipped so its "Open in Maps" card is not shown (the map panel keeps its size), and the app's own credit for Google is the single word "Google". Google's terms let a map be embedded without permission and annotated with points, lines and labels, but not exported or used with other maps, so Google imagery is never printed. **Unverified:** the address format, satellite at `t=k`, alignment with the app's map, Google's deepest zoom in a given place, and how the page behaves in WebView2 and WebKit have not been checked from a desktop build.
- Esri World Imagery and MapTiler satellite are offered only once the owner saves their own key, each kept in `map-keys.json` in the app data folder like the own source (plain text, owner-only on macOS and Linux, the folder's inherited access on Windows; never in the library, a backup or an export). Native code checks the key's shape (8 to 2,000 letters, digits, `.`, `_`, `-` or `~`), sends it only to the service's fixed host (`https://ibasemaps-api.arcgis.com` with `token=`, Esri's documented basemap tile path for World Imagery; `https://api.maptiler.com` with `key=`, the 256-pixel satellite JPEG path), and never repeats it or the address in errors. A refusal (401, 403, 429) pauses that service and is shown as "turned down your key, or its free allowance is used up"; nothing falls back to another service. MapTiler's 204 for an empty tile is shown as a gap. Changing a key retires that service's client; removing it deletes its cached tiles. Caching follows each response's `Cache-Control`, as Esri's terms allow; MapTiler's Free plan allows a temporary single-user cache. Neither service's imagery is printed: MapTiler's Free plan grants no print or export rights, and Esri's static-output right is left for a later print change. **Unverified:** both endpoints, the token form, MapTiler's 256-pixel tiles and logo, and the free allowances, from a desktop build with real keys.
- One more source can be added by the person: an https XYZ tile address on a public host name, with a required credit line, kept in `custom-imagery.json` in the app data folder (never in the library, a backup or an export; it is plain text because the address may hold a key, created owner-only on macOS and Linux and with the folder's inherited access on Windows, which is a stated limit). Native code checks it (https only, no IP address, port other than 443, user name or local name, one fixed host, `{z}`, `{x}` and `{y}` or `{-y}` present) and applies the same limits as the built-in sources. Each connection is also limited to public addresses: the name is looked up by the app, non-public answers (loopback, private, link-local, shared, documentation, multicast and IPv6 forms that embed them) are dropped on every lookup, and system proxy settings are ignored for this source, so it cannot be used through a proxy. Every save gets a new random id with its own cache folder, requests name that id and are refused once it is replaced, and a replaced client saves nothing more; leftover folders are removed at start. Consent: the own source needs the library's full online-maps consent; a library with street-only consent from before the extra services existed never contacts it until the person allows all services. Cache folders other than the current id are cleared only if they have the exact generated name, and then only of what the cache writes. A settings file edited by hand is unsupported: it is re-checked, and an edited address gets a new id and an empty cache. Error text for this source never repeats the transport's wording. The form handles the address while it is typed; afterwards the window sees only the host, credit and id. Live behaviour against a real provider is unverified.
- Opt-in is off by default and per library. A library opted in before the aerial and satellite sources existed agreed to OpenStreetMap only; the native side keeps it to that source until the person allows the others in Settings. Only tile coordinates are passed to the fixed native request route; the provider can see the network address and viewed area. No photo files, photo details or local paths are sent in tile requests. Turn the option off to stop new requests. A request admitted before opt-out may still open its connection afterwards (the accepted boundary is logical admission, not transport-level cancellation), and data already sent cannot be recalled. Restoring a backup resets online maps to off. Cached tiles remain until cleared and are not shown while disabled. Attribution is displayed; opening the credit link intentionally opens the provider's copyright page.
- **Known limit, Windows: network connections from WebView2.** On Windows the app's window is drawn by Microsoft Edge WebView2, a component of Windows that many apps share. With online maps off, WebView2's processes were observed making outside connections, including configuration and update requests that a static test page with no Photo Mapper code also made ([Windows attribution report](b5-egress-windows-attribution.md)). After WebView2's stored data was reused, two connections from its browser process stayed unattributed: their service, purpose and contents, and whether they carry anything from the app, are unknown. No outside connection from Photo Mapper's own native process was sampled in those runs. The owner accepted this remaining uncertainty as a limitation of the Windows privacy commitment on 2026-12-13 ([decision](https://github.com/raisinbran/Photo-Mapper/issues/142#issuecomment-7684678094)). This is a stated limitation, not a measured pass. Turning off some of WebView2's update or safe-browsing lookups for the app's window is a possible later change that would need its own decision.

| Tile handling limit | Value |
| --- | --- |
| Maximum tile zoom | 19 |
| Largest tile accepted | 512 * 1024 bytes (512 KiB) |
| Simultaneous requests | 2 (app limit, not a provider quota) |
| Default cache lifetime without usable response directives | 7 days (7 * 24 * 3600 seconds) |
| Maximum cache lifetime | 30 days (30 * 24 * 3600 seconds) |
| Disk cache budget | 256 * 1024 * 1024 bytes (256 MiB); oldest tiles pruned |
| Cooldown after service refusal/failure | 5 * 60 seconds (5 minutes) |

The cache honors cache-control and revalidates stale tiles; redirects are refused. Historical [macOS](b3-macos-results.md) and [Windows](b3-windows-results.md) tests report cache clearing and online-map behavior. Live provider behavior and policy compliance on this exact build are unverified. The providers enabled are listed above; USGS imagery quota and print rights are unverified, and Google Map Tiles and Azure Maps remain excluded because both need a billing account or subscription.

## Distribution and third-party notices

The app is for trusted internal testing, not an approved public release. Use the [local build procedure](b4-build-procedure.md); do not disable system security. macOS builds are ad-hoc signed, not notarized, and Windows builds are unsigned. The [real-download trial](b4-real-download-results.md) observed first-open security blocks/prompts on the tested Mac and Windows executable. Other OS versions, reputation/security policies, actual installer install/uninstall and current exact-head packages are unverified. A cross-built Intel Mac executable was not run. Older than macOS 14, an isolated test profile uses the shared WebKit store; full UI-preference isolation is unverified there.

See [Third-party notices](../THIRD_PARTY_NOTICES.md), [generated licence review copy](../THIRD_PARTY_LICENSES.txt), [dependency inventory](b4-dependency-inventory.md), and [build procedure](b4-build-procedure.md). The following records describe notice coverage, not a licensing clearance:

- The Rust lockfile has 472 entries: the app's own crate plus **471 registry packages**, of which **453 are normal or build dependencies and 18 test-only** (the generated, CI-checked inventory). The notices file previously said 468; it now says 471. **Five MPL-2.0 packages** (`cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, `selectors`) are used unmodified. npm has **128 packages: 26 runtime and 102 dev**. Lockfile classification does not establish what ships; the actual shipped set is unverified.
- The notices list **7 packages** still without a licence text: `libappindicator-sys` (Linux only, declared Apache-2.0 OR MIT, no repository in its metadata), plus six npm packages: `is-reference`, `locate-character` and the four Linux `@rolldown` / `@tauri-apps/cli` binaries. Do not infer that dev-only or optional packages are not shipped without bundle inspection.
- Some missing licence files were supplemented from upstream at the exact pinned version. Packages offering a licence choice use MIT. `selectors` has a generic MPL-2.0 text, not its upstream notice. `proj4rs` and `proj4rs-geodesic` have generic MIT texts without copyright lines, not the authors' own notices; their licence file or copyright line must be obtained before distribution. The review copy omits email addresses and is not an unmodified notice set.
- The bundled `THIRD_PARTY_LICENSES.txt` is the partial, redacted review copy, not the generated per-platform candidate. Its appended notices cover the Rust standard library (Rust **1.97** toolchain), `ring`'s `third_party/fiat/LICENSE`, `regex-syntax`'s `LICENSE-UNICODE` and where MPL-2.0 source can be obtained. NSIS and WiX installer tooling are not covered. The full file is generated/checked on Linux x64 only; without `--platform` the generator exits **2** on Windows/macOS, as the notices state. Candidate notices produced with `--platform` are not verified distribution notices.
- The handwritten notices record the resource in a Linux deb only. Later [macOS](b4-macos-results.md) and [Windows installer](b4-windows-installer-results.md) evidence at main `fa50fff` found the resource in the macOS `.app`/`.dmg` and extracted Windows MSI; NSIS lists the file in its installer script, but the setup executable was not extracted. The packaging check at the current revision remains unverified. The build procedure's binary scan saw **74 of the roughly 300 crates** in the Linux build, **65** on Windows x64, and **73** each on macOS arm64 and x86_64, none missing from their candidate sets. Only crates with embedded paths were visible; this is partial evidence, not proof of complete notices. Scan exit status **0** means none missing among the visible crates, **1** means a missing crate, and **2** means a usage/read error or no embedded crate paths (inconclusive).

Complete unmodified upstream notices, actual packaged dependency coverage, installer-tool notices, current native package inspection and build-tool provenance remain open. These notes do not certify that any distribution is compliant.
