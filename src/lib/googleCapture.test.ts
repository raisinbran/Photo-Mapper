import { afterEach, describe, expect, it, vi } from 'vitest';
import { api, type GooglePagePlan, type PrintRequest } from './api';
import { captureGoogle, FRAME_CHANGED, needsCapture, OVERLAP, planShots, POLES, SHIFT_LIMIT, type GoogleHost, type Shot } from './googleCapture';
import { embedView } from './online';

vi.mock('./api', () => ({ api: { planGooglePrint: vi.fn(), captureGoogleView: vi.fn() } }));

const plan = vi.mocked(api.planGooglePrint);
const capture = vi.mocked(api.captureGoogleView);
afterEach(() => vi.clearAllMocks());

const mercX = (lng: number) => (lng + 180) / 360;
const mercY = (lat: number) => {
  const r = (lat * Math.PI) / 180;
  return (1 - Math.log(Math.tan(Math.PI / 4 + r / 2)) / Math.PI) / 2;
};
const lngOf = (x: number) => x * 360 - 180;
const latOf = (y: number) => (Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180) / Math.PI;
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
  it('overlaps neighbouring pictures so no gap is left between them', () => {
    const shots = planShots(town, { width: 300, height: 200 }, { x: 0, y: 0 }, 1, 36);
    const world = 512 * 2 ** shots[0].zoom;
    const xs = [...new Set(shots.map((s) => mercX(s.lng)))].sort((a, b) => a - b);
    expect(xs.length).toBeGreaterThan(1);
    // Neighbours are a usable width less the overlap apart, so their parts share OVERLAP pixels.
    expect((xs[1] - xs[0]) * world).toBeCloseTo(300 - OVERLAP, 6);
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
  const req = () => ({ title: 'T', imagery: { source: 'google', planPrints: false } }) as unknown as PrintRequest;
  const started = (pages: GooglePagePlan[]) => ({ session: 9, pages, usable: [12, 100, 924, 552] as [number, number, number, number] });
  /** A map 1000 by 700 CSS pixels at (10, 20) whose centre goes where each picture asks. */
  function host(loads = true) {
    const shown: Shot[] = [];
    const notes: (string | null)[] = [];
    const restore = vi.fn();
    let at: Shot = { lng: 0, lat: 0, zoom: 0 };
    let box = { x: 10, y: 20, width: 1000, height: 700 };
    const h: GoogleHost = {
      box: () => box,
      viewport: () => [1200, 800],
      dpr: () => 2,
      show: async (s) => {
        shown.push(s);
        at = s;
        // Google's page is asked for the map's centre, as the map asks for it.
        const page = embedView('google', s.lat, s.lng, s.zoom);
        return loads ? { lng: page.lng, lat: page.lat } : null;
      },
      unproject: (x, y) => {
        const world = 512 * 2 ** at.zoom;
        return { lng: lngOf(mercX(at.lng) + (x - 500) / world), lat: latOf(mercY(at.lat) + (y - 350) / world) };
      },
      capturing: (n) => notes.push(n),
      keep: () => restore,
    };
    return { h, shown, notes, restore, resize: (w: number) => (box = { ...box, width: w }), pin: (lat: number) => (at = { ...at, lat }) };
  }

  it("takes each page's pictures in order for its capture, names that capture in the print, then puts everything back", async () => {
    plan.mockResolvedValue(started([town, { ...town, west: -73.89, east: -73.87 }]));
    capture.mockResolvedValue(undefined);
    const { h, shown, notes, restore } = host();
    const r = req();
    await captureGoogle(h, { print: r });
    const frame = { map: [10, 20, 1000, 700], viewport: [1200, 800] };
    expect(plan).toHaveBeenCalledWith({ print: r, frame });
    expect(capture).toHaveBeenCalledTimes(shown.length);
    const calls = capture.mock.calls.map((c) => c[0]);
    expect(calls.every((c) => c.session === 9)).toBe(true);
    expect(calls[0].page).toBe(0);
    expect(calls.at(-1)!.page).toBe(1);
    expect(calls[0].frame).toEqual(frame);
    // The place sent is that of the usable part native code keeps.
    const world = 512 * 2 ** shown[0].zoom;
    expect(mercX(calls[0].bounds.west)).toBeCloseTo(mercX(shown[0].lng) + (12 - 500) / world, 12);
    expect(mercY(calls[0].bounds.south)).toBeCloseTo(mercY(shown[0].lat) + (652 - 350) / world, 12);
    expect(r.imagery!.capture).toBe(9);
    expect(notes.at(-1)).toBeNull();
    expect(notes[0]).toMatch(/page 1 of 2/);
    expect(restore).toHaveBeenCalledOnce();
  });

  it("stops with a message when Google's map does not load, and still puts the window back", async () => {
    plan.mockResolvedValue(started([town]));
    const { h, notes, restore } = host(false);
    const r = req();
    await expect(captureGoogle(h, { print: r })).rejects.toMatch(/did not finish loading/);
    expect(capture).not.toHaveBeenCalled();
    expect(r.imagery!.capture).toBeUndefined();
    expect(notes.at(-1)).toBeNull();
    expect(restore).toHaveBeenCalledOnce();
  });

  it('stops when the window changes size during the capture (review G2)', async () => {
    plan.mockResolvedValue(started([town]));
    capture.mockResolvedValue(undefined);
    const { h, resize } = host();
    const show = h.show;
    let n = 0;
    h.show = async (s) => {
      if (++n === 2) resize(1200);
      return show(s);
    };
    await expect(captureGoogle(h, { print: req() })).rejects.toBe(FRAME_CHANGED);
    expect(capture).toHaveBeenCalledTimes(1);
  });

  it("stops when the map cannot be moved where a picture needs it (review G2)", async () => {
    plan.mockResolvedValue(started([town]));
    const { h, pin } = host();
    const show = h.show;
    // Like MapLibre near its latitude limit: the map stays short of the asked centre.
    h.show = async (s) => {
      const ok = await show(s);
      pin(s.lat - 0.01);
      return ok;
    };
    await expect(captureGoogle(h, { print: req() })).rejects.toMatch(/could not be moved over all of page 1/);
    expect(capture).not.toHaveBeenCalled();
  });

  it("refuses a page nearer the poles than Google's map is centred, before moving the map (review G6)", async () => {
    for (const north of [85.04, -84.9]) {
      const polar: GooglePagePlan = north > 0
        ? { west: 10, south: 84.98, east: 10.05, north, width: 600, height: 600 }
        : { west: 10, south: -85.04, east: 10.05, north, width: 600, height: 600 };
      plan.mockResolvedValue(started([polar]));
      const { h, shown } = host();
      await expect(captureGoogle(h, { print: req() })).rejects.toBe(POLES);
      expect(shown.length).toBe(0);
      expect(capture).not.toHaveBeenCalled();
    }
  });

  it("places pictures by the map when Google's page is centred a few pixels off by rounding, and refuses a wider shift (review G6)", async () => {
    // Near 85° at Google's deepest zoom, six decimals of latitude are worth a few pixels.
    const high: GooglePagePlan = { west: 10, south: 84.9995, east: 10.0005, north: 84.99995, width: 900, height: 900 };
    plan.mockResolvedValue(started([high]));
    capture.mockResolvedValue(undefined);
    const { h, shown } = host();
    await captureGoogle(h, { print: req() });
    expect(shown[0].zoom).toBe(19);
    const world = 512 * 2 ** 19;
    const rounded = embedView('google', shown[0].lat, shown[0].lng, 19);
    const off = Math.abs(mercY(rounded.lat) - mercY(shown[0].lat)) * world;
    expect(off).toBeGreaterThan(0.5);
    expect(off).toBeLessThanOrEqual(SHIFT_LIMIT);
    // The map shifts Google's page to line up, so the place sent is the map's own.
    const call = capture.mock.calls[0][0];
    expect(mercY(call.bounds.north)).toBeCloseTo(mercY(shown[0].lat) + (100 - 350) / world, 12);

    vi.clearAllMocks();
    plan.mockResolvedValue(started([town]));
    const far = host();
    const show = far.h.show;
    far.h.show = async (s) => {
      const page = await show(s);
      const z = 512 * 2 ** s.zoom;
      return page && { ...page, lat: latOf(mercY(page.lat) + (SHIFT_LIMIT + 2) / z) };
    };
    await expect(captureGoogle(far.h, { print: req() })).rejects.toBe(POLES);
    expect(capture).not.toHaveBeenCalled();
  });
});
