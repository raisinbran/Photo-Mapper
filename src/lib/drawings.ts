// Pure helpers for showing CAD drawings on the map and entering control points. No DOM and no
// MapLibre import, so they are tested directly.
import type { Control, DrawingFeature, DrawingInfo } from './api';

export type LineFeature = {
  type: 'Feature';
  properties: { layer: string };
  geometry: { type: 'LineString'; coordinates: [number, number][] };
};
export type LineCollection = { type: 'FeatureCollection'; features: LineFeature[] };

/** Names of the layers the person switched off in one drawing. */
export function hiddenLayers(drawing: Pick<DrawingInfo, 'layers'>): Set<string> {
  return new Set(drawing.layers.filter((l) => !l.visible).map((l) => l.name));
}

/**
 * Map lines for a registered drawing's `[lon, lat]` features, minus hidden layers. A closed ring
 * is drawn by repeating its first point. Anything with fewer than two points, or a point that is
 * not a finite place on Earth, is dropped, so one bad feature cannot break the whole layer.
 */
export function toLines(features: DrawingFeature[], hidden: ReadonlySet<string>): LineCollection {
  const out: LineFeature[] = [];
  for (const f of features) {
    if (hidden.has(f.layer) || f.points.length < 2) continue;
    if (!f.points.every(isPlace)) continue;
    const coordinates = f.closed ? [...f.points, f.points[0]] : f.points;
    out.push({
      type: 'Feature',
      properties: { layer: f.layer },
      geometry: { type: 'LineString', coordinates },
    });
  }
  return { type: 'FeatureCollection', features: out };
}

function isPlace(p: [number, number]): boolean {
  return (
    Number.isFinite(p[0]) &&
    Number.isFinite(p[1]) &&
    p[0] >= -180 &&
    p[0] <= 180 &&
    p[1] >= -90 &&
    p[1] <= 90
  );
}

/** Drawings that should be on the map now: registered and switched on. */
export function plottable(drawings: DrawingInfo[]): DrawingInfo[] {
  return drawings.filter((d) => d.visible && d.registration !== null);
}

export type ControlText = { x: string; y: string; lon: string; lat: string };
export type ControlResult = { ok: true; control: Control } | { ok: false; reason: string };

function num(text: string): number | null {
  const t = text.trim();
  if (t === '' || !/^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(t)) return null;
  const v = Number(t);
  return Number.isFinite(v) ? v : null;
}

/**
 * One control point from the four text boxes. Decimal degrees only, west and south negative, so
 * a pasted "40.7, -73.9" cannot be silently read the wrong way round: latitude is checked
 * against 90 and a swapped pair is named.
 */
export function parseControl(t: ControlText): ControlResult {
  const x = num(t.x);
  const y = num(t.y);
  if (x === null || y === null) return { ok: false, reason: 'Enter the drawing X and Y as numbers.' };
  const lon = num(t.lon);
  const lat = num(t.lat);
  if (lon === null || lat === null) {
    return { ok: false, reason: 'Enter longitude and latitude in decimal degrees.' };
  }
  if (lat < -90 || lat > 90) {
    return {
      ok: false,
      reason:
        Math.abs(lon) <= 90
          ? 'Latitude must be between -90 and 90. Longitude and latitude may be swapped.'
          : 'Latitude must be between -90 and 90.',
    };
  }
  if (lon < -180 || lon > 180) return { ok: false, reason: 'Longitude must be between -180 and 180.' };
  return { ok: true, control: { drawing: [x, y], lon, lat } };
}

/** How trustworthy a fit looks, in words for the person. Never claims survey accuracy. */
export function fitSummary(fit: { maxM: number; redundant: number }): {
  level: 'unchecked' | 'good' | 'check';
  text: string;
} {
  const m = (v: number) => (v < 10 ? v.toFixed(2) : v.toFixed(1)) + ' m';
  if (fit.redundant === 0) {
    return {
      level: 'unchecked',
      text: 'Two controls always fit exactly. Add a third to check the placement.',
    };
  }
  if (fit.maxM <= 0.5) return { level: 'good', text: `Largest control miss ${m(fit.maxM)}.` };
  return {
    level: 'check',
    text: `Largest control miss ${m(fit.maxM)}. Check the controls and the drawing units.`,
  };
}

