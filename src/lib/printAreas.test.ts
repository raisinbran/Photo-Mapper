import { describe, expect, it } from 'vitest';
import type { PrintArea, PrintSet } from './api';
import {
  boxBetween,
  buildPublishRequest,
  extentOf,
  moved,
  newAreaName,
  newAreaPage,
  atScale,
  scaleOf,
  DEFAULT_PAGE,
  shapedExtent,
  shapeOf,
  newSetName,
  newSetProject,
  scopeFrom,
  scopeValue,
  startScope,
  visibleSets,
  pageName,
  publishBlocked,
  rectOf,
  resized,
  scaleLabel,
  SCALES,
  withChanges,
  type Projector,
  halfTurn,
  resizedTurned,
} from './printAreas';

const area = (id: number, over: Partial<PrintArea> = {}): PrintArea => ({
  id,
  setId: 1,
  name: `Area ${id}`,
  extent: { west: 0, south: 0, east: 1, north: 1 },
  paper: 'letter',
  landscape: true,
  margin: '0.5in',
  scale: null,
  bearing: 0,
  included: true,
  revision: id * 10,
  ...over,
});
const set = (areas: PrintArea[]): PrintSet => ({ id: 1, name: 'Site', project: null, view: null, areas });

/** A flat map: 100 pixels a degree, x from longitude 0, y from latitude 0 downwards, centred at `c`. */
const flat = (c = 0): Projector => ({
  project: (lon, lat) => ({ x: lon * 100, y: -lat * 100 }),
  unproject: (x, y) => ({ lon: x / 100, lat: -y / 100 }),
  centerLon: () => c,
});

describe('print area names', () => {
  it('numbers new areas and sets past any name already used, ignoring letter case', () => {
    expect(newAreaName([])).toBe('Area 1');
    expect(newAreaName([{ name: 'Area 1' }])).toBe('Area 2');
    expect(newAreaName([{ name: 'north' }, { name: 'AREA 3' }])).toBe('Area 4');
    expect(newSetName([{ name: 'sheet set 1' }])).toBe('Sheet set 2');
  });

  it('labels every scale the library offers the way its sheets print it', () => {
    expect(SCALES.map((s) => s.value).sort((a, b) => a - b)).toEqual([240, 480, 500, 600, 1000, 1200]);
    expect(scaleLabel(240)).toBe('1" = 20\' (1:240)');
    expect(scaleLabel(1000)).toBe('1:1,000');
    expect(scaleLabel(null)).toBe('Fit to page');
  });
});

describe('editing areas', () => {
  it('sends back every setting, with only the changed ones different', () => {
    const a = area(3, { scale: 480, included: false });
    expect(withChanges(a, { paper: 'a3' })).toEqual({
      name: 'Area 3',
      extent: a.extent,
      paper: 'a3',
      landscape: true,
      margin: '0.5in',
      scale: 480,
      bearing: 0,
      included: false,
    });
  });

  it('moves one area up or down, and does nothing past either end', () => {
    expect(moved([1, 2, 3], 0, 1)).toEqual([2, 1, 3]);
    expect(moved([1, 2, 3], 2, -1)).toEqual([1, 3, 2]);
    expect(moved([1, 2, 3], 0, -1)).toBeNull();
    expect(moved([1, 2, 3], 2, 1)).toBeNull();
  });

  it('keeps a dragged corner from crossing the opposite one', () => {
    const r = { x: 10, y: 10, w: 100, h: 50 };
    expect(resized(r, 'se', 20, 10)).toEqual({ x: 10, y: 10, w: 120, h: 60 });
    expect(resized(r, 'nw', 20, 10)).toEqual({ x: 30, y: 20, w: 80, h: 40 });
    expect(resized(r, 'nw', 500, 500)).toEqual({ x: 102, y: 52, w: 8, h: 8 });
    expect(resized(r, 'ne', -500, 0).w).toBe(8);
    expect(boxBetween({ x: 50, y: 5 }, { x: 10, y: 40 })).toEqual({ x: 10, y: 5, w: 40, h: 35 });
  });
});

