import { afterEach, describe, expect, it, vi } from 'vitest';
import { api, type GooglePagePlan, type PrintRequest } from './api';
import { CAPTURE_MARGIN, CREDIT_HEIGHT, captureGoogle, needsCapture, planShots, type GoogleHost, type Shot } from './googleCapture';

vi.mock('./api', () => ({ api: { planGooglePrint: vi.fn(), captureGoogleView: vi.fn() } }));

const plan = vi.mocked(api.planGooglePrint);
const capture = vi.mocked(api.captureGoogleView);
afterEach(() => vi.clearAllMocks());

const mercX = (lng: number) => (lng + 180) / 360;
const mercY = (lat: number) => {
  const r = (lat * Math.PI) / 180;
  return (1 - Math.log(Math.tan(Math.PI / 4 + r / 2)) / Math.PI) / 2;
};
const town: GooglePagePlan = { west: -73.91, south: 40.69, east: -73.89, north: 40.71, width: 1400, height: 1300 };

describe('needsCapture', () => {
  it("is true only for Google's embedded maps", () => {
    expect(needsCapture({ source: 'google', planPrints: false })).toBe(true);
    expect(needsCapture({ source: 'google-map', planPrints: false })).toBe(true);
    expect(needsCapture({ source: 'usgs', planPrints: false })).toBe(false);
    expect(needsCapture(null)).toBe(false);
  });
});

describe('planShots', () => {
  const usable = { width: 800, height: 500 };
  it("picks the zoom whose detail matches the page and covers the whole area", () => {
    const shots = planShots(town, usable, { x: 0, y: 0 }, 1, 36);
    const z = shots[0].zoom;
    // Detail: the page's 1,400 pixels across fit within the area at this zoom, not the one before.
    const across = (zoom: number) => 512 * 2 ** zoom * (mercX(town.east) - mercX(town.west));
    expect(across(z)).toBeGreaterThanOrEqual(1400);
    expect(across(z - 1)).toBeLessThan(1400);
    // Coverage: every corner of the area is inside some picture's usable part.
    const world = 512 * 2 ** z;
    const inside = (x: number, y: number) =>
      shots.some((s) => Math.abs(mercX(s.lng) - x) <= usable.width / world / 2 + 1e-12 && Math.abs(mercY(s.lat) - y) <= usable.height / world / 2 + 1e-12);
    for (const [lng, lat] of [[town.west, town.north], [town.east, town.north], [town.west, town.south], [town.east, town.south]]) {
      expect(inside(mercX(lng), mercY(lat))).toBe(true);
    }
  });
  it('steps out to stay within the picture budget, and never past Google\'s last zoom', () => {
    const many = planShots(town, { width: 300, height: 200 }, { x: 0, y: 0 }, 2, 4);
    expect(many.length).toBeLessThanOrEqual(4);
    const tiny = planShots({ ...town, width: 4000, height: 4000, east: -73.9099, south: 40.7099 }, usable, { x: 0, y: 0 }, 1, 36, 19);
    expect(tiny[0].zoom).toBe(19);
  });
  it('moves the map so the usable part, not the map centre, sits over each cell', () => {
    const plain = planShots(town, usable, { x: 0, y: 0 }, 1, 36);
    const shifted = planShots(town, usable, { x: 20, y: 30 }, 1, 36);
    const world = 512 * 2 ** plain[0].zoom;
    expect(mercX(plain[0].lng) - mercX(shifted[0].lng)).toBeCloseTo(20 / world, 12);
    expect(mercY(plain[0].lat) - mercY(shifted[0].lat)).toBeCloseTo(30 / world, 10);
  });
});

describe('captureGoogle', () => {
  const req = { title: 'T', imagery: { source: 'google', planPrints: false } } as unknown as PrintRequest;
  function host(loads = true) {
    const shown: Shot[] = [];
    const notes: (string | null)[] = [];
    const restore = vi.fn();
    const h: GoogleHost = {
      box: () => ({ x: 10, y: 20, width: 1000, height: 700 }),
      viewport: () => [1200, 800],
      dpr: () => 2,
      show: async (s) => {
        shown.push(s);
        return loads;
      },
      unproject: (x, y) => ({ lng: -74 + x / 10000, lat: 41 - y / 10000 }),
      capturing: (n) => notes.push(n),
      keep: () => restore,
    };
    return { h, shown, notes, restore };
  }

  it('takes each page\'s pictures in order, with the credit line from the first, then puts everything back', async () => {
    plan.mockResolvedValue([town, { ...town, west: -73.89, east: -73.87 }]);
    capture.mockResolvedValue(undefined);
    const { h, shown, notes, restore } = host();
    await captureGoogle(h, { print: req });
    expect(plan).toHaveBeenCalledWith({ print: req });
    expect(capture).toHaveBeenCalledTimes(shown.length);
    const calls = capture.mock.calls.map((c) => c[0]);
    expect(calls[0].page).toBe(0);
    expect(calls.at(-1)!.page).toBe(1);
    const firstOfPage1 = calls.findIndex((c) => c.page === 1);
    expect(calls.filter((c) => c.credit !== null).map((c) => c.page)).toEqual([0, 1]);
    expect(calls[firstOfPage1].credit).toEqual([10, 20 + 700 - CREDIT_HEIGHT, 1000, CREDIT_HEIGHT]);
    const m = CAPTURE_MARGIN;
    expect(calls[0].rect).toEqual([10 + m.left, 20 + m.top, 1000 - m.left - m.right, 700 - m.top - m.bottom]);
    expect(calls[0].viewport).toEqual([1200, 800]);
    expect(calls[0].bounds.west).toBeCloseTo(-74 + m.left / 10000);
    expect(calls[0].bounds.south).toBeCloseTo(41 - (700 - m.bottom) / 10000);
    expect(notes.at(-1)).toBeNull();
    expect(notes[0]).toMatch(/page 1 of 2/);
    expect(restore).toHaveBeenCalledOnce();
  });

  it('stops with a message when Google\'s map does not load, and still puts the window back', async () => {
    plan.mockResolvedValue([town]);
    const { h, notes, restore } = host(false);
    await expect(captureGoogle(h, { print: req })).rejects.toMatch(/did not finish loading/);
    expect(capture).not.toHaveBeenCalled();
    expect(notes.at(-1)).toBeNull();
    expect(restore).toHaveBeenCalledOnce();
  });

  it('refuses a map too small to capture from, before starting', async () => {
    const { h } = host();
    h.box = () => ({ x: 0, y: 0, width: 300, height: 200 });
    await expect(captureGoogle(h, { print: req })).rejects.toMatch(/too small/);
    expect(plan).not.toHaveBeenCalled();
  });
});
