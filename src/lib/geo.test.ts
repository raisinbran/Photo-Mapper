import { describe, expect, it } from 'vitest';
import { inBounds, isLocated, percentile, toFeatureCollection } from './geo';

const at = (lon: number, lat: number) => ({ id: 1, label: 'x', lon, lat, flagged: false, missing: false });

describe('isLocated', () => {
  it('needs both coordinates, and accepts zero', () => {
    expect(isLocated(at(0, 0))).toBe(true);
    expect(isLocated({ ...at(0, 0), lat: null, lon: null })).toBe(false);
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

describe('toFeatureCollection', () => {
  it('keeps ids and zero coordinates', () => {
    const fc = toFeatureCollection([at(0, 0)]);
    expect(fc.features[0].id).toBe(1);
    expect(fc.features[0].geometry.coordinates).toEqual([0, 0]);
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
