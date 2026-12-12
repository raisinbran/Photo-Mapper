import { describe, expect, it } from 'vitest';
import type { Point, PrintPreview } from './api';
import { toLines, type MapDrawing } from './drawings';
import {
  buildPrintRequest,
  defaultPrintSettings,
  previewLine,
  printBlocked,
  printExtent,
  PRINT_MARGIN_PT,
  savedLines,
} from './printJob';

const pt = (id: number, lon: number, lat: number): Point & { lon: number; lat: number } => ({
  id,
  label: `p${id}`,
  lon,
  lat,
  flagged: false,
  missing: false,
  rev: 'r',
  camera: null,
  taken: null,
});
const layer = (id: number, display: string): MapDrawing => ({
  id,
  key: `k${id}`,
  display,
  opacity: 0.5,
  lines: toLines([], new Set()),
});

describe('printExtent', () => {
  it('keeps an ordinary view as it is', () => {
    expect(printExtent({ west: -122.5, south: 37.7, east: -122.3, north: 37.8 })).toEqual({
      west: -122.5,
      south: 37.7,
      east: -122.3,
      north: 37.8,
    });
  });
  it('keeps a view across the antimeridian continuous, starting within one world', () => {
    expect(printExtent({ west: 170, south: -20, east: 190, north: -10 })).toEqual({ west: 170, south: -20, east: 190, north: -10 });
    expect(printExtent({ west: -190, south: -20, east: -170, north: -10 })).toEqual({ west: 170, south: -20, east: 190, north: -10 });
    const far = printExtent({ west: 530, south: 0, east: 550, north: 1 });
    expect(far.west).toBe(170);
    expect(far.east).toBe(190);
  });
  it('asks for at most one world and stays between the poles', () => {
    const e = printExtent({ west: -400, south: -95, east: 400, north: 95 });
    expect(e.east - e.west).toBe(360);
    expect(e.west).toBeGreaterThanOrEqual(-180);
    expect(e.west).toBeLessThan(180);
    expect([e.south, e.north]).toEqual([-90, 90]);
  });
});

describe('printBlocked', () => {
  const b = { west: 0, south: 0, east: 1, north: 1 };
  it('refuses the fixture points and a missing map', () => {
    expect(printBlocked(true, b)).toMatch(/fixture/);
    expect(printBlocked(false, null)).toMatch(/Nothing/);
    expect(printBlocked(false, b)).toBeNull();
  });
});

describe('buildPrintRequest', () => {
  it('sends ids and shown positions only, with each drawing as the map drew it', () => {
    const r = buildPrintRequest(
      { title: '  Site walk ', subtitle: ' North lot ', paper: 'tabloid', landscape: false },
      { west: -190, south: 1, east: -170, north: 2 },
      [pt(3, 1.5, 2.5), pt(9, -1, -2)],
      [layer(4, 'shown-4')],
    );
    expect(r).toEqual({
      title: 'Site walk',
      subtitle: 'North lot',
      paper: 'tabloid',
      landscape: false,
      marginPt: PRINT_MARGIN_PT,
      extent: { west: 170, south: 1, east: 190, north: 2 },
      photos: [
        { id: 3, lon: 1.5, lat: 2.5 },
        { id: 9, lon: -1, lat: -2 },
      ],
      drawings: [{ id: 4, display: 'shown-4' }],
    });
    // Nothing else about a photo (its label, camera or file) goes into the request.
    expect(JSON.stringify(r)).not.toContain('p3');
  });
  it('starts from a landscape letter page titled "Photo map"', () => {
    expect(defaultPrintSettings()).toEqual({ title: 'Photo map', subtitle: '', paper: 'letter', landscape: true });
  });
});

describe('print text', () => {
  const preview = (photos: number, paths: number): PrintPreview => ({
    token: 1,
    svg: '<svg/>',
    widthPt: 792,
    heightPt: 612,
    summary: { photos, paths, mapBox: [0, 0, 1, 1], scaleBarM: 100 },
    suggestedName: 'Photo map.pdf',
    bytes: 2048,
  });
  it('says what the page holds', () => {
    expect(previewLine(preview(1, 0))).toBe('The page shows 1 photo.');
    expect(previewLine(preview(0, 1))).toBe('The page shows 0 photos and 1 drawing line or area.');
    expect(previewLine(preview(12, 30))).toBe('The page shows 12 photos and 30 drawing lines and areas.');
  });
  it('says what saving did, and names a temporary copy left behind', () => {
    expect(savedLines({ fileName: 'a.pdf', bytes: 1, replaced: false, tempLeft: null })).toEqual({ text: 'Saved a.pdf.', left: null });
    const r = savedLines({ fileName: 'a.pdf', bytes: 1, replaced: true, tempLeft: '.a.pdf.tmp' });
    expect(r.text).toBe('Replaced a.pdf with the new page.');
    expect(r.left).toContain('.a.pdf.tmp');
  });
});
