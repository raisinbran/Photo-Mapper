import type { ImageryChoice, Paper, Point, PrintPreview, PrintRequest, PrintSaved } from './api';
import type { MapDrawing } from './drawings';
import type { Bounds } from './geo';
import type { PrintableMap } from './online';

/** What the person sets in the print panel. Everything else comes from what the map shows. */
export type PrintSettings = { title: string; subtitle: string; paper: Paper; landscape: boolean };

export const defaultPrintSettings = (): PrintSettings => ({
  title: 'Photo map',
  subtitle: '',
  paper: 'letter',
  landscape: true,
});

export const PAPERS: { value: Paper; label: string }[] = [
  { value: 'letter', label: 'Letter (8.5 × 11 in)' },
  { value: 'legal', label: 'Legal (8.5 × 14 in)' },
  { value: 'tabloid', label: 'Tabloid (11 × 17 in)' },
  { value: 'a4', label: 'A4 (210 × 297 mm)' },
  { value: 'a3', label: 'A3 (297 × 420 mm)' },
];

/** Half an inch on every side. */
export const PRINT_MARGIN_PT = 36;
/** The composer's limit for the title and the subtitle, in characters. */
export const PRINT_TEXT_MAX = 300;

/**
 * The map's view as the area to print. The map can report longitudes past ±180 when the view
 * crosses the antimeridian or shows more than one copy of the world; this keeps the same view but
 * starts it within [-180, 180) and never asks for more than one world's width.
 */
export function printExtent(b: Bounds): PrintRequest['extent'] {
  const shift = 360 * Math.floor((b.west + 180) / 360);
  const west = b.west - shift;
  const east = Math.min(b.east - shift, west + 360);
  return { west, south: Math.max(b.south, -90), east, north: Math.min(b.north, 90) };
}

/**
 * Why the print panel can't open now, or null when it can. The fixture points are test data and
 * never printed; with no map there is nothing to print. Whether the map is ready is checked again
 * when the page is made, from the camera at that moment (see `printArea`).
 */
export function printBlocked(fixtures: boolean, hasMap: boolean): string | null {
  if (fixtures) return 'Printing is for your photo library, not the fixture points.';
  if (!hasMap) return 'Nothing is on the map to print.';
  return null;
}

/** The map's camera at one moment, read from the map itself, not from its last reported view. */
export type CameraState = { moving: boolean; bearing: number; pitch: number; bounds: Bounds };

/**
 * The area to print, from the camera at the moment the person asks for a preview, or why there is
 * none. A map that has not loaded yet (including one just replaced) or is still moving (dragging,
 * zooming, or flying to a photo or a drawing) is refused rather than printed from an older view.
 * The page is drawn north-up and flat, so a turned or tilted camera is refused too.
 */
export function printArea(camera: CameraState | null): Bounds | string {
  if (!camera) return 'The map is still loading. Preview the page again in a moment.';
  if (camera.moving) return 'The map is still moving. Preview the page again once it stops.';
  if (Math.abs(camera.bearing) > 1e-9 || Math.abs(camera.pitch) > 1e-9) {
    return 'The map is turned or tilted, and the page can only be printed north-up and flat.';
  }
  return camera.bounds;
}

/**
 * The map to print under the page: the one shown, when the person keeps "Print the map imagery"
 * ticked. MapTiler goes with the person's word on their plan; native code refuses it without.
 */
export function imageryChoice(map: PrintableMap | null, wanted: boolean, planPrints: boolean): ImageryChoice | null {
  if (!map || !wanted) return null;
  return { source: map.source, planPrints: map.maptiler && planPrints };
}

/**
 * What the page leaves out or draws differently from the map, said before it is made. The
 * photos and drawings are vector drawings; the map under them is the shown map's imagery, or
 * white.
 */
export function printNotes(online: boolean, map: PrintableMap | null = null, wanted = false): string[] {
  const under = map && wanted
    ? map.google
      ? `The page shows the photos and drawings over the map shown now, ${map.label}, captured from this window with Google's credit. While it is captured, the window shows only the map; many pages can take several minutes. Google allows printing its maps for non-commercial or personal use.`
      : `The page shows the photos and drawings over the map shown now, ${map.label}, with its credit. Downloading it can take a minute for a large area.`
    : map
      ? 'The page shows the photos and drawings on white, without the map.'
      : online
        ? 'The page shows the photos and drawings on white.'
        : 'The page shows the photos and drawings on white, with no background map.';
  return [
    under,
    'Each photo is its own dot. Groups that the map shows as a number are printed as their dots.',
    'Drawings are printed in orange, with light orange fills, whatever their opacity on the map.',
    'The page has half-inch margins, a title, a scale bar and a legend.',
  ];
}

/** Where the preview image stands: Save is offered only for a page the person has seen. */
export type PreviewImage = 'loading' | 'shown' | 'failed';

/**
 * What the preview says when Google's map may not have drawn on some pages (a picture was nearly
 * one colour); null when there are none. Saving asks again in a window of its own.
 */
export function checkPagesLine(preview: { checkMap: boolean; checkPages: number[] }): string | null {
  if (!preview.checkMap) return null;
  const pages = preview.checkPages;
  const first =
    "This map imagery was copied from Google's map in the window. Check that every page shows Google's map, and nothing else from the window, before saving.";
  if (pages.length === 0) return first;
  const list =
    pages.length === 1 ? `page ${pages[0]}` : `pages ${pages.slice(0, -1).join(', ')} and ${pages[pages.length - 1]}`;
  return `${first} Google's map looked blank in part of ${list}: it may not have finished drawing, or it may be open water or empty land there.`;
}

export function canSavePreview(image: PreviewImage): boolean {
  return image === 'shown';
}

export const PREVIEW_FAILED =
  'The preview could not be shown, so this page cannot be saved. Choose Change settings and make the preview again.';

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
    marginPt: PRINT_MARGIN_PT,
    extent: printExtent(bounds),
    photos: photos.map((p) => ({ id: p.id, lon: p.lon, lat: p.lat })),
    drawings: drawings.map((d) => ({ id: d.id, display: d.display })),
    imagery,
  };
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** One line about what the previewed page holds. */
export function previewLine(p: PrintPreview): string {
  const { photos, paths } = p.summary;
  const parts = [plural(photos, 'photo', 'photos')];
  if (paths > 0) parts.push(plural(paths, 'drawing line or area', 'drawing lines and areas'));
  return `The page shows ${parts.join(' and ')}.`;
}

/** What saving did, in a sentence, and a note when a temporary copy was left behind. */
export function savedLines(s: PrintSaved): { text: string; left: string | null } {
  const text = s.replaced ? `Replaced ${s.fileName} with the new page.` : `Saved ${s.fileName}.`;
  const left = s.tempLeft
    ? `A temporary copy, ${s.tempLeft}, could not be removed from the same folder. It holds the same page and can be deleted.`
    : null;
  return { text, left };
}
