# Photo Mapper help

Photo Mapper is an internal, local-first photo map. It reads locations and other details stored inside your photos, keeps a catalog on your computer, and leaves the original files where they are. It does not upload your photos. Online maps (aerial photos, satellite and street) are optional and off by default.

For exact limits and outstanding checks, see [Release notes and limits](release-notes-and-limits.md).

## Open the app for the first time

The app is not signed with a paid certificate, so a copy downloaded from elsewhere is held back the first time it opens. A copy you built yourself opens directly.

- **macOS:** the system says **"Photo Mapper" Not Opened**. Click **Done** (not **Move to Trash**), then go to **System Settings > Privacy & Security**, click **Open Anyway** next to Photo Mapper and enter your password.
- **Windows:** Microsoft Defender SmartScreen says **Windows protected your PC**. Click **More info**, check that the app is `photo-mapper.exe`, then click **Run anyway**.

This is needed once per copy. Never turn off Gatekeeper, SmartScreen or your antivirus to open the app.

## Import photos

1. Keep your originals in a folder you intend to keep. Choose **Import** in the sidebar and select JPEG (`.jpg` or `.jpeg`) or PNG files in the file picker.
2. Wait for the import result. It reports new, updated, unchanged, duplicate and failed files. If you cancel, completed work is kept.
3. Open **Map**. Photos with usable GPS coordinates appear on the map; photos without a location remain in the **All** list. The app does not guess missing coordinates or add GPS data to an original.

The catalog references your files rather than copying them. Identical files under different names are detected as duplicates. If an original is moved, changed or unavailable, the catalog can retain its location but mark the original missing. Reimport an intentionally changed photo to update its record. For moved folders, use the relink steps below. Keep separate copies of the originals if they matter to you.

## Explore the map and photo list

- Drag to pan and scroll to zoom. The plain background works without internet access. There is no satellite or terrain layer.
- Click a cluster to zoom in. Photos at the same location can be chosen from a group without moving their coordinates. Photos that stand alone show a small picture above their dot (up to 24 at a time, never overlapping, nearest the middle first). Hover a picture for the larger preview above it, or click it to select the photo. Hover over a cluster for its photo count and up to three previews. Hover over a photo marker for a small preview; click a marker or list row to select a photo. The selected preview appears above the list. With the list focused, use the arrow keys to select and Enter to go to a located photo.
- Use **All** for matching photos anywhere, including photos with no location. **In current view** limits the list to matching photos whose coordinates are within the visible map. Pan or zoom to change that list; the scope does not filter the map itself.
- **Sort** orders the list by order added, date taken, file name or camera. Photos with no date or camera come last either way. File names compare numbers by value (IMG_9 before IMG_10) and follow your computer's language settings for letters. Sorting changes the order of the list only: it does not change which photos match, the map, or the order in which an export copies files.
- Select a photo and click **Flag** to mark it for later, or **Flagged** to unmark it. Flags are saved locally.
- If originals are missing, **Show photos whose original is missing** controls whether their records are included in the map and list. A cached preview may still be available; that is not a copy of the full original.

If the map has no points, check the import summary, the missing-original toggle and the filters. If there are no located photos to show and no placed drawing, the map area has no map; a placed, visible drawing brings the map up and the view is framed on it; photos without GPS still appear in **All**. If the filters alone hide the points, clear the filters. Drawings are not a way to add photo locations.

## Filter photos

The filters above the list apply to both the map and the photo list. Export uses the resulting list, including its selected scope.

**File name contains** is always shown. Click **More filters** to show or hide the others, so the photo list stays in reach in a small window. While they are hidden, the button says how many of them are on, for example **More filters (2 on)**, and they still apply. They start shown when one of them is already on.

