// Pure helpers for showing CAD drawings on the map and entering control points. No DOM and no
// MapLibre import, so they are tested directly.
import type { Control, DrawingFeature, DrawingInfo, Registration } from './api';

export type LineFeature = {
  type: 'Feature';
  properties: { layer: string };
  geometry: { type: 'LineString'; coordinates: [number, number][] };
};
export type LineCollection = {
  type: 'FeatureCollection';
  features: LineFeature[];
  /** Features left off the map because their points were not usable (not hidden layers). */
  dropped: number;
};

/** Names of the layers the person switched off in one drawing. */
export function hiddenLayers(drawing: Pick<DrawingInfo, 'layers'>): Set<string> {
  return new Set(drawing.layers.filter((l) => !l.visible).map((l) => l.name));
}

/**
 * Longitudes made continuous along a line, so a drawing that crosses the antimeridian is drawn
 * the short way (for example 179.9 then -179.9 becomes 179.9 then 180.1) instead of as a line
 * across the whole map. MapLibre accepts longitudes beyond 180.
 */
export function unwrap(points: [number, number][]): [number, number][] {
  const out: [number, number][] = [];
  let shift = 0;
  for (let i = 0; i < points.length; i++) {
    const [lon, lat] = points[i];
    if (i > 0) {
      const prev = points[i - 1][0];
      if (lon - prev > 180) shift -= 360;
      else if (lon - prev < -180) shift += 360;
    }
    out.push([lon + shift, lat]);
  }
  return out;
}

/**
 * Map lines for a registered drawing's `[lon, lat]` features, minus hidden layers. A closed ring
 * is drawn by repeating its first point. A feature with fewer than two points, or a point that
 * is not a finite place on Earth, is left off and counted in `dropped`, so one bad feature cannot
 * break the layer and the person is told something is missing.
 */
export function toLines(features: DrawingFeature[], hidden: ReadonlySet<string>): LineCollection {
  const out: LineFeature[] = [];
  let dropped = 0;
  for (const f of features) {
    if (hidden.has(f.layer)) continue;
    if (f.points.length < 2 || !f.points.every(isPlace)) {
      dropped += 1;
      continue;
    }
    const pts = unwrap(f.points);
    const coordinates = f.closed ? [...pts, pts[0]] : pts;
    out.push({
      type: 'Feature',
      properties: { layer: f.layer },
      geometry: { type: 'LineString', coordinates },
    });
  }
  return { type: 'FeatureCollection', features: out, dropped };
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

export type MapDrawing = {
  id: number;
  opacity: number;
  lines: LineCollection;
};
/** Fetched `[lon, lat]` geometry by placement, so toggling a layer never refetches. */
export type GeometryCache = ReadonlyMap<string, DrawingFeature[]>;

/**
 * Changes whenever a drawing's geometry or placement could have changed. `revision` is the
 * stored content hash and reader version, so a refresh that keeps the same size and feature
 * count still gets a new key.
 */
export function placementKey(d: DrawingInfo): string {
  return `${d.id}:${d.revision}:${JSON.stringify(d.registration)}`;
}

export type MapResult = {
  drawings: MapDrawing[];
  /** Drawings whose geometry could not be loaded. */
  failed: number[];
  /** Why each failed drawing could not load, by drawing id. */
  reasons: Record<number, string>;
  /** Features left off the map because their points were unusable, over all drawings. */
  dropped: number;
  /** The cache to use next time. The caller keeps it only if this result is still the newest. */
  cache: GeometryCache;
};

/**
 * Map data for every plottable drawing. One drawing that fails to load is reported in `failed`
 * and left off the map; the others still draw. This does not change `cache`: it returns the
 * cache for the next call, containing only entries for drawings still on the map, so an answer
 * that arrives too late to be used cannot leave anything behind.
 */
export async function mapDrawings(
  list: DrawingInfo[],
  fetchGeometry: (id: number) => Promise<DrawingFeature[]>,
  cache: GeometryCache,
): Promise<MapResult> {
  const next = new Map<string, DrawingFeature[]>();
  const drawings: MapDrawing[] = [];
  const failed: number[] = [];
  const reasons: Record<number, string> = {};
  let dropped = 0;
  for (const d of plottable(list)) {
    const key = placementKey(d);
    let features = cache.get(key);
    if (!features) {
      try {
        features = await fetchGeometry(d.id);
      } catch (e) {
        failed.push(d.id);
        reasons[d.id] = `${e}`;
        continue;
      }
    }
    next.set(key, features);
    const lines = toLines(features, hiddenLayers(d));
    dropped += lines.dropped;
    drawings.push({ id: d.id, opacity: d.opacity, lines });
  }
  return { drawings, failed, reasons, dropped, cache: next };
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
      return 'The drawing is over the size limit, so only part of it was read and it is incomplete. Remove unneeded layers from the file and import it again.';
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

/** The control text as it stands, ignoring blank rows and stray spaces, for telling edits apart. */
export function controlsSnapshot(rows: ControlText[]): string {
  return JSON.stringify(
    rows
      .map((r) => [r.x.trim(), r.y.trim(), r.lon.trim(), r.lat.trim()])
      .filter((r) => r.some((v) => v !== '')),
  );
}

/** A fit computed from one exact snapshot of the control text. */
export type LocalFit = {
  snapshot: string;
  /** The drawing revision the fit was computed against. */
  revision: string;
  fit: Registration;
  saved: boolean;
};

export type ShownPlacement = {
  fit: Registration | null;
  /** What the person is looking at, so a preview is never mistaken for a saved placement. */
  label: 'Preview' | 'Saved placement' | null;
  /** The text was edited after the last check, so that check says nothing about it. */
  edited: boolean;
  /** The drawing was reloaded with different content after the last check. */
  reloaded: boolean;
};

/**
 * Which fit to show next to the control boxes. A check or save counts only while the text still
 * matches what it was computed from AND the drawing is still the revision it was computed
 * against; a save also needs the stored placement to exist, since that is what decides whether
 * a drawing is placed. Otherwise the old result is hidden, the stored placement (if any) stays
 * visible labelled as saved, and the person is told what happened.
 */
export function shownPlacement(
  local: LocalFit | null,
  rows: ControlText[],
  stored: Registration | null,
  revision: string,
): ShownPlacement {
  const sameRevision = local !== null && local.revision === revision;
  const sameText = local !== null && local.snapshot === controlsSnapshot(rows);
  if (local && sameRevision && sameText && (!local.saved || stored !== null)) {
    return {
      fit: local.fit,
      label: local.saved ? 'Saved placement' : 'Preview',
      edited: false,
      reloaded: false,
    };
  }
  return {
    fit: stored,
    label: stored ? 'Saved placement' : null,
    edited: local !== null && sameRevision && !sameText,
    reloaded: local !== null && !sameRevision,
  };
}

/** The file was reloaded with different content: the controls remain, but must be confirmed. */
export function needsConfirmation(d: Pick<DrawingInfo, 'controls' | 'registration'>): boolean {
  return d.controls.length > 0 && d.registration === null;
}
