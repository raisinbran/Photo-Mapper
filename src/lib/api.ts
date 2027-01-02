// The renderer's only route to the native side. Each name here needs a matching permission in
// src-tauri/capabilities/default.json.
import type { DateFormat } from './dates.svelte';
import { Channel, invoke } from '@tauri-apps/api/core';
import type { PagesProgress } from './jobProgress';

/** A map and list item: an imported photo, or a synthetic fixture point in test profiles. */
/** A listed photo or fixture. Coordinates are both null when the photo has no usable location. */
export type Point = {
  id: number;
  label: string;
  lon: number | null;
  lat: number | null;
  flagged: boolean;
  /** The original file was not found at the last check; the catalogue entry is kept. */
  missing: boolean;
  /** Content revision (fingerprint) for previews; null for fixture points. */
  rev: string | null;
  /** Camera make and model as recorded, or null. */
  camera: string | null;
  /** Calendar date the camera printed (YYYY-MM-DD). No time zone is applied or assumed. */
  taken: string | null;
  /** The camera's date and time text, to order photos taken on one day. */
  takenAt?: string | null;
};

export type PointSource = 'photos' | 'fixtures';

export type GroupKind = 'project' | 'tag';

/** A project or tag. Names differ by more than letter case within one kind. */
export type PhotoGroup = {
  id: number;
  kind: GroupKind;
  name: string;
  /** Member photo ids, ascending. Fixture points are never members. */
  photoIds: number[];
  /** Member drawing ids, ascending. Only projects have any. */
  drawingIds: number[];
};

export type AppInfo = {
  appVersion: string;
  sqliteVersion: string;
  schemaVersion: number;
  isolatedProfile: boolean;
  bench: boolean;
  backendReadyMs: number;
  /** An export the app was stopped in the middle of, found at this start; shown once. */
  interruptedExport: InterruptedExport | null;
};

export type InterruptedExport = {
  /** The folder it was copying into, or null when the app's note of it could not be read. */
  folder: string | null;
  /** How far that folder could be looked at. */
  checked: 'done' | 'partly' | 'folderUnavailable' | 'markerUnreadable';
  /** Files there named like that export's unfinished copies. Never deleted by the app. */
  possibleLeftovers: string[];
};

export type Metrics = {
  readyMs: number;
  frames: number;
  p50Ms: number;
  p95Ms: number;
  maxMs: number;
  webgl2: boolean;
  rendered: number;
  /** Photos or fixture points the app loaded, so a run can confirm its catalogue size. */
  points: number;
  /** Median ms from a filter change to the list and counts updating; -1 when no sample was valid. */
  filterUiP50Ms: number;
  /** Median ms from a filter change to the map settling again; -1 when no sample was valid. */
  filterIdleP50Ms: number;
  /** Samples tried and samples that started settled, finished settled and had the right counts. */
  filterSamples: number;
  filterValid: number;
  sentMs: number;
};

export type CatalogCounts = {
  total: number;
  located: number;
  absent: number;
  invalid: number;
  missing: number;
};

export type ImportReason =
  | 'notAFile'
  | 'unsupportedType'
  | 'unsupportedName'
  | 'tooLarge'
  | 'unreadable'
  | 'notAnImage'
  | 'imageTooLarge'
  | 'duplicate'
  | 'database';

export type ImportReport = {
  selected: number;
  added: number;
  updated: number;
  unchanged: number;
  duplicates: number;
  failed: number;
  cancelled: boolean;
  /** File names only, at most 200. */
  problems: { name: string; reason: ImportReason }[];
  counts: CatalogCounts;
};

export type ImportProgress = { done: number; total: number };

export type ExportOutcome =
  | 'copied'
  | 'replaced'
  | 'skippedChanged'
  | 'skippedExists'
  | 'sourceUnavailable'
  | 'sourceChanged'
  | 'writeFailed'
  | 'notStarted';

export type ConflictPolicy = 'skip' | 'rename' | 'replace';

export type ExportConflict = {
  id: number;
  name: string;
  kind: 'identical' | 'different' | 'notAFile' | 'unverifiable';
  existingBytes: number;
  newBytes: number;
};

/** What the chosen folder already holds under the names this export would write. */
export type ExportPreview = { total: number; conflicts: ExportConflict[]; sharedNames: number };