- **File name contains:** type part of a file name. Capital and small letters match each other, including Greek and other alphabets; spaces before and after the text are ignored. Otherwise the text is matched exactly: it is not a folder search or a pattern, and a letter is not matched by a spelled-out form (ß does not match "ss").
- **Camera:** select a camera from the catalog, or **Any**.
- **From** and **To:** set either or both calendar dates. Both endpoints are included. Dates are the camera's recorded calendar dates; no time-zone conversion is applied to this filter.
- **No date:** **Hide when dated** includes undated photos when no date range is set, and hides them when a date bound is set. **Include** keeps undated photos alongside matching dated photos. **Only these** shows only undated photos and ignores From/To.
- **Project:** shown once you have a project. Choose one project, **In no project**, or **Any**.
- **Tags:** shown once you have a tag. Click a tag to turn it on or off. With more than one on, a photo needs every one of them.
- **Map area:** move the map to the place you want, wait for it to stop moving, then click **Use map view as area**. Only photos with a location inside that area match, edges included; photos without a location are left out. Moving the map later does not change the area. **Show area** moves the map back to it, and **Remove area** removes it. This is separate from **In current view**, which follows the map as it moves and changes the list only.
- **Clear:** remove the file name, camera, date, map area, project and tag filters. It does not change the list scope or missing-original toggle.

## Group photos in projects and tags

Projects and tags group photos without moving, renaming or changing the originals. A photo can be in several projects and have several tags. They are kept in the library and come back with a backup.

1. Choose **Projects** in the sidebar. Type a name and click **Add project** or **Add tag**. Names can be up to 128 characters. Within projects, and within tags, names that differ only in capital letters count as the same name, so two projects can't be called "Site A" and "site a". A project and a tag may share a name. **Rename** and **Delete…** are on each row; deleting a project or tag keeps its photos in the library.
2. On the **Map** screen, under the photo list's filters, choose a project or tag and either **Selected photo** or **Listed photos (N)**, then click **Add** or **Remove**. **Selected photo** changes only the photo selected in the list; if no listed photo is selected, Add and Remove stay off. **Listed photos** always asks first and names the count, and the question is cancelled if the list changes. The listed photos follow the filters and scope, so filter the list first to pick a set. One change can cover up to 10,000 photos; filter the list further for more.
3. The selected photo's projects and tags are shown above those controls.

The sample points shown before any import can't be put in projects or tagged.

## Remove photos from the library

Removing a photo takes it out of the library only. The original file on your disk is not changed, moved or deleted.

1. Under the photo list, click **Remove from library…**. Choose **Selected photo** or **Listed photos (N)**; the listed photos follow the filters and scope. The question names the count, and it closes without removing anything if the list or the selection changes.
2. Click **Remove**. One removal can cover up to 10,000 photos.

A removed photo's flag and its project and tag links are removed with it. Its source folder stays listed. To bring a photo back, import the file again: it comes back as a new photo, without its old flag, projects or tags.

Its small preview stays in the library folder's preview cache: the app deletes no files when removing photos, because a cached preview is an ordinary file that could itself have been imported as a photo. A preview is a small copy of the picture itself, without its location or camera details.

Removal is not queued: while an import, file check, export, relink, backup or restore is running, the button is off, or the app says to try again once it finishes. Export, import and relink stay off until the list has reloaded after a removal. An export that was opened before a removal has to be opened again. A PDF page that was already prepared for printing can still be saved as it was.

If the list cannot be reloaded after a removal, the app says the photos were removed and offers **Reload the list**. Until a reload works, the list may still show the removed photos, so export and removal stay off.

## Export original photos

1. Choose **All** or **In current view**, set the filters, and check the list and count. Click **Export originals (N)…**. Known missing originals are excluded; the selection is fixed when the export panel opens.
2. Choose **Choose folder…**. Use a destination on a file system that supports hard links (see [export limits](export-limits.md)). Review the name-conflict summary before exporting.
3. If there are conflicts, choose **Keep what is in the folder and skip those photos** (default), **Keep both** (uses numbered alternatives such as `name (2).ext` when necessary), or, if offered, **Replace**. Replace is irreversible and is restricted to eligible, different regular files listed in the preview that have not changed. It never replaces identical files, folders, links or read-only files.
4. Click **Export** (or **Replace N and export**). Review the result for each file. Cancel stops further copies; the current file may finish. Completed copies stay in the destination.

