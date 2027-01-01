import type { ImageryChoice, Margin, Paper, Point, PrintPreview, PrintRequest, PrintSaved } from './api';
import type { MapDrawing } from './drawings';
import type { Bounds } from './geo';
import type { PrintableMap } from './online';
import { defaultItems, pageItems, type ItemSettings } from './pageItems';

/** What the person sets in the print panel. Everything else comes from what the map shows. */
export type PrintSettings = { title: string; subtitle: string; paper: Paper; landscape: boolean; margin: Margin; items: ItemSettings };

/** Half an inch, which every office and plotter printer prints inside. */
export const DEFAULT_MARGIN: Margin = '0.5in';

export const defaultPrintSettings = (): PrintSettings => ({
  title: 'Photo map',
  subtitle: '',
  paper: 'letter',
  landscape: true,
  margin: DEFAULT_MARGIN,
  items: defaultItems(),
});

/** The margins on offer: inch steps, then their nearest whole millimetres. */
export const MARGINS: { value: Margin; label: string }[] = [
  ...[0.25, 0.5, 0.75, 1, 1.25].map((i) => ({ value: `${i}in` as Margin, label: `${i} in` })),
  ...[6, 13, 19, 25, 32].map((m) => ({ value: `${m}mm` as Margin, label: `${m} mm` })),
];
/** The composer's limit for the title and the subtitle, in characters. */
export const PRINT_TEXT_MAX = 300;

/**
 * Whether an area is at least as wide as it is tall on the map (Web Mercator, as the page draws
 * it), so a page in landscape suits it. The page's orientation starts from this until the person
 * picks one; their pick always wins.
 */
export function landscapeFor(e: { west: number; south: number; east: number; north: number }): boolean {
  const y = (lat: number) => {
    const phi = (Math.max(-85.0511, Math.min(85.0511, lat)) * Math.PI) / 180;
    return Math.log(Math.tan(Math.PI / 4 + phi / 2));
  };
  const w = ((e.east - e.west) * Math.PI) / 180;
  const h = y(e.north) - y(e.south);
  return !(h > w);
}

/**
 * The map's view as the area to print. The map can report longitudes past ±180 when the view
 * crosses the antimeridian or shows more than one copy of the world; this keeps the same view but
 * starts it within [-180, 180) and never asks for more than one world's width. A wider view loses
 * as much from each side, so the page stays centred where the map is and its markers line up.
 */
export function printExtent(b: Bounds): PrintRequest['extent'] {
  const spare = Math.max(0, b.east - b.west - 360) / 2;
  const shift = 360 * Math.floor((b.west + spare + 180) / 360);
  const west = b.west + spare - shift;
  const east = Math.min(b.east - spare - shift, west + 360);
  return { west, south: Math.max(b.south, -90), east, north: Math.min(b.north, 90) };
}

/** The tile size MapLibre measures zoom in: the world is this many pixels wide at zoom 0. */
const WORLD_PX = 512;

const mercatorY = (lat: number) => (1 - Math.asinh(Math.tan((lat * Math.PI) / 180)) / Math.PI) / 2;
const latitude = (y: number) => (Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180) / Math.PI;

/** A map's view: its middle, zoom and size on screen. */
export type MapFrame = { lng: number; lat: number; zoom: number; width: number; height: number };

/**
 * The north-up rectangle of a turned map's view: the ground the window would show with the same
 * middle, zoom and size were north up. The page is this rectangle turned to the map's bearing.
 */
export function uprightBounds(v: MapFrame): Bounds {
  const world = WORLD_PX * 2 ** v.zoom;
  const span = (v.width / world) * 360;
  const y = mercatorY(v.lat);
  const half = v.height / world / 2;
  return { west: v.lng - span / 2, east: v.lng + span / 2, south: latitude(y + half), north: latitude(y - half) };
}

/** The middle and zoom at which a window of this size shows the whole of `b`, north up. */
export function frameFor(b: Bounds, width: number, height: number): { lng: number; lat: number; zoom: number } {
  const [top, bottom] = [mercatorY(b.north), mercatorY(b.south)];
  const zoom = Math.log2(Math.min(width / ((b.east - b.west) / 360), height / (bottom - top)) / WORLD_PX);
  return { lng: (b.west + b.east) / 2, lat: latitude((top + bottom) / 2), zoom };
}

/**
 * Why the print panel can't open now, or null when it can. The fixture points are test data and
 * never printed; with no map there is nothing to print. Whether the map is ready is checked again
 * when the page is made, from the camera at that moment (see `printArea`).
 */
export type DrawingsState = 'ready' | 'loading' | 'stale';

export function printBlocked(fixtures: boolean, hasMap: boolean, drawings: DrawingsState = 'ready'): string | null {
  if (fixtures) return 'Publishing is for your photo library, not the fixture points.';
  if (!hasMap) return 'Nothing is on the map to publish.';
  // The drawings for the chosen project are still being read: a page made now could miss some.
  if (drawings === 'loading') return 'Loading: the drawings for this project are still being read.';
  // A reload failed, so the drawings for the chosen project are not confirmed: a page could miss
  // some or include ones that no longer belong.
  if (drawings === 'stale') {
    return 'Stale: the projects or drawings could not be reloaded. Switch to another page and back to try again.';
  }
  return null;
}