export type MapDrawing = { id: number; opacity: number; lines: LineCollection };
/** Fetched `[lon, lat]` geometry by placement, so toggling a layer never refetches. */
export type GeometryCache = Map<string, DrawingFeature[]>;

/** Changes whenever a drawing's geometry or placement could have changed. */
export function placementKey(d: DrawingInfo): string {
  return `${d.id}:${d.sizeBytes}:${d.featureCount}:${JSON.stringify(d.registration)}`;
}

/**
 * Map data for every plottable drawing. One drawing that fails to load is reported in `failed`
 * and left off the map; the others still draw. Cache entries for drawings that are gone or
 * moved are dropped.
 */
export async function mapDrawings(
  list: DrawingInfo[],
  fetchGeometry: (id: number) => Promise<DrawingFeature[]>,
  cache: GeometryCache,
): Promise<{ drawings: MapDrawing[]; failed: number[] }> {
  const wanted = plottable(list);
  const keep = new Set(wanted.map(placementKey));
  for (const key of [...cache.keys()]) if (!keep.has(key)) cache.delete(key);
  const drawings: MapDrawing[] = [];
  const failed: number[] = [];
  for (const d of wanted) {
    const key = placementKey(d);
    let features = cache.get(key);
    if (!features) {
      try {
        features = await fetchGeometry(d.id);
      } catch {
        failed.push(d.id);
        continue;
      }
      cache.set(key, features);
    }
    drawings.push({ id: d.id, opacity: d.opacity, lines: toLines(features, hiddenLayers(d)) });
  }
  return { drawings, failed };
}

const UNIT_NAMES: Record<string, string> = {
  unitless: 'no unit declared',
  inches: 'inches',
  feet: 'feet',
  us_survey_feet: 'US survey feet',
  miles: 'miles',
  millimeters: 'millimetres',
  centimeters: 'centimetres',
  meters: 'metres',
  kilometers: 'kilometres',
  yards: 'yards',
  other: 'an unsupported unit',
};
const METRES_PER_UNIT: Record<string, number> = {
  inches: 0.0254,
  feet: 0.3048,
  us_survey_feet: 1200 / 3937,
  miles: 1609.344,
  millimeters: 0.001,
  centimeters: 0.01,
  meters: 1,
  kilometers: 1000,
  yards: 0.9144,
};

export function unitName(units: string): string {
  return UNIT_NAMES[units] ?? 'an unknown unit';
}

/** A plain sentence for something the reader left out, so no gap in a drawing is silent. */
export function warningText(w: { code: string; subject: string; count: number }): string {
  const n = w.count;
  const things = (one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  switch (w.code) {
    case 'unsupported':
      return `${things('item', 'items')} of type ${w.subject} not drawn.`;
    case 'paper_space':
      return `${things('item', 'items')} on a layout sheet skipped.`;
    case 'tilted_plane':
      return `${things('item', 'items')} drawn on a tilted plane skipped.`;
    case 'bad_block_reference':
      return `${things('block reference', 'block references')} could not be followed.`;
    case 'malformed':
      return `${things('damaged item', 'damaged items')} skipped.`;
    case 'truncated':
      return 'The drawing is too large and was cut short.';
    default:
      return `${things('item', 'items')} skipped.`;
  }
}

/**
 * A note when the fitted scale disagrees with the unit the drawing declares by more than 2%,
 * the usual sign of feet read as metres or a wrong control. Empty when it agrees or no unit is
 * declared.
 */
export function scaleNote(units: string, scale: number): string | null {
  const expected = METRES_PER_UNIT[units];
  if (!expected || !Number.isFinite(scale) || scale <= 0) return null;
  const ratio = scale / expected;
  if (Math.abs(ratio - 1) <= 0.02) return null;
  return `The drawing says it is in ${unitName(units)}, but the controls imply ${scale.toPrecision(4)} m per unit (${ratio.toPrecision(3)} times that). Check the units and the controls.`;
}
