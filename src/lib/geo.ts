import type { Point } from './api';

/** A point that can be drawn on the map. */
export type Located = Point & { lon: number; lat: number };

export const isLocated = (p: Point): p is Located => p.lat !== null && p.lon !== null;

export type Bounds = { west: number; south: number; east: number; north: number };

export function toFeatureCollection(anchors: Located[]): GeoJSON.FeatureCollection<GeoJSON.Point> {
  return {
    type: 'FeatureCollection',
    features: anchors.map((a) => ({
      type: 'Feature',
      id: a.id,
      properties: { id: a.id },
      geometry: { type: 'Point', coordinates: [a.lon, a.lat] },
    })),
  };
}

const wrap = (lon: number) => ((((lon + 180) % 360) + 360) % 360) - 180;

/**
 * Bounding-box membership for a north-up, unpitched camera (MapView locks rotation and pitch).
 * Point and view longitudes are both normalised to [-180, 180), so +180 and -180 are the same
 * meridian and a view across the antimeridian still matches.
 */
export function inBounds(a: Located, b: Bounds): boolean {
  if (a.lat < b.south || a.lat > b.north) return false;
  if (b.east - b.west >= 360) return true;
  const lon = wrap(a.lon);
  const west = wrap(b.west);
  const east = wrap(b.east);
  return west <= east ? lon >= west && lon <= east : lon >= west || lon <= east;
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

/**
 * Every located point at exactly the same coordinates as (lon, lat), in the order given. The
 * map draws these on top of one another, so this is how all of them stay reachable. Coordinates
 * are never altered; +180 and -180 are the same meridian.
 */
export function coLocated(points: Located[], lon: number, lat: number): Located[] {
  const w = wrap(lon);
  return points.filter((p) => p.lat === lat && wrap(p.lon) === w);
}

/**
 * Ids of photos that share their exact location with another photo (same latitude, same meridian
 * once wrapped), found in one pass. Such a stack has no single photo to picture.
 */
export function stackedIds(points: Located[]): Set<number> {
  const groups = new Map<string, number[]>();
  for (const p of points) {
    const key = `${wrap(p.lon)}|${p.lat}`;
    const g = groups.get(key);
    if (g) g.push(p.id);
    else groups.set(key, [p.id]);
  }
  const out = new Set<number>();
  for (const g of groups.values()) if (g.length > 1) for (const id of g) out.add(id);
  return out;
}

/** True when every coordinate pair is identical, so the group can never split by zooming. */
export function shareOneSpot(coords: number[][]): boolean {
  return coords.length > 0 && coords.every((c) => c[0] === coords[0][0] && c[1] === coords[0][1]);
}