describe('frames on screen', () => {
  it('turns an area into a box on screen and back', () => {
    const e = { west: 1, south: 2, east: 3, north: 5 };
    const r = rectOf(e, flat());
    expect(r).toEqual({ x: 100, y: -500, w: 200, h: 300 });
    expect(extentOf(r, flat())).toEqual(e);
  });

  it('draws the copy of an area nearest the view, so one across the date line shows where it is', () => {
    const e = { west: 170, south: 0, east: 190, north: 1 };
    expect(rectOf(e, flat(-178)).x).toBe(-19000);
    expect(rectOf(e, flat(180)).x).toBe(17000);
  });

  it('keeps a box inside the latitude limit and never more than once around the world', () => {
    const e = extentOf({ x: -30000, y: -9000, w: 70000, h: 18000 }, flat());
    expect(e.west).toBe(-300);
    expect(e.east).toBe(60);
    expect(e.north).toBeLessThan(85.06);
    expect(e.south).toBeGreaterThan(-85.06);
  });

  it('puts the east edge east of the west one when the map wraps longitudes', () => {
    const wrapping: Projector = { ...flat(), unproject: (x, y) => ({ lon: x > 0 ? -170 : 170, lat: -y / 100 }) };
    const e = extentOf({ x: -10, y: 0, w: 20, h: 10 }, wrapping);
    expect(e.west).toBe(170);
    expect(e.east).toBe(190);
  });
});

describe('publishing a set', () => {
  it('says why a set cannot be published', () => {
    expect(publishBlocked(null)).toContain('Choose or make');
    expect(publishBlocked(set([area(1, { included: false })]))).toContain('at least one');
    expect(publishBlocked(set(Array.from({ length: 51 }, (_, i) => area(i + 1))))).toContain('at most 50');
    expect(publishBlocked(set([area(1)]))).toBeNull();
  });

  it('asks for the included areas in sheet order at the revisions shown', () => {
    const s = set([area(4), area(2, { included: false }), area(9)]);
    const r = buildPublishRequest(s, '  Site plan ', null, [{ id: 1, lon: 0, lat: 0 }], []);
    expect(r).toEqual({
      setId: 1,
      title: 'Site plan',
      keyPage: null,
      areas: [
        { id: 4, revision: 40 },
        { id: 9, revision: 90 },
      ],
      photos: [{ id: 1, lon: 0, lat: 0 }],
      drawings: [],
      imagery: null,
    });
    const esri = { source: 'esri' };
    expect(buildPublishRequest(s, '', null, [], [], esri).imagery).toEqual(esri);
  });

  it('names each page of the file, the key page first when there is one', () => {
    const areas = [area(1, { name: 'North' }), area(2, { name: 'South' })];
    expect(pageName(0, areas, true)).toBe('Key page');
    expect(pageName(2, areas, true)).toBe('Sheet 2: South');
    expect(pageName(0, areas, false)).toBe('Sheet 1: North');
    expect(pageName(5, areas, false)).toBe('Page 6');
  });
});

describe('newAreaPage', () => {
  const tall = { west: 2.3, south: 48.84, east: 2.36, north: 48.8825 };
  const wide = { west: 2.3, south: 48.84, east: 2.4, north: 48.86 };
  it('starts a fitted area in its own orientation, keeping the paper', () => {
    const next = { paper: 'a3' as const, landscape: true, margin: '19mm' as const, scale: null };
    expect(newAreaPage(next, tall)).toEqual({ ...next, landscape: false });
    expect(newAreaPage({ ...next, landscape: false }, wide)).toEqual({ ...next, landscape: true });
  });
  it('keeps the orientation chosen last for a fixed-scale area, whose box is made in its page’s shape', () => {
    const next = { paper: 'letter' as const, landscape: false, margin: '1in' as const, scale: 240 };
    expect(newAreaPage(next, wide)).toEqual(next);
  });
});

describe('a turned box', () => {
  it('is resized along its own sides with the opposite corner held', () => {
    // A quarter turn: the box's own right is screen down, and its own down is screen left.
    const r = { x: 0, y: 0, w: 100, h: 40 };
    const out = resizedTurned(r, 'se', -10, 20, 90);
    expect([out.w, out.h]).toEqual([120, 50]);
    // The own north-west corner shows at the middle turned: (cx + h/2, cy - w/2).
    const corner = (b: typeof r) => [b.x + b.w / 2 + b.h / 2, b.y + b.h / 2 - b.w / 2];
    corner(out).forEach((v, i) => expect(v).toBeCloseTo(corner(r)[i], 9));
  });
  it('keeps turns within half a turn', () => {
    expect([halfTurn(270), halfTurn(-180), halfTurn(180), halfTurn(15)]).toEqual([-90, 180, 180, 15]);
  });
});