The app copies the original bytes, including GPS metadata and camera details. It does not export edited images or a map. Treat the exported photos as privately as the originals. If a source cannot be read or has changed since import, it may not be copied. If the app cannot remove a temporary copy after an export, the result shows its file name at once with a warning: it can hold the same private data as your photos, so delete it yourself. If the app is stopped while an export runs (forced to quit, or it crashes), the next start says that the last export did not finish and names the folder. Each copy it finished was checked before it got its name, but the app cannot tell which copies those were. To finish, export again, review the name conflicts it shows, and check the skipped and failed photos in the result: skipping protects a file already in the folder, which may be a different photo that happens to have the same name. The notice also lists files in that folder named like that export's unfinished temporary copies. The app never deletes them, because exports, backups, print and restore all use such names, so a name does not prove which one made a file. They can hold the same private data as your photos: once you have checked that they are not needed and no export, backup, print or restore is running, delete them yourself. The notice depends on a small note the export keeps in the library folder; if that note could not be written, or the computer lost power before it was saved, the next start may say nothing. Other temporary-looking files are listed by a later export only if they are over an hour old; see [Release notes and limits](release-notes-and-limits.md#export-limits) before deleting any.

Very long file names are shortened in the export folder. A name longer than 200 bytes (often fewer than 200 characters, since accented and non-Latin letters take more than one byte) loses the end of the part before the extension. An extension of up to 16 bytes, counting the dot, is kept. The original file keeps its name.

## Back up, restore and relink

### Back up

Go to **Settings > Library > Back up library…**, choose a folder and check the result. The app makes a checked SQLite catalog copy without overwriting an existing backup. The backup contains photo records, GPS data, capture details, flags, settings, source-folder paths and stored drawing data. It does not include the original photos, original CAD files or preview cache. Keep a separate backup of those original files. Protect the catalog as private data, including when you transfer it.

### Restore

1. In **Settings > Library > Restore**, click **Choose a backup…** and select a backup you made or fully trust. A restored catalog can name folders on this computer, and the app can read files there. It does not ask you to approve those source folders again. A restore clears the stored file fingerprints, so after restarting the app re-reads and re-hashes every original before marking it present; this can take a while for a large library.
2. The app checks the file and stages the restore. The current library is still in use; **Cancel the restore** is available until you restart.
3. Quit and reopen Photo Mapper. The app checks the staged copy again and keeps the previous library and its database side files in a `previous-<UTC time>` folder. Read the restore result in Settings. It does not delete the previous library automatically.
4. If original files are missing, make the files available and relink the folders as needed. Do not manually overwrite a live catalog with the backup. If startup reports that a restore cannot resume, keep the library and previous-library folders intact and investigate the message before making changes.

Only one app instance can open a given library at a time. Moving a library between operating systems and recovery after power loss remain unverified. See [Library backup](library-backup.md) for technical details.

### Relink moved source folders

Go to **Settings > Library > Source folders**. For the relevant folder, click **Choose new folder…** and select its new location. Keep the same relative file names and contents. The app checks the original bytes against its catalog for both photos and CAD drawings. If any matching-name file differs, or none matches, nothing is changed. Files absent from the new location remain missing. You can choose the same folder again to check files copied there later. A location already used by a different source folder is refused. Relinking neither moves nor copies originals and cannot merge folders. It can take time and cannot be cancelled.

The current native relinking workflow is unverified on macOS and Windows. See [Relinking source folders](relink-source-folders.md) for technical details.

## Add a CAD overlay

