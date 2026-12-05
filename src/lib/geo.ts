import type { Anchor } from './api';

export type Bounds = { west: number; south: number; east: number; north: number };

export function toFeatureCollection(anchors: Anchor[]): GeoJSON.FeatureCollection<GeoJSON.Point> {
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

/** Longitudes are normalised first, so a view that crosses the antimeridian still matches. */
export function inBounds(a: Anchor, b: Bounds): boolean {
  if (a.lat < b.south || a.lat > b.north) return false;
  if (b.east - b.west >= 360) return true;
  const wrap = (lon: number) => ((((lon + 180) % 360) + 360) % 360) - 180;
  const west = wrap(b.west);
  const east = wrap(b.east);
  return west <= east ? a.lon >= west && a.lon <= east : a.lon >= west || a.lon <= east;
}

/** Nearest-rank percentile of frame intervals in milliseconds. */
export function percentile(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((x, y) => x - y);
  const rank = Math.ceil((p / 100) * sorted.length) - 1;
  return sorted[Math.min(sorted.length - 1, Math.max(0, rank))];
}