export type ExportReport = {
  copied: number;
  replaced: number;
  skipped: number;
  failed: number;
  notStarted: number;
  cancelled: boolean;
  results: { id: number; outcome: ExportOutcome; savedAs: string | null; tempLeft: string | null }[];
  /** Names only: old files in the folder shaped like this app's temporary copies. Never deleted by the app. */
  leftoverTemps: string[];
};

export type BackupInfo = { fileName: string; photos: number; bytes: number; tempLeft: string | null };

export type RestoreState = {
  staged: { photos: number; tempLeft: string | null } | null;
  applied: { photos: number; previous: string | null } | null;
};

export type RootInfo = { id: number; label: string; path: string; photos: number; drawings: number; missing: number };

export type DrawingWarning = { code: string; subject: string; count: number };
export type DrawingLayer = { name: string; visible: boolean };
export type UnitChoice = 'meters' | 'feet' | 'us_survey_feet' | 'unitless';
export type DrawingUnits =
  | 'unitless'
  | 'inches'
  | 'feet'
  | 'us_survey_feet'
  | 'miles'
  | 'millimeters'
  | 'centimeters'
  | 'meters'
  | 'kilometers'
  | 'yards'
  | 'other';
/** A coordinate system named inside a drawing file, as written there. Not checked or applied. */
export type CrsHint = { name: string | null; epsg: number | null };
/** A CAD drawing in the library. Coordinates are the drawing's own until it is registered. */
export type DrawingInfo = {
  id: number;
  rootId: number;
  relPath: string;
  sizeBytes: number;
  filePresent: boolean;
  /** The last reload failed; what is shown is from the last good read. */
  stale: boolean;
  units: DrawingUnits;
  canOverrideUnits: boolean;
  featureCount: number;
  /** [minX, minY, maxX, maxY] in drawing coordinates. */
  bounds: [number, number, number, number] | null;
  warnings: DrawingWarning[];
  visible: boolean;
  opacity: number;
  layers: DrawingLayer[];
  controls: Control[];
  /** null means unregistered: listed, but never placed on the map. */
  registration: Registration | null;
  /** Set when a catalog coordinate system places the drawing instead. Never both. */
  knownCrs: KnownCrs | null;
  /** What the file itself says about its coordinate system. Only a hint: it never places the drawing. */
  crsHint: CrsHint | null;
  /** Changes whenever the stored geometry could have changed (content hash and reader version). */
  revision: string;
  /** Changes with the revision, the placement, the drawing's visibility or any layer's. Not opacity. */
  display: string;
};
/** What the person gave to back a choice of system: a box they know it is in, or places they know. */
export type CrsConfirmation =
  | { kind: 'region'; region: [number, number, number, number] }
  | { kind: 'controls'; controls: Control[] };
/** A coordinate system from the catalog. `area` is `[west, south, east, north]` in degrees. */
export type CrsDef = {
  code: string;
  name: string;
  unit: DrawingUnits;
  area: [number, number, number, number];
  datumNote: string | null;
};
/** A system the library's photos make plausible for a drawing. Never a placement by itself. */
export type CrsSuggestion = {
  code: string;
  /** Plain words without the datum, such as "Florida East, US survey feet". */
  plain: string;
  name: string;
  /** The same grid under other datum names: same numbers here, a small amount apart in a real survey. */
  also: { code: string; name: string }[];
  readAs: DrawingUnits;
  unitsGuessed: boolean;
  distanceKm: number;
  close: boolean;
  why: string;
  datumNote: string | null;
};
export type CrsSuggestions = { items: CrsSuggestion[]; note: string | null };
export type KnownPlacement = { code: string; confirmation: CrsConfirmation; maxErrorM: number | null };
export type KnownCrs = KnownPlacement & {
  name: string;
  datumNote: string | null;
  /** Always false: datum-grid shifts are not available, so a datum difference is not corrected. */
  datumShiftApplied: boolean;
};
/** A drawing point paired with where it really is. */
export type Control = { drawing: [number, number]; lon: number; lat: number };
export type Registration = {
  origin: [number, number];
  a: [number, number];
  b: [number, number];
  /** Metres on the ground per drawing unit. */
  scale: number;
  rotationDeg: number;
  residualsM: number[];
  rmsM: number;
  maxM: number;
  /** Controls beyond the two a fit needs; 0 means nothing independently checks it. */
  redundant: number;
};
export type DrawingFeature = {
  layer: string;
  points: [number, number][];
  closed: boolean;
  /** Part in a filled area: an `outer` ring is followed directly by its `hole` rings. */
  fill?: 'none' | 'outer' | 'hole';
};