1. In your CAD program, save a copy as an ASCII DXF or a LandXML file (`.xml` or `.landxml`). Choose **Drawings > Add a drawing…** and select it. Photo Mapper reads 2D linework only: from a DXF, supported polylines, arcs, circles, block references and solid fills (solid-filled hatches with their holes, and SOLID shapes), which are shown lightly shaded; from LandXML, the lines, circular curves and clothoid spirals of horizontal alignments. DWG, DGN, binary DXF, patterned hatches and full CAD rendering are not supported. Read any warnings about omitted geometry. If a LandXML file names a coordinate system, it is shown as what the file says; it is not applied until you choose and confirm a system.
2. Expand **Placement**. A new drawing stays off the map until placed. Choose one of the following methods:
   - **A known coordinate system:** use this when you know the drawing's system and its units. Search the limited list of supported systems by name or EPSG code. Confirm with **A region** (a small longitude/latitude box) or **Places I know** (matching drawing X/Y and map longitude/latitude). A region only checks the drawing's middle, not its entire shape. Suggestions narrow the list; you must still choose the system. Click **Place with this system**. This method needs the drawing's unit: a DXF that declares none needs a **DXF unit override** first (see the next step). NAD83 is approximated, not precisely transformed.
   - **DXF unit override:** if a DXF does not say what unit it was drawn in, its card says the unit is unknown and offers **DXF unit override**. Choose **Metres**, **International feet** or **US survey feet**, or **No override** to go back. Choose the unit the drawing was really made in: the app cannot check it, and a wrong unit puts the drawing at the wrong size. The choice is saved with the drawing in the library, so a backup includes it; the file itself is never changed. If the drawing is already placed, the card asks you to confirm with **Change unit**, because a new unit takes the drawing off the map. The control points you entered are kept for you to check; save the placement again, or place it again with a coordinate system. Curves keep the detail they were read with; a unit change does not read the file again. LandXML files, and DXF files that declare a unit, have no override.
   - **Control points:** enter at least two distinct corresponding points in the drawing and on the map. Use decimal-degree longitude and latitude (west and south are negative). Add a third or more to check the placement. Click **Check the fit**, inspect the control misses and scale warning, then **Save placement**. This is a local fit, not survey-grade georeferencing.
3. On the drawing's card in **Drawings**, use **Show on the map**, **Opacity** and the individual **Layers** checkboxes to control appearance. Then return to **Map**: a placed drawing is drawn underneath the photo markers when the map is available.
4. To reread a drawing, add the same file again. If the geometry has changed, review and save its placement again as prompted. A failed reread can leave the last good read marked out of date. **Take off the map** clears placement; **Remove from library…** removes the catalog drawing, not the file on disk.