/** The map's camera at one moment, read from the map itself, not from its last reported view. */
export type CameraState = { moving: boolean; bearing: number; pitch: number; bounds: Bounds };

/**
 * The area to print, from the camera at the moment a page is made, or why there is
 * none. A map that has not loaded yet (including one just replaced) or is still moving (dragging,
 * zooming, or flying to a photo or a drawing) is refused rather than printed from an older view.
 * The page is flat, so a tilted camera is refused too. A turned one is published turned: its
 * `bounds` are then the upright rectangle (`uprightBounds`).
 */
export function printArea(camera: CameraState | null): Bounds | string {
  if (!camera) return 'The map is still loading.';
  if (camera.moving) return 'The map is still moving.';
  if (Math.abs(camera.pitch) > 1e-9) return 'The map is tilted, and the page can only be published flat.';
  return camera.bounds;
}

/**
 * The map to print under the page: the one shown, when the person keeps "Include the map imagery"
 * ticked.
 */
export function imageryChoice(map: PrintableMap | null, wanted: boolean): ImageryChoice | null {
  if (!map || !wanted) return null;
  return { source: map.source };
}

/** Where the preview image stands: Save is offered only for a page the person has seen. */
export type PreviewImage = 'loading' | 'shown' | 'failed';

export function canSavePreview(image: PreviewImage): boolean {
  return image === 'shown';
}

export const PREVIEW_FAILED = 'The preview could not be shown.';

/** How long the settings and the map must stay unchanged before the live preview is made again. */
export const PREVIEW_DELAY_MS = 500;

/** A change that leaves the map alone says it is updating only after this long. */
export const SLOW_MS = 1500;

/** Longitudes and latitudes closer than this (about 0.1 mm) are the same view. */
const SAME_DEG = 1e-9;

/**
 * `r` with the last request's extent when both show the same view. A camera moved away and back
 * (as a capture of Google's map does) can differ in the last digits, and that is no new page.
 */
export function steady(r: PrintRequest, last: PrintRequest | null): PrintRequest {
  if (!last) return r;
  const a = r.extent;
  const b = last.extent;
  const same =
    Math.abs(r.bearing - last.bearing) < SAME_DEG &&
    (['west', 'south', 'east', 'north'] as const).every((k) => Math.abs(a[k] - b[k]) < SAME_DEG);
  return same ? { ...r, extent: b, bearing: last.bearing } : r;
}

/** What a page is made from; two requests with the same key make the same page. */
export function pageKey(r: PrintRequest): string {
  return JSON.stringify({ ...r, imagery: r.imagery && { ...r.imagery, capture: undefined } });
}

/** What pictures of Google's map are taken for: the map box, whatever is drawn or written over it. */
export function captureKey(r: PrintRequest): string {
  return JSON.stringify([r.imagery?.source, r.paper, r.landscape, r.margin, r.extent]);
}

let last: Promise<unknown> = Promise.resolve();

/**
 * Runs print work one piece at a time, across both publish panels: native code refuses a page
 * while another is being made, and a panel can close while its page still is.
 */
export function inTurn<T>(work: () => Promise<T>): Promise<T> {
  const run = last.then(work);
  last = run.catch(() => {});
  return run;
}

/**
 * The request for the page the map shows now: each photo at the position it is drawn, and each
 * drawing with the display key its lines were made from. The app checks both against the library
 * and refuses the page if either has changed. The composer leaves out anything outside the area.
 */
export function buildPrintRequest(
  settings: PrintSettings,
  bounds: Bounds,
  photos: (Point & { lon: number; lat: number })[],
  drawings: MapDrawing[],
  imagery: ImageryChoice | null = null,
  bearing = 0,
): PrintRequest {
  return {
    title: settings.title.trim(),
    subtitle: settings.subtitle.trim(),
    paper: settings.paper,
    landscape: settings.landscape,
    margin: settings.margin,
    extent: printExtent(bounds),
    bearing,
    photos: photos.map((p) => ({ id: p.id, lon: p.lon, lat: p.lat })),
    drawings: drawings.map((d) => ({ id: d.id, display: d.display })),
    imagery,
    items: pageItems(settings.items),
  };
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** One line about what the previewed page holds, for the one-page publish. */
export function previewLine(p: PrintPreview): string {
  const { photos, paths } = p.summary;
  const parts = [plural(photos, 'photo', 'photos')];
  if (paths > 0) parts.push(plural(paths, 'drawing line or area', 'drawing lines and areas'));
  const left = p.summary.highlightsCovering ?? 0;
  const note = left > 0 ? ` ${plural(left, 'highlighted photo covers or crosses', 'highlighted photos cover or cross')} a line or another item; drag ${left === 1 ? 'it' : 'them'} on the preview to move.` : '';
  return `${parts.join(', ')}.${note}`;
}

/** What saving did, in a sentence, and a note when a temporary copy was left behind. */
export function savedLines(s: PrintSaved): { text: string; left: string | null } {
  const text = s.replaced ? `Replaced ${s.fileName} with the new file.` : `Saved ${s.fileName}.`;
  const left = s.tempLeft
    ? `A temporary copy, ${s.tempLeft}, could not be removed from the same folder. It is a copy of the new file and can be deleted.`
    : null;
  return { text, left };
}
