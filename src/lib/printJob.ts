import type { Paper, Point, PrintPreview, PrintRequest, PrintSaved } from './api';
import type { MapDrawing } from './drawings';
import type { Bounds } from './geo';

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
 * Why printing can't start now, or null when it can. The fixture points are test data and never
 * printed; with no map reporting its view there is no area to print.
 */
export function printBlocked(fixtures: boolean, bounds: Bounds | null): string | null {
  if (fixtures) return 'Printing is for your photo library, not the fixture points.';
  if (!bounds) return 'Nothing is on the map to print.';
  return null;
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