Large or complex drawings can be incomplete or refused on the map even if import succeeds. Read the separate [DXF limits](release-notes-and-limits.md#cad-overlay-limits). Reduce unneeded layers in a separate DXF and import it again if necessary. Real project drawings and survey accuracy are unverified; always compare against known independent locations.

## Opt in to online maps

In **Settings > Online map**, tick **Show an online map under my photos**. The setting is off by default and stored per library. Then pick the map in the top-right corner of the map:

- **Aerial photos (US)**, the default: USGS aerial photos, about 1 m per pixel in the lower 48 states. Outside the US the service has no imagery. When it sends nothing for part of the view, the map says so in one line and mentions the satellite map; that line only reports what the service sent, so it can also appear if the service has a fault.
- **Satellite (world, 2016)**: EOX's worldwide 2016 satellite map, about 10 m per pixel. Good for context; too soft to see site detail. Zoomed in further, the map enlarges it.
- **Google satellite (embedded)** and **Google street map (embedded)**: Google's own embedded map page, shown under your photos and drawings. The app's map stays in charge: you pan and zoom it as usual, it settles on whole zoom steps so Google's page lines up, and Google's page is reloaded for each new view (it follows the move until the new one has loaded). Google's credit stays visible along the bottom of the map, and the app adds no credit of its own over it. Google's page is not clickable: on a map at least 552 pixels wide its layers button is cut off the left edge and its camera button is greyed out; on a narrower map its layers button is greyed out. Pointing at either button, or at Google's links along the bottom, says that they don't work here. Google's page goes no nearer the poles than 85° north or south, so the map stops there too while a Google map is shown. Google sees the map area you view and your network address and may set its own cookies. The app sends Google the centre of your view rounded to a grid of 128 map pixels, within about 20 m at the closest zoom and twice that for each step out, so after **Show on map** (which centres the view on a photo) Google is sent a place near the photo, not its own position. To keep Google's page lined up with your photos, the map moves itself up to half a grid cell (64 pixels) after you pan or zoom, so the page's centre sits on the grid; after Show on map the photo can sit up to that far from the middle. Within half a cell of 85° north or south, the latitude is rounded to 85° itself. Google's map can be printed under a PDF page, captured from the window (see below).
- **Street map**: OpenStreetMap's street tiles.

None of these needs an account or key. They are public services, best effort and not guaranteed. When enabled, the map requests tiles for the area you view from the chosen service. The service can see your network address and the viewed map area, which can reveal the general area of your photos even though the app does not send photo files or photo details. **Show on map** centres the view on a photo, so the service can then work out where that photo is, closely. For confidential work, leave the option off unless use of the service is permitted. The choice of map is remembered on this computer.

A library that had the online map turned on before the aerial and satellite maps were added agreed to the OpenStreetMap street map only, so it keeps showing just that map. The other two appear in the picker as needing your OK, and Settings has an **Allow aerial photos and satellite** button. Turning the setting off and on again also agrees to all of them, including your own source below. A library with street-only consent never contacts your own source either until you allow it.

- **Esri World Imagery** and **MapTiler satellite**, optional, with your own key: these appear in the picker only after you save your own key in **Settings > Online map > Map services with your own key**. You never need them; every other map works without one. Each needs its own free account that asks for no card: an ArcGIS Location Platform account with an API key that can use basemaps, or a MapTiler Cloud account on the Free plan, which is for non-commercial use only. Never turn on pay-as-you-go or add a payment method; without one, the service stops sending imagery when the free allowance runs out, and the map then says the service turned down your key or its allowance is used up. The key is kept like your own source below (in the app's own settings file, never in the library, a backup or an export, and never shown to the rest of the window after it is saved). Removing a key also deletes that service's cached tiles. Esri shows "Powered by Esri" and its imagery credit on the map; MapTiler shows its logo (which opens maptiler.com) and its credit. Esri's imagery can be printed under a PDF page, for your own use. MapTiler's can be printed only if your MapTiler plan includes map printing (Flex or Custom; the Free plan does not), on A4 paper (MapTiler allows up to A4, and Letter is slightly wider), and the Publish panel asks you to say so.
- **Your own source**: in **Settings > Online map > Your own imagery source**, add an XYZ tile address (such as `https://tiles.example.com/{z}/{x}/{y}.jpg`, or `{-y}` for flipped rows) for a service your organisation already has the right to use, plus the credit line it asks for, which is shown on the map. Only https addresses on a public host name are accepted (no IP addresses, ports other than 443, user names or local names). The app connects only to public addresses: it refuses a name that points to a private, local or otherwise non-public address, and it ignores system proxy settings for this source, so a source that is only reachable through a proxy or on a company network will not work. The address is saved as readable text in the app's own settings file on this computer (owner-only access on macOS and Linux; on Windows the same access as the rest of the app's data folder), not in the library, so backups and exports never carry it. The Settings form handles the address while you type it; once saved, the rest of the window sees only the host name. Saving a changed or replacement source or removing it starts a fresh tile cache for it. It uses the same Online map switch, limits and cache as the other maps, and the host you enter sees the map area you view and your network address.

Turn the setting off to return to the local background and stop new tile requests. Previously cached tiles remain on disk but are not shown while disabled. Use **Clear cached map tiles** to remove the local tile cache for all the maps, your own source included; while the online map is on, the map in view caches tiles again as it loads them. Turning the setting off stops new requests, but it cannot recall data already sent. A request the app had already admitted before you turned it off may still open its connection and finish afterwards; there is no way to cancel it at the network level. Restoring a backup always turns online maps off, whatever the backup held, so turn it on again in Settings if you want it. If the service is unavailable or sends something unusable, the map says online tiles are unavailable and photos remain visible on the local map. Each map shows its credit in the bottom-right corner; the OpenStreetMap credit links to its copyright information in the browser when you choose it.

On Windows, the app's window is drawn by Microsoft Edge WebView2, which makes some connections of its own even with online maps off; see the known limit in [Release notes and limits](release-notes-and-limits.md#online-maps-and-privacy).

There is no offline tile download or terrain basemap. The map shown can be printed under a PDF page (see below). See [provider evidence](b3-provider-evidence.md) for the source and service constraints.

## Publish the map view to PDF

1. On **Map**, show the area you want and set the filters and drawings as you want them printed. Let the map stop moving, and keep it facing north and flat (not turned or tilted).
2. Click **Publish** in the sidebar. If it is greyed out, hover over it for the reason.
3. Enter a **Title** and, if you like, a **Subtitle**. Choose the **Paper** (Letter, Legal, Tabloid, A4 or A3) and **Landscape** or **Portrait**. Click **Preview page**.
4. Check the preview. It is drawn from the PDF that will be saved, so it shows exactly what the file holds. Moving the map afterwards does not change it; use **Change settings** and **Preview page** again for a new page.
5. Click **Save PDF…** and choose a name. If a file already has that name, the app asks you itself before replacing it.

The page is a vector drawing of the photos and drawings only: each photo is its own dot, even where the map groups photos into a number; drawings that are switched on and placed are drawn in orange with light fills, whatever their opacity on the map; the margins are half an inch; the page also has a title, a scale bar and a legend.

When an online map is shown, **Include the map imagery** is ticked: the app downloads that map's imagery for the page's area at about 200 dots per inch (less where the map has no more detail, or for a very large area) and prints it under the photos and drawings, with the map's credit at the bottom of the page. Untick it for a page on white. Downloading can take a minute for a large area or many pages; if part of it fails, the app says so and makes no page. The street map from OpenStreetMap's volunteer servers is printed at a coarser zoom over a large area, to stay within their usage policy. Google's embedded maps have no tiles the app may download, so the app captures them from its own window instead: when you make the page, the window shows only Google's map and a short note, moves the map over each page's area at a whole zoom step, waits for Google's page to load, and takes a picture of it; the map goes back where it was afterwards. Keep the window open and leave the map alone until the note goes away; a page can take several pictures and a set of many pages several minutes. Pictures leave out the edges where Google puts its own buttons and box. Google's credit line, with the names of its imagery providers, is captured from the foot of every picture. Each page carries Google's credit once, over the bottom right of its map: the word Google and every different credit line captured for that page, side by side in one row no taller than a single line (a line shown again is printed once; the row is made smaller to fit the map's width, and no line is left off; with many lines on a narrow map the text becomes small, so zoom in on the PDF to read it), on top of the imagery and anything drawn there. Nothing similar is added at the foot of the page, and the map keeps its size. Google allows printing its maps for non-commercial or personal use. A larger window gives fewer pictures; if Google's map does not load within 20 seconds, the window changes size, or the map cannot be moved over all of a page (an area very near the top or foot of the map), the app says so and makes no page. If the same picture shows up for two different places (a sign-in, consent or error page instead of the map), the app also makes no page. If a picture looks almost all one colour (the map may not have finished drawing, or it is open water or empty land), the preview names those pages, and saving asks you to check them first. If a photo or drawing has changed since the map last drew it, the app refuses the page; make the preview again.

The PDF shows where your photos were taken, so keep it as private as the photos. As with export, the folder must be on a file system that supports hard links. Very large drawings can make a page too big to print. Saving and replacing in the native dialogs on Windows and macOS are not yet verified. Another PDF viewer may show the text in a slightly different font from the preview, because the file leaves the font choice to the viewer. See [Print to PDF: known limits](print-limits.md) for details.

## Publish several areas into one PDF

Like publishing several sheets at once from a CAD program, you can save named areas of the map and print them together, one sheet each, into one PDF.

1. Click **Publish**, then **Publish several areas…**. The panel opens on the right of the map, and each saved area shows on the map as a numbered frame.
2. Choose a **Sheet set** or click **New set**. A set is a named list of areas. Sets are separate from your projects and tags and from each other, so unrelated work can keep its own sets. Rename a set in **Set name**; **Delete set** asks first and removes the set and its areas only.
3. Add areas: click **Draw area** and drag a box on the map (Esc stops), or click **Add current view**. A new area starts with the paper, orientation and scale of the area you chose last.
4. Click an area in the list or its label on the map to choose it, then set its **Name**, **Paper**, **Orientation** and **Scale**:
   - **Fit to page** fits the area to the page. Drag its corners to resize it.
   - A fixed scale (1" = 20', 40', 50' or 100', or 1:500 or 1:1,000) sizes the frame from the paper and the scale, around the area's centre. You can move it but not resize it; choose other paper or another scale to change its size.
   - Drag a frame's edges or label to move it, or press its label and use the arrow keys (Shift for bigger steps). With the label pressed, Alt and the arrow keys resize a fit-to-page frame from its lower-right corner. **Show on map** moves the map to the area.
5. In the list, the tick box says whether an area is printed, the arrows change the sheet order, **Copy** makes a copy right after it and **Delete** asks first.
6. Under **Publish**, set the **Title on every page** and whether to start with a **Key page** that outlines and numbers each sheet's area. Click **Preview … pages**. Use **Previous** and **Next** to look through the pages, which are drawn from the file that will be saved, then click **Save PDF…**.

Frames show only while the map faces north and is flat; **Turn north-up** puts it back. Each sheet shows the photos and drawings the map shows now (with the current filters) that fall inside its area, printed the same way as a single page. A set publishes at most 50 areas at once and holds at most 100. Photos and drawings are checked when the pages are made; changing them afterwards does not change the file you save. If an included area is edited, added, removed, left out or moved after the preview, the app refuses to save; make the pages again. See [Print to PDF: known limits](print-limits.md).

## Check the version

**Settings > About** shows the app's version, how many changes have been added since that version and the short id of the commit it was built from (for example `0.8.1 + 3 changes (abc1234)`), the date of the last update it was built from, the author and where the third-party licences are listed. Quote the whole version line when you report a problem.

## Time the map

**Settings > Diagnostics** has two timing tests for performance reports. **Run 5-second test** moves the map along a fixed path around the world and reports frame times.

**Time pictures here** makes short moves around the map's current view. After each stop it reports how long it took from the moment the map said it had stopped until every small photo picture chosen for the new view was on the map with its image decoded, as seen on a later animation frame. It cannot see the exact moment the screen shows that frame, and if the map stops drawing frames the test stops with no result. Stops are split by whether the map pictures asked for any preview during the stop; a stop with no new request usually means its previews were in memory, but a request started earlier can still be finishing. Stops not ready within 3 seconds, stops with no photo to picture and stops where no chosen photo had a preview are counted separately, not timed. Frame times are taken during every move, the first round included. It is not the hover check (pointing at a photo until its larger preview shows), which is measured separately. Before running it, zoom to an area where pictures show above the photo dots, and leave the map alone while it runs: touching or moving the map (including from the photo list or an area), leaving the map screen, a change to the photos or a preview card opening stops it with no result. The first round of moves is not counted. Both tests put the map back where it was, except when you moved the map yourself.

**Time hover cards** records the hover check as you use the map. Click it, go to the Map page, point at photos one after another (dots or pictures), then come back to Settings. Each card that opens is timed from the pointer event that reached the photo to the first animation frame after its larger preview has loaded and decoded; like the picture test, it cannot see the exact moment the screen shows that frame. Times are split by whether the preview was already in memory when the card opened (the V1 target is a 95th percentile of 150 ms or less for these) or was read for the card. Cards that closed before their preview showed, and cards with no preview to show (several photos at one spot, a missing preview, one that could not be loaded in time or one that could not be decoded), are counted, not timed. A card that only moves, from a photo's picture onto its dot, is still one card. Click **Stop timing hover cards** when you have enough; timing also stops by itself after 5,000 cards of one kind. Starting again clears the results. Nothing is saved, and the results go when the app closes.
