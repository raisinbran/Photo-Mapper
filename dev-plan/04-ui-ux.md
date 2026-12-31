# UI and UX specification

## Design direction

Follow [Scribe's design guide](https://github.com/raisinbran/scrb/blob/main/docs/design/scribe-design-guide.md), based on its documented 2026-11-20 baseline, and [theme tokens](https://github.com/raisinbran/scrb/blob/main/apps/desktop/src/ui/theme/tokens.css). The guide explicitly distinguishes pending tooltip changes from implemented behavior; this app adopts immediate, theme-matched tooltips as the desired behavior rather than copying the old delay. Reuse patterns and, only if reuse rights are confirmed, shared implementation. Do not carry over recording-specific UI.

Use one tonal visual language, Light/Dark/System (System default), blue for selection and focus (#0077b6 under white text in Light, #0070ad for text; #20b8f0 under dark text in Dark; the app icon has its own colors, in `src-tauri/icon-src/`), semantic status colors, AA text contrast, system fonts, sentence case, 10px panel and 6px control radii, and visible keyboard focus. Spacing and control size are under "Equal options, equal sizes". Only design tokens may contain UI colors; both themes have matching token names. Provider cartography and photo pixels are exceptions, not new app color tokens. Target 1280x720 and larger. At narrow widths collapse the 160px labeled sidebar to icons with accessible names and immediate tooltips, following Scribe's roughly 1000px threshold. Preserve a usable list/map content area. The map itself is a deliberate full-width workspace exception to Scribe's ordinary content width cap.

## Options, not one-time exceptions

Owner rule, 2026-12-28: "Avoid one-time exceptions if possible. If one item needs different handling, make it an option with a sensible default."

How it fits with other rules (agent note, not the owner's words): a difference in styling is an option too, made as a variant of the shared component or token with a default, never as a change on one screen (Scribe's "No per-screen overrides"). Differences this guide already states, such as the Map screen's layout, are standing design, not one-time exceptions.

## Equal options, equal sizes

Owner rule, 2026-12-28: "Options of equal standing on the same screen or menu use the same text size, control size and spacing."

The shared values: a 4px spacing grid, 8px card gaps, 16px shared card padding and 30px aligned controls.

## Shell and screens

Sidebar: Map, Photos, Projects. Settings and Help in the footer. The active project and filter state are shared between Map and Photos. Use the familiar sidebar | optional list column | content panel pattern on ordinary screens. Map is an explicit exception: left navigation | central map | right-hand photo list, with independent scrolling. Use shared Button, IconButton, Tooltip, Menu, Dialog, Progress, EmptyState, DataView and dismissible panel-anchored banners. Reserve banner space; no layout shift or hidden controls. Do not add a separate resizable inspector as the default; the dedicated right-hand Map photo list is not an inspector.

| Screen | Layout and actions |
| --- | --- |
| Map | Toolbar with photo import, project selector, full filters, basemap source/layer, CAD overlays, fit matching photos, selection, export and Print/PDF. Central map with zoom, scale, attribution and privacy mode. Required right-hand photo list with All photos / In current view, counts and synchronized selection. |
| Photos | Search/filter bar and virtualized, sortable list with thumbnail, filename, date taken, camera, GPS availability, projects/tags and source status. Selected item shows larger image and metadata in the content panel. |
| Projects | Project list and content panel; create/rename, count, view on map, assign/remove photos, associate drawings, export selected. Project deletion never deletes originals. |
| Settings | Theme, library location and storage mode, map providers/layers, offline/online mode, offline map files, cache usage and cleanup. Changes use Scribe-style save feedback. |
| Help | Local workflow help, privacy explanation, supported formats, third-party licenses, app version and local diagnostic guidance. |

**The online map is on by default.** Owner rule, 2026-12-24: a map that is off until someone finds the setting is not acceptable or user friendly. A new library, and one where the setting was never changed, shows the online map. A person can turn it off in Settings; that choice is kept, and the Map screen then says "Online map is off" with a way back. Settings keeps saying what a map service can see.

## Map marker and preview behavior

- A single photo is a pin like Photos on a Mac (owner request, 2026-12-25): its picture in a white frame with a pointer down to the place, 56 logical pixels at the default size, adjustable by the person. The selected pin's frame takes the accent. Preserve orientation and use an aspect-preserving crop in small markers; larger preview fits the entire image.
- Pins may overlap; the one lower on screen is in front, so no pointer is drawn over another pin (owner request, 2026-12-25; Photos on a Mac does the same). Photos share a pin only when theirs would be more than half hidden (owner rule, 2026-12-25). A shared pin shows a representative picture and an exact numeric count inside its own frame. Choose a stable representative (e.g., newest known capture date then photo ID) so panning and filtering do not cause distracting changes. Recompute counts for the filtered set, using local spatial clustering; never count map world-wrap duplicates as extra photographs.
- Pins open no popup (owner decision, 2026-12-25: "Do option A" to "Click only, no popup"). Pointing at a pin brings it in front of the pins over it and gives it a stronger form of the pins' own shadow, so a partly hidden pin is easy to pick ("highlight is probably best as a drop shadow or shadow outline or whatever matches the app's UI design", owner, 2026-12-25). This replaces the hover preview of R05 and R06.
- Pins over the hovered or picked pin's place turn see-through (owner, 2026-12-29: "it should make all other pins that cover any part of the map within a small radius of the hovered/clicked pin's location pointer tip heavily transparent or something that lets the user see the exact terrain, features, buildings, etc. that are at that pin's location").
- The map never moves or zooms by itself (owner, 2026-12-29: "that is not typical map application behavior, is disruptive to user expectations, and should not be the case", and "A snap is a behavior the user never requested and that I did not specify. This is forbidden.").
- Google's maps zoom closer than Google's embedded page draws, by enlarging its picture (owner, 2026-12-29: "The actual browser google map application zooms in pretty damn close. Look at the screenshot; it is way closer than what you accomplish.").
- Google is not told the exact view (owner, 2026-12-29, chose "No, keep it rounded (rebuild)" when asked "Should Google be able to learn your exact map view?"), so the app moves a frame holding only Google's map and keeps Google's credit in a still frame over it.
- Map picker names say who a map is from and what it covers, and thin dividers part aerial/satellite, street and terrain maps (owner, 2026-12-29: "Some of The map choices in the Map page need better descriptions in the parentheses", "add thin dividers between the 3 types of maps: aerial/satellite, street, and terrain"). Agent's choices: "(embedded)" dropped, topo and outdoor maps count as terrain, the person's own source is last.
- A click on a pin selects it and narrows the right panel's list to its photos, with "All photos" to go back; the map does not move. A double click zooms in, parting a shared pin where zoom can. The preview opens the photo large over the map (owner, 2026-12-29: "clicking a pin should reveal all its photos under its current jurisdiction or photo \"count\" value", and, on the right-panel proposal, "Yes, build it, but show a quick animation of photos disappearing when filtered out in the right panel (and vice versa when, e.g., clicking \"All photos\")"). Do not jitter actual coordinates.
- When a focused pin leaves the map view, move focus to the visible pin in the tab order or release focus if none remain. This applies even if the old pin stays drawn outside the view (owner, 2026-12-29, chose the proposed focus fix for #326).
- Click a single marker to select a photo and pin the detail view; keyboard and touch-equivalent click access are required. Hovering is never the only way to view or select a photo. Click a list row or select Show on map to reveal the same item, preserving the active filter. If the photo is unlocated, explain why it cannot be shown. Avoid automatically recentering as the mouse moves.
- Pan/zoom and provider changes retain filters, selected project and selection by ID. Preserve view extent when switching compatible providers, or explain if their bounds differ. Use user-initiated fit-to-results, not automatic fitting on every filter keystroke. Keep zoom/pan responsive while decoding images.
- Use a spatial index with visible marker pooling (`src/lib/pins.ts`); do not mount one large DOM/image component per catalog entry. Keep transient previews outside the expensive map render loop. Benchmark dense clusters and identical coordinates before settling marker size and clustering radius.

## Right-hand photo list and shared filters

Use a Scribe-style tonal panel on the right with pinned scope toggle, full shared filter controls/dialog, matching count, sort and independently scrolling virtualized rows. Proposed default: All photos; remember last scope locally. Allow collapse/reopen at narrow widths while preserving keyboard access. Validate layout at 1280x720 and 1000px widths.

- All photos means every matching item across active project/library, including unlocated items when filters allow. In current view means the same set intersected with the true visible viewport, by photo anchor, including individual cluster members. Exclude outside anchors even if cluster markers overlap the edge. Count each photo once; handle map wrap, rotation and resize.
- The toggle affects list scope only. All metadata/project/geographic filters apply to both modes and the map; filtered-out photos and their previews disappear and cluster counts recompute. No dimmed or stale markers. Explicit geographic filters remain separate from viewport movement.
- Update In current view after camera settles with a short bounded debounce; All photos is independent of panning. Preserve matching selection by ID, provide Show on map for offscreen items, dismiss previews of excluded items. A cluster label may include matching members just outside the viewport; the list counts actual in-view anchors, not the sum of cluster labels.

**Map credit (owner rule, 2026-12-24).** On the screen map the credit is never more than one line, never nearer the map's sides than it is to its bottom, and see-through so the map shows behind it. A credit is shortened only where the provider's terms allow it, with the whole text one click away. Its text is smaller than Google's 10px credit (owner rule, 2026-12-25). Google's credit is part of its own page and is left as it is.

## CAD overlays and printing

Map toolbar opens a layer menu with Import drawing, drawing/model/layer visibility, opacity and styling. During import review local CRS/units and show incomplete geometry warnings. Render CAD above the basemap and below photo markers by default. CAD visibility is independent of photo filters, but can follow project associations. Print/PDF opens a stable preview with Current view or Select area, paper/orientation, selected layers and marker options. See [CAD](08-cad-overlays.md) and [Print](09-map-print-and-pdf.md).

## Import and export interaction

Import toolbar action opens a native multiple-file picker. Show an import review with selected files, target project, reference/copy policy, count of duplicates or unreadable files, and destination when needed. During import use real progress, cancel, and a summary of successes, skipped items and failures. The app stays responsive. For export, make selection count and destination obvious, use a conflict dialog, report progress and failures, and never overwrite silently. Drag/drop and folder import are proposed extras, not necessary to satisfy batch file import.

## States and accessibility

Empty map/library explains Import photos. All unlocated photos still appear in Photos, with a clear missing-GPS count on Map. Missing basemap, no results, offline outside coverage, offline with no archive, provider key/quota failure, permission error, unsupported image, missing source and ongoing import/export each have an explicit state and next step. Keep successfully loaded photos visible when a provider fails.

All actions are keyboard reachable; focus returns after dialogs. Map markers have accessible names including item count or filename and support a keyboard-accessible synchronized list. Use appropriate roles for progress and errors; no information is hover-only. Support high contrast text, reduced motion, OS scaling, keyboard shortcuts documented in Help, and both themes. Confirm destructive library actions and name exactly what will be removed. Test screenshots at 1280x720 and 1000px width in both themes; verify large text, focus order, no clipped toolbar, no hidden attribution, and no banner covering a required action.

## Controls that do less than they seem

Owner rule, 2026-12-19. A control that does much less than a user would expect, or nothing at all, is greyed out rather than left looking usable, and its tooltip is one sentence that starts with one word saying why, such as "Placeholder:" (it will work later) or "Nonfunctional:" (it cannot work here). A control with no plan to ever work is removed instead of greyed out. This covers controls drawn by others inside the app, such as the buttons and links on Google's embedded map page, which sit under the app's own map and so cannot be used: the live map hides them, except Google's "Terms", which stays, with no tooltip (the owner's one exception, under "Greyed, never gone" below). An ordinary control that is off only for a moment, such as Publish while an export runs, is not one of these and keeps its usual tooltip.

## Greyed, never gone; nothing moves

Owner, 2026-12-30: "As a general rule, nonfunctional buttons should be disabled (grayed out) per the
design guidebook, not appearing and disappearing. Some of your buttons appear and disappear, such as
the Note Position dropdown. Design guidebook is very clear that buttons, with rare exceptions that
have strong justification, should NOT move around and should NOT change size (one of these exceptions
is the Collapse Menu button)."

- A control that has nothing to do for now is disabled where it stands. Pointing at it says what to
  do first, after one word saying why ("Empty: type a note first.", "Off:", "Full:", "Unset:",
  "Fixed:", "Unused:"). "Placeholder:" and "Nonfunctional:" stay for controls that no
  step of the person's can turn on.
- A control that needs setting up first is listed too. Asked about the MapTiler and Esri maps, the
  owner said: "They should be grayed out, with a tooltip upon hover saying why (1 short sentence or
  phrase at most), instead of entirely hiding it--no one will know it's even an option otherwise."
- Google's "Open in Maps" card is hidden on the live map: "It is a nonfunctional button and thus not
  allowed." (owner, 2026-12-30). Google's terms require its logo, data credit and notices to stay
  unaltered; the card is none of these.
- "Remove tooltip when hovering over \"Terms\"." (owner, 2026-12-30).

## Text alignment and settings rows

Owner, 2026-12-30: "All long-form text (anything not titles) should always be assumed to be either
left justified or right justified. Most situations will be left justified. Your caption box
center-justifies; make it left justified."

Owner, 2026-12-30: "The position dropdown forcing the \"Dates the photos were taken\" into 1 row per
word, so 5 rows total, is hilariously visually bad. Don't do that. Design guidebook must cover this.
Put the corresponding position dropdowns below each on/off toggle's text instead, left justified to
the text's left side."

- A dropdown that belongs to a switch stands under the switch's words, lined up with their left
  edge, never beside them.

## CAD import and coordinate investigation

The CAD import dialog distinguishes tested local formats, incomplete imports and unsupported proprietary files. Recommend DXF for drawing linework/fills, LandXML for alignment geometry and GeoPackage for georeferenced vectors; provide actionable local export instructions for unsupported DWG/DGN. No custom companion, host launch or CAD editor is required. Overlay controls affect only display (visibility, colors, weights, opacity, registration), never source geometry. The CRS wizard shows source metadata, units, drawing bounds, selected approximate region and locally ranked candidates (name, authority code, datum, units, area of use and confidence). Allow candidate map previews, manual CRS search, control-point registration, independent residual checks and explicitly confirmed project presets. Unverified candidates must not become committed overlays; use an approximate status when explicitly confirmed as approximate. Print preview offers eligible local aerial imagery, source date/resolution and attribution.

## Buttons and on/off switches

Owner, 2026-12-29: "checkboxes that really should be on/off toggles (i.e. the toggles apple uses a lot)
instead should be such." and "few if any of your buttons inherited the hover/click
appearance/animation that is standard in the scrb repo's Scribe app. Your buttons should be using
them. They aren't at the moment and the user gets NO visual feedback if the button is hovered over or
toggled--BAD."

- `src/lib/controls.css` gives every `<button>` its hover and pressed fill. A component sets a button's
  resting and selected look, never its own hover fill.
- Something that is turned on or off is a checkbox with `role="switch"`, drawn as a switch. Picking
  items out of a list (the photos and areas to print) stays a checkbox. Scribe draws its settings as
  checkboxes; the switch is this app's difference, from the owner's words above.

## Main menu tooltips and scroll bars

Owner, 2026-12-29: "Each of the left main menu buttons needs a short 1-sentence or 1-phase tooltip, not
just only for the Publish button." and "when user's mouse is anywhere inside a card that is scrollable
(content is offscreen), then the scrollbar should show. Also, sometimes the scrollbar randomly appears
extra thick".

- Every main menu button has a one-sentence tooltip on its right.
- One 8 px scroll bar (`tokens.css`, from Scribe). `src/lib/scrollBars.ts` shows it while the pointer is
  anywhere in the card that scrolls. No component styles its own scroll bar.

## Tooltips

Owner, 2026-12-29: "All map controls in the Publish page need to have tooltips. All tooltips in the app
and in your general work are strongly encouraged to be short phrases or no more than 1 sentence, unless
for good reason otherwise." On the Google turn tooltip: it "is not a helpful message".

- Every map control has a tooltip, using `src/lib/tooltip.ts`, never the `title` attribute.
- A tooltip is a short phrase or one sentence. On a greyed control it says what to do instead, when
  there is something. A greyed choice in a dropdown list can have one (`data-tip` on its option), and the
  arrow keys reach it so that it can be heard.
- The owner also said the rotate icons "are so small i couldn't even tell what they were".

## In-app text

Owner rule, 2026-12-23. Text on a screen tells the person how to use it, in as few words as possible. A label says what the control does. A hint is one or two short sentences, and only where the control isn't clear without it; steps are a short numbered list. A tooltip is a few words, apart from the greyed-out control sentence above. Limits, background and file-format detail go in `docs/help.md`, not on the screen. What a person must know before they agree to something (what an online map service can see, that a key is saved as readable text, that a step can't be undone) stays on the screen, in one short sentence. `src/lib/Settings.test.ts` and `src/lib/GroupsScreen.test.ts` fail when a paragraph grows past 45 words.
