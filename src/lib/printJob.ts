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

/**
 * Why the print panel can't open now, or null when it can. The fixture points are test data and
 * never printed; with no map there is nothing to print. Whether the map is ready is checked again
 * when the page is made, from the camera at that moment (see `printArea`).
 */
export function printBlocked(fixtures: boolean, hasMap: boolean): string | null {
  if (fixtures) return 'Publishing is for your photo library, not the fixture points.';
  if (!hasMap) return 'Nothing is on the map to publish.';
  return null;
}

/** The map's camera at one moment, read from the map itself, not from its last reported view. */
export type CameraState = { moving: boolean; bearing: number; pitch: number; bounds: Bounds };

/**
 * The area to print, from the camera at the moment a page is made, or why there is
 * none. A map that has not loaded yet (including one just replaced) or is still moving (dragging,
 * zooming, or flying to a photo or a drawing) is refused rather than printed from an older view.
 * The page is drawn north-up and flat, so a turned or tilted camera is refused too.
 */
export function printArea(camera: CameraState | null): Bounds | string {
  if (!camera) return 'The map is still loading.';
  if (camera.moving) return 'The map is still moving.';
  if (Math.abs(camera.bearing) > 1e-9 || Math.abs(camera.pitch) > 1e-9) {
    return 'The map is turned or tilted, and the page can only be published north-up and flat.';
  }
  return camera.bounds;
}

/**
 * The map to print under the page: the one shown, when the person keeps "Include the map imagery"
 * ticked. MapTiler goes with the person's word on their plan; native code refuses it without.
 */
export function imageryChoice(map: PrintableMap | null, wanted: boolean, planPrints: boolean): ImageryChoice | null {
  if (!map || !wanted) return null;
  return { source: map.source, planPrints: map.maptiler && planPrints };
}

/** Where the preview image stands: Save is offered only for a page the person has seen. */
export type PreviewImage = 'loading' | 'shown' | 'failed';

/**
 * What the preview says when Google's map may not have drawn on some pages (a picture was nearly
 * one colour); null when there are none. Saving asks again in a window of its own.
 */
export function checkPagesLine(pages: number[]): string | null {
  if (pages.length === 0) return null;
  const list =
    pages.length === 1 ? `page ${pages[0]}` : `pages ${pages.slice(0, -1).join(', ')} and ${pages[pages.length - 1]}`;
  const which = pages.length === 1 ? 'that page' : 'those pages';
  return `Google's map looks blank in part of ${list}. Check ${which} before saving.`;
}

export function canSavePreview(image: PreviewImage): boolean {
  return image === 'shown';
}

export const PREVIEW_FAILED = 'The preview could not be shown.';

/** How long the settings and the map must stay unchanged before the live preview is made again. */
export const PREVIEW_DELAY_MS = 500;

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
  const same = (['west', 'south', 'east', 'north'] as const).every((k) => Math.abs(a[k] - b[k]) < SAME_DEG);
  return same ? { ...r, extent: b } : r;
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
): PrintRequest {
  return {
    title: settings.title.trim(),
    subtitle: settings.subtitle.trim(),
    paper: settings.paper,
    landscape: settings.landscape,
    margin: settings.margin,
    extent: printExtent(bounds),
    photos: photos.map((p) => ({ id: p.id, lon: p.lon, lat: p.lat })),
    drawings: drawings.map((d) => ({ id: d.id, display: d.display })),
    imagery,
    items: pageItems(settings.items),
  };
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/**
 * One line about what the previewed page holds. It is for the one-page publish only, where a
 * second page can only be the photo key.
 */
export function previewLine(p: PrintPreview): string {
  const { photos, paths } = p.summary;
  const parts = [plural(photos, 'photo', 'photos')];
  if (paths > 0) parts.push(plural(paths, 'drawing line or area', 'drawing lines and areas'));
  const key = p.pages > 1 ? ' The photos are numbered; a key follows the map.' : '';
  return `${parts.join(', ')}.${key}`;
}

/** What saving did, in a sentence, and a note when a temporary copy was left behind. */
export function savedLines(s: PrintSaved): { text: string; left: string | null } {
  const text = s.replaced ? `Replaced ${s.fileName} with the new file.` : `Saved ${s.fileName}.`;
  const left = s.tempLeft
    ? `A temporary copy, ${s.tempLeft}, could not be removed from the same folder. It is a copy of the new file and can be deleted.`
    : null;
  return { text, left };
}