describe('page-shaped areas', () => {
  const page = { ...DEFAULT_PAGE };
  const shape = (e: { west: number; south: number; east: number; north: number }) => {
    const y = (lat: number) => Math.asinh(Math.tan((lat * Math.PI) / 180));
    return (((e.east - e.west) * Math.PI) / 180) / (y(e.north) - y(e.south));
  };
  const view = { west: 10, south: 40, east: 10.02, north: 40.01 };

  it('takes the largest box inside a view, or keeps the ground area through a change of page', () => {
    const inner = shapedExtent(view, shapeOf(page), 'inside');
    expect(shape(inner)).toBeCloseTo(shapeOf(page), 9);
    expect(inner.west).toBeGreaterThanOrEqual(view.west);
    expect(inner.south).toBeGreaterThanOrEqual(view.south - 1e-9);
    const tall = shapedExtent(inner, shapeOf({ ...page, landscape: false }), 'area');
    expect(shape(tall)).toBeCloseTo(shapeOf({ ...page, landscape: false }), 9);
    // Turning back gives the box it started as.
    const back = shapedExtent(tall, shapeOf(page), 'area');
    expect(back.west).toBeCloseTo(inner.west, 7);
    expect(back.north).toBeCloseTo(inner.north, 7);
    expect(shapedExtent(inner, shapeOf(page), 'area')).toBe(inner);
  });
});

describe('resized, holding a shape', () => {
  const box = { x: 100, y: 100, w: 200, h: 100 };

  it('keeps the opposite corner for a corner, and the opposite edge, centred, for an edge', () => {
    expect(resized(box, 'se', 100, 0, 8, 2)).toEqual({ x: 100, y: 100, w: 300, h: 150 });
    expect(resized(box, 'nw', -100, 0, 8, 2)).toEqual({ x: 0, y: 50, w: 300, h: 150 });
    expect(resized(box, 'e', 100, 40, 8, 2)).toEqual({ x: 100, y: 75, w: 300, h: 150 });
    expect(resized(box, 'n', 40, -50, 8, 2)).toEqual({ x: 50, y: 50, w: 300, h: 150 });
    // Inwards as well, one way only.
    expect(resized(box, 'w', 100, 0, 8, 2)).toEqual({ x: 200, y: 125, w: 100, h: 50 });
    expect(resized(box, 's', 0, -50, 8, 2)).toEqual({ x: 150, y: 100, w: 100, h: 50 });
  });
});

describe('a typed scale', () => {
  const e = { west: 10, south: 40, east: 10.02, north: 40.01 };

  it('sizes the area in its page’s shape about its middle, and reads back', () => {
    const at = atScale(e, DEFAULT_PAGE, 480);
    expect(scaleOf(at, DEFAULT_PAGE)).toBeCloseTo(480, 6);
    expect((at.west + at.east) / 2).toBeCloseTo(10.01, 9);
    const mid = (x: { south: number; north: number }) => Math.asinh(Math.tan((x.south * Math.PI) / 180)) + Math.asinh(Math.tan((x.north * Math.PI) / 180));
    expect(mid(at)).toBeCloseTo(mid(e), 12);
    // 10 inches of map window at 1 inch to 40 feet: 400 feet across.
    const metres = ((at.east - at.west) * Math.PI) / 180 * 6_378_137 * Math.cos((40.005 * Math.PI) / 180);
    expect(metres / 0.3048).toBeCloseTo(400, -1);
  });
});

describe('the sheet set picker', () => {
  const sets = [
    { id: 1, name: 'Final', project: 4 },
    { id: 2, name: 'Final', project: 5 },
    { id: 3, name: 'Draft', project: null },
  ];
  it('lists a scope and keeps the chosen set', () => {
    expect(visibleSets(sets, 'all', '', 1).map((s) => s.id)).toEqual([1, 2, 3]);
    expect(visibleSets(sets, 5, '', null).map((s) => s.id)).toEqual([2]);
    expect(visibleSets(sets, 'none', '', null).map((s) => s.id)).toEqual([3]);
    expect(visibleSets(sets, 5, '', 3).map((s) => s.id)).toEqual([2, 3]);
  });
  it('searches by part of a name, ignoring letter case', () => {
    expect(visibleSets(sets, 'all', ' FIN ', null).map((s) => s.id)).toEqual([1, 2]);
    expect(visibleSets(sets, 'all', 'zzz', 2).map((s) => s.id)).toEqual([2]);
  });
  it('starts on the filter project and puts a new set there', () => {
    expect(startScope(4)).toBe(4);
    expect(startScope('none')).toBe('none');
    expect(startScope(null)).toBe('all');
    expect(scopeFrom(scopeValue(7))).toBe(7);
    expect(scopeFrom('none')).toBe('none');
    expect(newSetProject(5, null)).toBe(5);
    expect(newSetProject('all', 4)).toBe(4);
    expect(newSetProject('none', 4)).toBeNull();
    expect(newSetProject('all', 'none')).toBeNull();
  });
});
