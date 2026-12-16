import { describe, expect, it } from 'vitest';
import type { Point, PrintPreview } from './api';
import { toLines, type MapDrawing } from './drawings';
import {
  buildPrintRequest,
  canSavePreview,
  checkPagesLine,
  defaultPrintSettings,
  previewLine,
  printArea,
  printBlocked,
  printExtent,
  imageryChoice,
  printNotes,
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
  it('refuses the fixture points and a missing map', () => {
    expect(printBlocked(true, true)).toMatch(/fixture/);
    expect(printBlocked(false, false)).toMatch(/Nothing/);
    expect(printBlocked(false, true)).toBeNull();
  });
});

describe('printArea', () => {
  const view = { west: -122.5, south: 37.7, east: -122.3, north: 37.8 };
  const settled = { moving: false, bearing: 0, pitch: 0, bounds: view };
  it('uses the camera of a loaded map that has stopped', () => {
    expect(printArea(settled)).toEqual(view);
  });
  it('refuses a camera still moving, such as a fly-to to a photo that has not finished', () => {
    // The map's last reported view is the one it is leaving; printing it would not match the screen.
    expect(printArea({ ...settled, moving: true, bounds: { ...view, west: 10, east: 11 } })).toMatch(/still moving/);
  });
  it('refuses a map that has not loaded, such as one just replaced', () => {
    expect(printArea(null)).toMatch(/still loading/);
  });
  it('refuses a turned or tilted camera, since the page is north-up and flat', () => {
    expect(printArea({ ...settled, bearing: 12 })).toMatch(/north-up/);
    expect(printArea({ ...settled, pitch: 30 })).toMatch(/north-up/);
  });
});

describe('printNotes', () => {
  it('says before the page is made what it leaves out and how it differs from the map', () => {
    const on = printNotes(true).join(' ');
    expect(on).toMatch(/on white/);
    expect(on).toMatch(/Each photo is its own dot/);
    expect(on).toMatch(/whatever their opacity/);
    expect(on).toMatch(/half-inch margins/);
    expect(printNotes(false).join(' ')).not.toMatch(/online/);
    expect(printNotes(false).join(' ')).toMatch(/no background map/);
    const usgs = { source: 'usgs', label: 'Aerial photos (US)', maptiler: false, google: false };
    expect(printNotes(true, usgs, true)[0]).toMatch(/over the map shown now, Aerial photos \(US\), with its credit/);
    expect(printNotes(true, usgs, false)[0]).toMatch(/on white, without the map/);
    const google = { source: 'google', label: 'Google satellite', maptiler: false, google: true };
    expect(printNotes(true, google, true)[0]).toMatch(/captured from this window with Google's credit/);
    expect(printNotes(true, google, true)[0]).toMatch(/non-commercial or personal use/);
  });
});

describe('imageryChoice', () => {
  const usgs = { source: 'usgs', label: 'Aerial photos (US)', maptiler: false, google: false };
  const maptiler = { source: 'maptiler', label: 'MapTiler satellite (your key)', maptiler: true, google: false };
  it('asks for the shown map only while the person keeps it ticked', () => {
    expect(imageryChoice(usgs, true, true)).toEqual({ source: 'usgs', planPrints: false });
    expect(imageryChoice(usgs, false, true)).toBeNull();
    expect(imageryChoice(null, true, true)).toBeNull();
  });
  it("sends the person's word on their MapTiler plan only for MapTiler", () => {
    expect(imageryChoice(maptiler, true, true)).toEqual({ source: 'maptiler', planPrints: true });
    expect(imageryChoice(maptiler, true, false)).toEqual({ source: 'maptiler', planPrints: false });
  });
});

describe('canSavePreview', () => {
  it('offers Save only once the preview image has been shown', () => {
    expect(canSavePreview('loading')).toBe(false);
    expect(canSavePreview('failed')).toBe(false);
    expect(canSavePreview('shown')).toBe(true);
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
      imagery: null,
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
    pages: 1,
    checkMap: false,
  checkPages: [],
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

describe('checkPagesLine', () => {
  it("names the pages where Google's map may not have drawn, and nothing when there are none", () => {
    expect(checkPagesLine({ checkMap: false, checkPages: [] })).toBeNull();
    // #186 G1: every print over Google's map asks for a look at the preview.
    expect(checkPagesLine({ checkMap: true, checkPages: [] })).toMatch(/^This map imagery was copied from Google's map.*before saving\.$/);
    expect(checkPagesLine({ checkMap: true, checkPages: [3] })).toMatch(/blank in part of page 3:/);
    expect(checkPagesLine({ checkMap: true, checkPages: [1, 2, 5] })).toMatch(/pages 1, 2 and 5:/);
  });
});
