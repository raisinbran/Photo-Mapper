import { describe, expect, it } from 'vitest';
import type { DrawingFeature, DrawingInfo } from './api';
import { fitSummary, hiddenLayers, parseControl, plottable, toLines } from './drawings';

const feat = (layer: string, pts: [number, number][], closed = false): DrawingFeature => ({
  layer,
  points: pts,
  closed,
});

describe('toLines', () => {
  it('drops hidden layers, short features and non-places, and closes rings', () => {
    const out = toLines(
      [
        feat('A', [[1, 2], [3, 4]]),
        feat('HIDE', [[1, 2], [3, 4]]),
        feat('A', [[1, 2]]),
        feat('A', [[1, 2], [NaN, 4]]),
        feat('A', [[1, 95], [3, 4]]),
        feat('B', [[0, 0], [1, 0], [1, 1]], true),
      ],
      new Set(['HIDE']),
    );
    expect(out.features.map((f) => f.properties.layer)).toEqual(['A', 'B']);
    // Hidden layers are a choice, not a loss; the three unusable features are reported.
    expect(out.dropped).toBe(3);
    expect(out.features[1].geometry.coordinates).toEqual([[0, 0], [1, 0], [1, 1], [0, 0]]);
  });

  it('draws a line across the antimeridian the short way, in both directions', () => {
    const east = toLines([feat('A', [[179.9, 0], [-179.9, 0], [-179.8, 1]])], new Set());
    expect(east.features[0].geometry.coordinates).toEqual([[179.9, 0], [180.1, 0], [180.2, 1]]);
    const west = toLines([feat('A', [[-179.9, 0], [179.9, 0]])], new Set());
    expect(west.features[0].geometry.coordinates).toEqual([[-179.9, 0], [-180.1, 0]]);
    expect(east.dropped).toBe(0);
  });

  it('does not alter its input', () => {
    const ring = feat('B', [[0, 0], [1, 0], [1, 1]], true);
    toLines([ring], new Set());
    expect(ring.points).toHaveLength(3);
  });
});

describe('drawing lists', () => {
  const base = {
    id: 1,
    layers: [
      { name: 'ROAD', visible: true },
      { name: 'OLD', visible: false },
    ],
    visible: true,
    registration: null,
  } as unknown as DrawingInfo;

  it('lists hidden layers', () => {
    expect([...hiddenLayers(base)]).toEqual(['OLD']);
  });

  it('plots only registered, switched-on drawings', () => {
    const reg = { ...base, id: 2, registration: {} } as unknown as DrawingInfo;
    const off = { ...reg, id: 3, visible: false };
    expect(plottable([base, reg, off]).map((d) => d.id)).toEqual([2]);
  });
});

describe('parseControl', () => {
  const t = { x: '1200.5', y: '-30', lon: '-73.9', lat: '40.7' };

  it('reads valid text', () => {
    expect(parseControl(t)).toEqual({
      ok: true,
      control: { drawing: [1200.5, -30], lon: -73.9, lat: 40.7 },
    });
  });

  it('accepts zero and exponent forms but not junk', () => {
    expect(parseControl({ ...t, x: '0', lat: '0' }).ok).toBe(true);
    expect(parseControl({ ...t, x: '1e3' }).ok).toBe(true);
    for (const bad of ['', ' ', 'abc', '1,5', '40.7N', 'NaN', 'Infinity', '0x10']) {
      expect(parseControl({ ...t, x: bad }).ok, bad).toBe(false);
      expect(parseControl({ ...t, lat: bad }).ok, bad).toBe(false);
    }
  });

  it('names a swapped latitude and longitude', () => {
    const r = parseControl({ ...t, lon: '40.7', lat: '-73.9' });
    expect(r.ok).toBe(true); // both in range: cannot tell, so accepted
    const swapped = parseControl({ ...t, lon: '40.7', lat: '120' });
    expect(swapped).toEqual({ ok: false, reason: expect.stringContaining('swapped') });
    expect(parseControl({ ...t, lat: '95', lon: '200' })).toEqual({
      ok: false,
      reason: 'Latitude must be between -90 and 90.',
    });
    expect(parseControl({ ...t, lon: '181' }).ok).toBe(false);
  });
});

describe('fitSummary', () => {
  it('says two controls are unchecked, flags large misses and never claims accuracy', () => {
    expect(fitSummary({ maxM: 0, redundant: 0 }).level).toBe('unchecked');
    expect(fitSummary({ maxM: 0.2, redundant: 1 })).toEqual({
      level: 'good',
      text: 'Largest control miss 0.20 m.',
    });
    const bad = fitSummary({ maxM: 11.04, redundant: 2 });
    expect(bad.level).toBe('check');
    expect(bad.text).toContain('11.0 m');
    expect(bad.text).not.toMatch(/accura|survey/i);
  });
});
