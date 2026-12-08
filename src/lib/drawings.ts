// Pure helpers for showing CAD drawings on the map and entering control points. No DOM and no
// MapLibre import, so they are tested directly.
import type { Control, DrawingFeature, DrawingInfo } from './api';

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