export type Relinked = {
  applied: boolean;
  redirected: boolean;
  matched: number;
  absent: number;
  different: number;
  /** How many of `matched` are drawings; the rest are photos. */
  matchedDrawings: number;
  /** How many of `absent` are drawings. */
  absentDrawings: number;
  reason: string | null;
};

/** A standard size's name (see `paper.ts`), or a typed one such as `custom:24x36in`. */
export type Paper = string;
/** The page margins the app offers: inch steps and their nearest whole millimetres. */
export type Margin = '0.25in' | '0.5in' | '0.75in' | '1in' | '1.25in' | '6mm' | '13mm' | '19mm' | '25mm' | '32mm';
export type CaptionCorner = 'topLeft' | 'topRight' | 'bottomLeft';
/** What is added to every page besides the title and the map. Dates are "2026-12-25". */
export type Slot = 'left' | 'centre' | 'right' | 'topCentre' | 'topRight';
export type LogoSize = 'small' | 'medium' | 'large';
export type HighlightStyle = 'off' | 'pins' | 'cards';
/** A photo's own style and the place its frame was dragged to, as shares of the map window from its left and top. */
export type HighlightSpot = { id: number; style?: Exclude<HighlightStyle, 'off'>; at?: [number, number] };
/** A highlight's frame on the previewed page: left, bottom, width, height in points. */
export type HighlightFrame = { id: number; rect: [number, number, number, number]; byHand: boolean };
export type MapSide = 'left' | 'right' | 'top' | 'bottom';
export type PageItems = {
  count: boolean;
  dateRange: boolean;
  printed: string | null;
  revised: string | null;
  notes: { text: string; corner: CaptionCorner } | null;
  caption: string | null;
  /** Each logo's corner; `version` changes with a file, so the preview is made again. */
  logos: { slot: number; side: 'left' | 'right'; version: number }[];
  logoSize: LogoSize;
  /** Where each detail stands. */
  places: Record<'count' | 'dateRange' | 'printed' | 'revised', Slot>;
  /** A pin with each photo's picture, shared where pins would hide each other. */
  pictures: boolean;
  /** Small numbered markers on the map, and pages after the maps showing each photo by number. */
  photoPages: boolean;
  /** Photos shown larger than the rest on the map: big pins, or cards along one side. */
  highlights: number[];
  highlightStyle: HighlightStyle;
  highlightSide: MapSide;
  /** Whether a highlight keeps clear of the drawings' lines. */
  keepClear: boolean;
  highlightSpots: HighlightSpot[];
  /** The Pin size setting, the same one as the Map page's. */
  pinSize?: number;
  /** How the dates under the map are written. */
  dateFormat: DateFormat;
};
/** What the window asks to print: typed settings, and what it showed. Never a path. */
export type PrintRequest = {
  title: string;
  subtitle: string;
  /** The compass direction at the top of the page, in degrees; `extent` is turned to it. */
  bearing: number;
  paper: Paper;
  landscape: boolean;
  margin: Margin;
  /** Degrees; `east` may pass 180 when the area crosses the antimeridian. */
  extent: { west: number; south: number; east: number; north: number };
  /** Each photo at the position the map showed it. */
  photos: { id: number; lon: number; lat: number }[];
  /** Each drawing with its `display` key as the map showed it. */
  drawings: { id: number; display: string }[];
  /** The online map to print under the page, or null for a page on white. */
  imagery: ImageryChoice | null;
  items?: PageItems;
};
/**
 * The online map to print under a page, named the way its map layer is (`usgs`, `custom-<id>`...).
 */
