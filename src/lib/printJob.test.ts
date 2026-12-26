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
  frameFor,
  uprightBounds,
  imageryChoice,
  landscapeFor,
  MARGINS,
  savedLines,
} from './printJob';
import { defaultItems, pageItems } from './pageItems';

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
  it('trims a view wider than the world equally, so the page keeps the map’s centre', () => {
    // The live map's centre is where the page's centre must be, or every marker jumps sideways.
    for (const [west, east] of [[-260, 300], [-300, 120], [100, 620]]) {
      const e = printExtent({ west, south: -60, east, north: 70 });
      expect(e.east - e.west).toBe(360);
      const off = (e.west + e.east) / 2 - (west + east) / 2;
      expect(off / 360).toBeCloseTo(Math.round(off / 360), 12);
      expect(e.west).toBeGreaterThanOrEqual(-180);
      expect(e.west).toBeLessThan(180);
    }
  });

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
  it('refuses a tilted camera, since the page is flat, and takes a turned one', () => {
    expect(printArea({ ...settled, bearing: 12 })).toEqual(settled.bounds);
    expect(printArea({ ...settled, pitch: 30 })).toMatch(/flat/);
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
      { title: '  Site walk ', subtitle: ' North lot ', paper: 'tabloid', landscape: false, margin: '13mm', items: defaultItems() },
      { west: -190, south: 1, east: -170, north: 2 },
      [pt(3, 1.5, 2.5), pt(9, -1, -2)],
      [layer(4, 'shown-4')],
    );
    expect(r).toEqual({
      title: 'Site walk',
      subtitle: 'North lot',
      paper: 'tabloid',
      landscape: false,
      margin: '13mm',
      extent: { west: 170, south: 1, east: 190, north: 2 },
      bearing: 0,
      photos: [
        { id: 3, lon: 1.5, lat: 2.5 },
        { id: 9, lon: -1, lat: -2 },
      ],
      drawings: [{ id: 4, display: 'shown-4' }],
      imagery: null,
      items: pageItems(defaultItems()),
    });
    // Nothing else about a photo (its label, camera or file) goes into the request.
    expect(JSON.stringify(r)).not.toContain('p3');
  });
  it('starts from a landscape letter page titled "Photo map"', () => {
    expect(defaultPrintSettings()).toEqual({ title: 'Photo map', subtitle: '', paper: 'letter', landscape: true, margin: '0.5in', items: defaultItems() });
  });
  it('offers the inch steps and their nearest whole millimetres', () => {
    expect(MARGINS.map((m) => m.label)).toEqual(['0.25 in', '0.5 in', '0.75 in', '1 in', '1.25 in', '6 mm', '13 mm', '19 mm', '25 mm', '32 mm']);
    expect(MARGINS.map((m) => m.value)).toEqual(['0.25in', '0.5in', '0.75in', '1in', '1.25in', '6mm', '13mm', '19mm', '25mm', '32mm']);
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
    checkPages: [],
  });
  it('says what the page holds', () => {
    expect(previewLine(preview(1, 0))).toBe('1 photo.');
    expect(previewLine(preview(0, 1))).toBe('0 photos, 1 drawing line or area.');
    expect(previewLine(preview(12, 30))).toBe('12 photos, 30 drawing lines and areas.');
  });
  it('says what saving did, and names a temporary copy left behind', () => {
    expect(savedLines({ fileName: 'a.pdf', bytes: 1, replaced: false, tempLeft: null })).toEqual({ text: 'Saved a.pdf.', left: null });
    const r = savedLines({ fileName: 'a.pdf', bytes: 1, replaced: true, tempLeft: '.a.pdf.tmp' });
    expect(r.text).toBe('Replaced a.pdf with the new file.');
    expect(r.left).toContain('.a.pdf.tmp');
  });
});

describe('checkPagesLine', () => {
  it("names the pages where Google's map may not have drawn, and nothing when there are none", () => {
    expect(checkPagesLine([])).toBeNull();
    expect(checkPagesLine([3])).toMatch(/part of page 3\. .*Check that page before saving/);
    expect(checkPagesLine([1, 2, 5])).toMatch(/pages 1, 2 and 5\. .*Check those pages/);
  });
});

describe('landscapeFor', () => {
  it('measures the shape as the page draws it, in Web Mercator', () => {
    // A square in degrees is taller than wide on the map away from the equator.
    expect(landscapeFor({ west: 0, south: 50, east: 1, north: 51 })).toBe(false);
    expect(landscapeFor({ west: 0, south: 50, east: 1.6, north: 51 })).toBe(true);
    // At the equator a degree is about as tall as it is wide.
    expect(landscapeFor({ west: 0, south: -0.5, east: 1.001, north: 0.5 })).toBe(true);
    expect(landscapeFor({ west: 0, south: -0.5, east: 0.999, north: 0.5 })).toBe(false);
    // The Paris view from the Mac run: a little taller than wide.
    expect(landscapeFor({ west: 2.3, south: 48.84, east: 2.36, north: 48.8825 })).toBe(false);
  });
});

describe('a turned view', () => {
  const view = { lng: -122.4, lat: 37.75, zoom: 12, width: 1000, height: 600 };
  it('is the north-up rectangle of the window’s own size and middle, and frames back to the same view', () => {
    const b = uprightBounds(view);
    expect(b.east - b.west).toBeCloseTo((1000 / (512 * 2 ** 12)) * 360, 12);
    expect((b.west + b.east) / 2).toBeCloseTo(view.lng, 12);
    const f = frameFor(b, view.width, view.height);
    expect(f.lng).toBeCloseTo(view.lng, 10);
    expect(f.lat).toBeCloseTo(view.lat, 10);
    expect(f.zoom).toBeCloseTo(view.zoom, 10);
  });
  it('can be published turned but not tilted', () => {
    const camera = { bearing: 40, pitch: 0, moving: false, bounds: uprightBounds(view) };
    expect(printArea(camera)).toEqual(camera.bounds);
    expect(printArea({ ...camera, pitch: 10 })).toContain('tilted');
  });
});
