import { describe, expect, it } from 'vitest';
import { coLocated, inBounds, isLocated, listed, withMissing, percentile } from './geo';

const at = (lon: number, lat: number) => ({ id: 1, label: 'x', lon, lat, flagged: false, missing: false, rev: null, camera: null, taken: null });

describe('isLocated', () => {
  it('needs both coordinates, and accepts zero', () => {
    expect(isLocated(at(0, 0))).toBe(true);
    expect(isLocated({ ...at(0, 0), lat: null, lon: null })).toBe(false);
  });
});

describe('listed', () => {
  // Located, located outside the view, no location (absent or invalid), and missing original.
  const points = [
    { ...at(0.5, 0.5), id: 1 },
    { ...at(50, 50), id: 2 },
    { ...at(0, 0), id: 3, lat: null, lon: null },
    { ...at(0.2, 0.2), id: 4, missing: true },
  ];
  const view = { west: 0, south: 0, east: 1, north: 1 };
  const ids = (ps: { id: number }[]) => ps.map((p) => p.id);

  it('lists every photo under All', () => {
    expect(ids(listed(points, 'all', view))).toEqual([1, 2, 3, 4]);
  });

  it('lists only located photos in view, including ones whose original is missing', () => {
    expect(ids(listed(points, 'view', view))).toEqual([1, 4]);
  });

  it('lists nothing in view until a map reports its bounds', () => {
    expect(listed(points, 'view', null)).toEqual([]);
  });

  it('lists nothing in view for a library where no photo has a location', () => {
    const unlocated = points.map((p) => ({ ...p, lat: null, lon: null }));
    expect(ids(listed(unlocated, 'all', null))).toEqual([1, 2, 3, 4]);
    expect(listed(unlocated, 'view', null)).toEqual([]);
    expect(listed(unlocated, 'view', view)).toEqual([]);
  });
});

describe('withMissing', () => {
  it('keeps or drops photos whose original is missing', () => {
    const ps = [at(0, 0), { ...at(1, 1), id: 2, missing: true }];
    expect(withMissing(ps, true)).toBe(ps);
    expect(withMissing(ps, false).map((p) => p.id)).toEqual([1]);
  });
});

describe('inBounds', () => {
  it('keeps the zero point and edges', () => {
    const b = { west: -1, south: -1, east: 1, north: 1 };
    expect(inBounds(at(0, 0), b)).toBe(true);
    expect(inBounds(at(1, 1), b)).toBe(true);
    expect(inBounds(at(1.01, 0), b)).toBe(false);
  });

  it('handles a view across the antimeridian', () => {
    const b = { west: 170, south: -10, east: 190, north: 10 };
    expect(inBounds(at(175, 0), b)).toBe(true);
    expect(inBounds(at(-175, 0), b)).toBe(true);
    expect(inBounds(at(0, 0), b)).toBe(false);
  });

  it('keeps anchors on the dateline in either representation', () => {
    const east = { west: 180, south: -10, east: 190, north: 10 };
    const west = { west: 170, south: -10, east: 180, north: 10 };
    const negative = { west: -190, south: -10, east: -180, north: 10 };
    for (const lon of [180, -180]) {
      expect(inBounds(at(lon, 0), east), `${lon} in 180..190`).toBe(true);
      expect(inBounds(at(lon, 0), west), `${lon} in 170..180`).toBe(true);
      expect(inBounds(at(lon, 0), negative), `${lon} in -190..-180`).toBe(true);
    }
    expect(inBounds(at(-179, 0), west)).toBe(false);
  });

  it('treats a view wider than the world as everything in latitude range', () => {
    expect(inBounds(at(120, 5), { west: -400, south: -10, east: 400, north: 10 })).toBe(true);
  });
});

describe('inBounds on a turned view', () => {
  // A square on its corner around 0,0.
  const view = { west: -10, south: -10, east: 10, north: 10, quad: [[0, 10], [10, 0], [0, -10], [-10, 0]] as [number, number][] };

  it('leaves out what is only inside the box around the view', () => {
    expect(inBounds(at(0, 0), view)).toBe(true);
    expect(inBounds(at(8, 8), view)).toBe(false);
  });

  it('finds a point in another world copy of the view, however far it was panned', () => {
    for (const shift of [180, 540, 900, -900]) {
      const over = { ...view, quad: view.quad.map(([x, y]) => [x + shift, y] as [number, number]) };
      expect(inBounds(at(-179, 0), over), `${shift}`).toBe(true);
    }
  });
});

describe('percentile', () => {
  it('uses nearest rank', () => {
    const v = Array.from({ length: 100 }, (_, i) => i + 1);
    expect(percentile(v, 95)).toBe(95);
    expect(percentile(v, 50)).toBe(50);
    expect(percentile([], 95)).toBe(0);
  });
});

describe('coLocated', () => {
  const pts = [
    { ...at(10, 20), id: 1 },
    { ...at(10, 20), id: 2 },
    { ...at(10, 20.0001), id: 3 },
    { ...at(180, 5), id: 4 },
    { ...at(-180, 5), id: 5 },
  ];
  it('returns every point at the same coordinates, in order', () => {
    expect(coLocated(pts, 10, 20).map((p) => p.id)).toEqual([1, 2]);
  });
  it('does not merge merely nearby points', () => {
    expect(coLocated(pts, 10, 20.0001).map((p) => p.id)).toEqual([3]);
  });
  it('treats +180 and -180 as one place', () => {
    expect(coLocated(pts, 180, 5).map((p) => p.id)).toEqual([4, 5]);
  });
  it('finds nothing at an empty spot', () => {
    expect(coLocated(pts, 0, 0)).toEqual([]);
  });
});