export type ImageryChoice = {
  source: string;
  /** For Google's map, the number of the capture made for this print (`planGooglePrint`). */
  capture?: number;
};
export type PrintSummary = { photos: number; paths: number; mapBox: [number, number, number, number]; scaleBarM: number; highlightsCovering: number; highlightFrames: HighlightFrame[] };
/** A composed page: an SVG drawn from the PDF that saving writes, and the number that names it. */
export type PrintPreview = {
  token: number;
  svg: string;
  widthPt: number;
  heightPt: number;
  summary: PrintSummary;
  suggestedName: string;
  bytes: number;
  /** Pages in the file; the preview shows the first. */
  pages: number;
};
/** Another page of a prepared file, drawn from the same bytes. */
export type PrintPagePreview = { svg: string; widthPt: number; heightPt: number; summary: PrintSummary };
export type Extent = { west: number; south: number; east: number; north: number };
/** One area of a sheet set. `scale` is a denominator (1:scale), or null to fit the page. */
export type PrintArea = {
  id: number;
  setId: number;
  name: string;
  extent: Extent;
  paper: Paper;
  landscape: boolean;
  margin: Margin;
  scale: number | null;
  /** The compass direction at the top of the area's sheet, in degrees; `extent` is turned to it. */
  bearing: number;
  /** Whether the area is printed when the set is. */
  included: boolean;
  /** Goes up by one on every change. */
  revision: number;
};
/** A named list of areas printed together; independent of projects, tags and other sets. */
export type PrintSet = {
  id: number;
  name: string;
  /** The project the set belongs to. */
  project: number | null;
  /** What the set remembers, once something has been saved. */
  view: SetView | null;
  areas: PrintArea[];
};
/** A sheet set's filters (without the project, which is the set's), map, title and page items. */
export type SetView = {
  title: string;
  basemap: string;
  imagery: boolean;
  filters: {
    camera: string;
    from: string;
    to: string;
    undated: 'hide' | 'include' | 'only';
    tags: number[];
    search: string;
    area: { west: number; south: number; east: number; north: number } | null;
  };
  items: {
    count: boolean;
    dateRange: boolean;
    printDate: boolean;
    revised: string;
    caption: string;
    notes: string;
    corner: CaptionCorner;
    logos: ('off' | 'left' | 'right')[];
    logoSize: LogoSize;
    places: PageItems['places'];
    pictures: boolean;
    photoPages?: boolean;
    highlightStyle?: HighlightStyle;
    highlightSide?: MapSide;
    keepClear?: boolean;
    highlights?: number[];
    highlightSpots?: HighlightSpot[];
  };
};
/** Every setting of an area. A fixed-scale box is sized for its page around the box's centre. */
export type AreaInput = Omit<PrintArea, 'id' | 'setId' | 'revision'>;
/** Publishes the set's included areas, in order, at the revisions the window showed. */
export type PublishRequest = {
  setId: number;
  title: string;
  /** The key page's paper, or null for no key page. */
  keyPage: { paper: Paper; landscape: boolean; margin: Margin } | null;
  areas: { id: number; revision: number }[];
  photos: PrintRequest['photos'];
  drawings: PrintRequest['drawings'];
  imagery: ImageryChoice | null;
  items?: PageItems;
};
/** The area one page's map shows (degrees; east may pass 180) and its imagery's size in pixels. */
export type GooglePagePlan = { west: number; south: number; east: number; north: number; width: number; height: number };
/** Where Google's map sits in the window, in CSS pixels: its box (x, y, width, height) and the window's size. */
export type GoogleFrame = { map: [number, number, number, number]; viewport: [number, number] };
/**
 * A print over Google's map, started: the number its pictures and the print name, each page's area
 * and size, and the part of the map that pictures keep (left, top, width, height from the map's top left).
 */
export type GooglePrintStarted = { session: number; pages: GooglePagePlan[]; usable: [number, number, number, number] };
/** One window picture for a print over Google's map. Native code chooses which parts of the window are kept. */
export type GoogleCapture = {
  session: number;
  page: number;
  /** Where the map is now; a window that changed since the print started is refused. */
  frame: GoogleFrame;
  /** The area the map's usable part shows, in degrees. */
  bounds: { west: number; south: number; east: number; north: number };
};
export type PrintSaved = { fileName: string; bytes: number; replaced: boolean; tempLeft: string | null };

