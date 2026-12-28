import type { Point } from './api';

/** A point that can be drawn on the map. */
export type Located = Point & { lon: number; lat: number };

export const isLocated = (p: Point): p is Located => p.lat !== null && p.lon !== null;

export type Bounds = {
  west: number;
  south: number;
  east: number;
  north: number;
  /** The view's corners as [lon, lat] while the map is turned; the box above is then larger than the view. */
  quad?: [number, number][];
};

const wrap = (lon: number) => ((((lon + 180) % 360) + 360) % 360) - 180;

const mercatorY = (lat: number) => Math.log(Math.tan(Math.PI / 4 + (Math.max(-89.9, Math.min(89.9, lat)) * Math.PI) / 360));

/** Whether the point is inside the turned view's corners, on the flat map, in any world copy. */
function inQuad(a: Located, quad: [number, number][]): boolean {
  const ys = mercatorY(a.lat);
  // The corners can be any number of worlds from the point's stored longitude, after long pans.
  const mid = quad.reduce((sum, [x]) => sum + x, 0) / quad.length;
  const near = 360 * Math.round((mid - a.lon) / 360);
  return [near - 360, near, near + 360].some((world) => {
    const x = a.lon + world;
    let inside = false;
    for (let i = 0, j = quad.length - 1; i < quad.length; j = i++) {
      const [xi, yi] = [quad[i][0], mercatorY(quad[i][1])];
      const [xj, yj] = [quad[j][0], mercatorY(quad[j][1])];
      if (yi > ys !== yj > ys && x < ((xj - xi) * (ys - yi)) / (yj - yi) + xi) inside = !inside;
    }
    return inside;
  });
}

/**
 * Whether a point is in an unpitched view or a box. Point and view longitudes are both normalised to [-180, 180), so +180 and -180 are the same
 * meridian and a view across the antimeridian still matches.
 */
export function inBounds(a: Located, b: Bounds): boolean {
  if (b.quad) return inQuad(a, b.quad);
  if (a.lat < b.south || a.lat > b.north) return false;
  if (b.east - b.west >= 360) return true;
  const lon = wrap(a.lon);
  const west = wrap(b.west);
  const east = wrap(b.east);
  return west <= east ? lon >= west && lon <= east : lon >= west || lon <= east;
}

/**
 * The smallest box holding every point, as `[[west, south], [east, north]]`. Longitude runs round
 * the world, so the box is the world less its widest empty stretch: photos either side of the 180°
 * meridian get a narrow box whose `east` is past 180, which MapLibre takes. `list` is not empty.
 */
export function pointBounds(list: Located[]): [[number, number], [number, number]] {
  const lons = list.map((a) => (a.lon === 180 ? -180 : a.lon)).sort((x, y) => x - y);
  const lats = list.map((a) => a.lat);
  let west = lons[0];
  let east = lons[lons.length - 1];
  let widest = west + 360 - east;
  for (let i = 1; i < lons.length; i++) {
    const gap = lons[i] - lons[i - 1];
    // On a tie the box that stays clear of the meridian is kept.
    if (gap > widest) {
      widest = gap;
      west = lons[i];
      east = lons[i - 1] + 360;
    }
  }
  return [
    [west, lats.reduce((a, b) => Math.min(a, b))],
    [east, lats.reduce((a, b) => Math.max(a, b))],
  ];
}

/**
 * The rows for a list scope: "all" is every point, located or not and available or not; "view"
 * is the located points inside the current map bounds, and nothing until a map reports bounds
 * (there is no map at all when no photo has a location).
 */
export function listed(points: Point[], scope: 'all' | 'view', bounds: Bounds | null): Point[] {
  if (scope === 'all') return points;
  if (!bounds) return [];
  return points.filter((p) => isLocated(p) && inBounds(p, bounds));
}

/** The points to show on the map and in the list, with or without missing originals. */
export function withMissing(points: Point[], show: boolean): Point[] {
  return show ? points : points.filter((p) => !p.missing);
}

/** Nearest-rank percentile of frame intervals in milliseconds. */
export function percentile(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((x, y) => x - y);
  const rank = Math.ceil((p / 100) * sorted.length) - 1;
  return sorted[Math.min(sorted.length - 1, Math.max(0, rank))];
}