export const api = {
  appInfo: () => invoke<AppInfo>('app_info'),
  listPoints: () =>
    invoke<{ source: PointSource; points: Point[]; counts: CatalogCounts }>('list_points'),
  setFlag: (source: PointSource, id: number, flagged: boolean) =>
    invoke<void>('set_flag', { source, id, flagged }),
  reportMetrics: (metrics: Metrics) => invoke<void>('report_metrics', { metrics }),
  /** Opens the native picker; resolves to null when the user closes it without choosing. */
  importPhotos: (onProgress: (p: ImportProgress) => void) => {
    const progress = new Channel<ImportProgress>();
    progress.onmessage = onProgress;
    return invoke<ImportReport | null>('import_photos', { progress });
  },
  cancelImport: () => invoke<void>('cancel_import'),
  /** Opens the native folder picker and previews name conflicts there; null if it is closed. */
  exportPreview: (ids: number[]) => invoke<ExportPreview | null>('export_preview', { ids }),
  /** Copies the originals into the folder `exportPreview` chose, using the given conflict policy. */
  exportPhotos: (ids: number[], onConflict: ConflictPolicy, onProgress: (p: ImportProgress) => void) => {
    const progress = new Channel<ImportProgress>();
    progress.onmessage = onProgress;
    return invoke<ExportReport>('export_photos', { ids, onConflict, progress });
  },
  cancelExport: () => invoke<void>('cancel_export'),
  checkFiles: () => invoke<CatalogCounts>('check_files'),
  /** Whether this library may contact the online map service. On unless turned off. */
  /** "off", "street" (OpenStreetMap only, agreed before the imagery maps) or "all". */
  onlineMaps: () => invoke<string>('online_maps'),
  setOnlineMaps: (scope: 'off' | 'all') => invoke<void>('set_online_maps', { scope }),
  /** Image bytes of one tile from a named online map; refused natively while online maps are off. */
  onlineTile: (source: string, z: number, x: number, y: number) =>
    invoke<ArrayBuffer>('online_tile', { source, z, x, y }),
  /** Host and credit of the person's own imagery source, or null. The address is never returned. */
  customImagery: () => invoke<{ host: string; credit: string; id: string } | null>('custom_imagery'),
  /** Which keyed map services (Esri, MapTiler) have the person's key saved; never the keys. */
  mapKeys: () => invoke<{ esri: boolean; maptiler: boolean }>('map_keys'),
  /** Saves the person's own key for a keyed map service; rejects with the reason. */
  setMapKey: (service: 'esri' | 'maptiler', key: string) =>
    invoke<{ esri: boolean; maptiler: boolean }>('set_map_key', { service, key }),
  /** Removes the saved key, and that service's cached tiles. */
  /** Deletes tiles a key removal left behind; refused while a key is saved for the service. */
  clearMapKeyTiles: (service: 'esri' | 'maptiler') =>
    invoke<{ esri: boolean; maptiler: boolean }>('clear_map_key_tiles', { service }),
  removeMapKey: (service: 'esri' | 'maptiler') =>
    invoke<{ esri: boolean; maptiler: boolean }>('remove_map_key', { service }),
  /** MapTiler's logo (SVG bytes) for its credit; same consent rules as its tiles. */
  maptilerLogo: () => invoke<ArrayBuffer>('maptiler_logo'),
  /** Opens MapTiler's home page in the browser; the address is fixed natively. */
  openMaptiler: () => invoke<void>('open_maptiler'),
  /** Saves the person's own imagery source after native checks; rejects with the reason. */
  setCustomImagery: (template: string, credit: string) =>
    invoke<{ host: string; credit: string; id: string } | null>('set_custom_imagery', { template, credit }),
  removeCustomImagery: () => invoke<null>('remove_custom_imagery'),
  /** Deletes cached online map tiles; they are fetched again when needed. */
  clearTileCache: () => invoke<{ files: number; bytes: number; failed: number }>('clear_tile_cache'),
  /** Opens the native folder picker, then writes a verified backup of the catalog; null if closed. */
  backupLibrary: () => invoke<BackupInfo | null>('backup_library'),
  restoreState: () => invoke<RestoreState>('restore_state'),
  /** Opens a file picker for a backup and stages it for the next start; null if closed. */
  stageRestore: () => invoke<{ photos: number; tempLeft: string | null } | null>('stage_restore'),
  discardRestore: () => invoke<void>('discard_restore'),
  listRoots: () => invoke<RootInfo[]>('list_roots'),
  /** Opens the native picker for a drawing; resolves to null when closed without choosing. */
  importDrawing: () => invoke<{ id: number; created: boolean } | null>('import_drawing'),
  listDrawings: () => invoke<DrawingInfo[]>('list_drawings'),
  drawingGeometry: (id: number) => invoke<DrawingFeature[]>('drawing_geometry', { id }),
  setDrawingVisible: (id: number, visible: boolean) =>
    invoke<void>('set_drawing_visible', { id, visible }),
  setDrawingOpacity: (id: number, opacity: number) =>
    invoke<void>('set_drawing_opacity', { id, opacity }),
  setDrawingLayerVisible: (id: number, layer: string, visible: boolean) =>
    invoke<void>('set_drawing_layer_visible', { id, layer, visible }),
  previewRegistration: (controls: Control[]) =>
    invoke<Registration>('preview_registration', { controls }),
  /** `expectedRevision` is the drawing's revision when the person placed it; a reload since is refused. */
  setDrawingUnit: (id: number, unit: UnitChoice, expectedRevision: string) =>
    invoke<void>('set_drawing_unit', { id, unit, expectedRevision }),
  registerDrawing: (id: number, controls: Control[], expectedRevision: string) =>
    invoke<Registration>('register_drawing', { id, controls, expectedRevision }),
  listKnownCrs: () => invoke<CrsDef[]>('list_known_crs'),
  /** Systems whose area overlaps a `[west, south, east, north]` box. A suggestion, not a check. */
  suggestKnownCrs: (region: [number, number, number, number]) =>
    invoke<CrsDef[]>('suggest_known_crs', { region }),
  /** Systems that put the drawing near the library's located photos, best first. A suggestion only. */
  suggestCrsForDrawing: (id: number) => invoke<CrsSuggestions>('suggest_crs_for_drawing', { id }),
  /** Refused unless the confirmation agrees with where the system puts the drawing. */
  placeDrawingWithCrs: (id: number, code: string, confirmation: CrsConfirmation, expectedRevision: string) =>
    invoke<KnownPlacement>('place_drawing_with_crs', { id, code, confirmation, expectedRevision }),
  clearDrawingRegistration: (id: number) => invoke<void>('clear_drawing_registration', { id }),
  /** [longitude, latitude] points; rejects for an unregistered drawing. */
  drawingMapGeometry: (id: number) => invoke<DrawingFeature[]>('drawing_map_geometry', { id }),
  /** Removes the drawing from the library only; the file on disk is not touched. */
  removeDrawing: (id: number) => invoke<void>('remove_drawing', { id }),
  relinkRoot: (rootId: number) => invoke<Relinked | null>('relink_root', { rootId }),
  /** Opens the OpenStreetMap copyright page in the browser; takes no input, the address is fixed natively. */
  openOsmCopyright: () => invoke<void>('open_osm_copyright'),
  /** JPEG bytes of a small preview, made from the original on first use and then cached. */
  thumbnail: (id: number) => invoke<ArrayBuffer>('thumbnail', { id }),
  /** A larger JPEG for the photo viewer, read from the original each time. */
  photoView: (id: number) => invoke<ArrayBuffer>('photo_view', { id }),
  /** Composes the page from the library; refused if anything differs from what was shown. */
  preparePrint: (request: PrintRequest, onProgress: (p: PagesProgress) => void) => {
    const progress = new Channel<PagesProgress>();
    progress.onmessage = onProgress;
    return invoke<PrintPreview>('prepare_print', { request, progress });
  },
  /** Saves the previewed page through the native dialog; null when the person cancels. */
  savePrint: (token: number) => invoke<PrintSaved | null>('save_print', { token }),
  /** Opens a file picker; resolves to the kept logo as a data address, or null if closed. */
  choosePrintLogo: (slot: number) => invoke<string | null>('choose_print_logo', { slot }),
  printLogos: () => invoke<(string | null)[]>('print_logo'),
  removePrintLogo: (slot: number) => invoke<void>('remove_print_logo', { slot }),
  /** Every sheet set with its areas in sheet order, sets in name order. */
  listPrintSets: () => invoke<PrintSet[]>('list_print_sets'),
  /** Rejects an empty, over-long or already used name (letter case ignored). */
  createPrintSet: (name: string, project: number | null = null) => invoke<PrintSet>('create_print_set', { name, project }),
  renamePrintSet: (id: number, name: string) => invoke<string>('rename_print_set', { id, name }),
  setPrintSetProject: (id: number, project: number | null) => invoke<void>('set_print_set_project', { id, project }),
  savePrintSetView: (id: number, view: SetView) => invoke<void>('save_print_set_view', { id, view }),
  /** Removes the set and its areas; nothing else changes. */
  deletePrintSet: (id: number) => invoke<void>('delete_print_set', { id }),
  /** Adds the area at the end of the set; resolves to it as stored. */
  addPrintArea: (setId: number, area: AreaInput) => invoke<PrintArea>('add_print_area', { setId, area }),
  updatePrintArea: (id: number, area: AreaInput) => invoke<PrintArea>('update_print_area', { id, area }),
  deletePrintArea: (id: number) => invoke<void>('delete_print_area', { id }),
  /** A copy named "… copy", placed right after the original. */
  duplicatePrintArea: (id: number) => invoke<PrintArea>('duplicate_print_area', { id }),
  /** `ids` must name each of the set's areas once. */
  reorderPrintAreas: (setId: number, ids: number[]) => invoke<void>('reorder_print_areas', { setId, ids }),
  /** Composes the set's file from the library; refused if the set or the content changed. */
  preparePublish: (request: PublishRequest, onProgress: (p: PagesProgress) => void) => {
    const progress = new Channel<PagesProgress>();
    progress.onmessage = onProgress;
    return invoke<PrintPreview>('prepare_publish', { request, progress });
  },
  /**
   * Starts a print over Google's map: the area and size each page needs captured. The pictures for a
   * `preview` can also be used for a page a little way off.
   */
  planGooglePrint: (target: ({ print: PrintRequest } | { publish: PublishRequest }) & { frame: GoogleFrame; preview: boolean }) =>
    invoke<GooglePrintStarted>('plan_google_print', { request: target }),
  /** Takes a picture of the window and keeps the map's part for one page of that print. */
  showGoogleView: (request: { session: number; shots: { lng: number; lat: number; zoom: number }[] }) =>
    invoke<'ready' | 'waiting' | 'hidden'>('show_google_view', { request }),
  captureGoogleView: (capture: GoogleCapture) => invoke<boolean>('capture_google_view', { capture }),
  endGooglePrint: () => invoke<void>('end_google_print'),
  /** Page `page` (from 0) of the file `token` names. */
  printPagePreview: (token: number, page: number) =>
    invoke<PrintPagePreview>('print_page_preview', { token, page }),
  /** Projects first, then tags, each in name order. */
  listGroups: () => invoke<PhotoGroup[]>('list_groups'),
  /** Rejects an empty, over-long or already used name (letter case ignored). */
  createGroup: (kind: GroupKind, name: string) => invoke<PhotoGroup>('create_group', { kind, name }),
  /** Resolves to the name as stored (trimmed). */
  renameGroup: (kind: GroupKind, id: number, name: string) =>
    invoke<string>('rename_group', { kind, id, name }),
  /** Removes the project or tag and its links only; no photo is removed. */
  deleteGroup: (kind: GroupKind, id: number) => invoke<void>('delete_group', { kind, id }),
  /** Adds or removes up to 10,000 photos, all or nothing; resolves to how many links changed. */
  setGroupMembers: (kind: GroupKind, id: number, photoIds: number[], member: boolean) =>
    invoke<number>('set_group_members', { kind, id, photoIds, member }),
  /** Adds or removes drawings in a project, all or nothing. Returns how many links changed. */
  setProjectDrawings: (projectId: number, drawingIds: number[], member: boolean) =>
    invoke<number>('set_project_drawings', { projectId, drawingIds, member }),
  /**
   * Removes up to 10,000 photos from the library, all or nothing; their files are not touched.
   * Resolves to how many were removed. Refused while a file job runs.
   */
  removePhotos: (ids: number[]) => invoke<number>('remove_photos', { ids }),
};
