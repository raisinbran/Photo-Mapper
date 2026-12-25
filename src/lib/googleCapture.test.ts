import { afterEach, describe, expect, it, vi } from 'vitest';
import { api, type GooglePagePlan, type PrintRequest } from './api';
import { captureGoogle, FRAME_CHANGED, needsCapture, OVERLAP, PAGES_AHEAD, planShots, type GoogleHost, type Shot } from './googleCapture';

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
    expect(needsCapture({ source: 'google-terrain', planPrints: false })).toBe(true);
    expect(needsCapture({ source: 'esri-hybrid', planPrints: false })).toBe(false);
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
  it('puts every page centre on a grid corner and still covers the whole area (review P229-PRIVACY-1)', () => {
    const offset = { x: -8, y: 12 };
    const align = { x: 28, y: 28 };
    for (const area of [town, { ...town, east: -73.8, south: 40.6, width: 3000, height: 2800 }]) {
      const shots = planShots(area, usable, offset, 1, 36, 19, align);
      const world = 512 * 2 ** shots[0].zoom;
      for (const s of shots) {
        // Page centre = map centre less `align`, in world pixels: a whole number of grid steps.
        const px = mercX(s.lng) * world - align.x;
        const py = mercY(s.lat) * world - align.y;
        expect(Math.abs(px / 128 - Math.round(px / 128))).toBeLessThan(1e-4);
        expect(Math.abs(py / 128 - Math.round(py / 128))).toBeLessThan(1e-4);
      }
      const inside = (x: number, y: number) =>
        shots.some(
          (s) =>
            Math.abs(mercX(s.lng) + offset.x / world - x) <= usable.width / world / 2 + 1e-12 &&
            Math.abs(mercY(s.lat) + offset.y / world - y) <= usable.height / world / 2 + 1e-12,
        );
      for (const [lng, lat] of [[area.west, area.north], [area.east, area.north], [area.west, area.south], [area.east, area.south]]) {
        expect(inside(mercX(lng), mercY(lat))).toBe(true);
      }
    }
  });
});

describe('captureGoogle', () => {
  const req = () => ({ title: 'T', imagery: { source: 'google', planPrints: false } }) as unknown as PrintRequest;
  const started = (pages: GooglePagePlan[]) => ({ session: 9, pages, usable: [12, 100, 924, 552] as [number, number, number, number] });
  /** A map 1000 by 700 CSS pixels at (10, 20) whose centre goes where each picture asks. */
  function host(loads = true) {
    const shown: Shot[] = [];
    const ahead: Shot[][] = [];
    const notes: (string | null)[] = [];
    const restore = vi.fn();
    let at: Shot = { lng: 0, lat: 0, zoom: 0 };
    let box = { x: 10, y: 20, width: 1000, height: 700 };
    const h: GoogleHost = {
      box: () => box,
      viewport: () => [1200, 800],
      dpr: () => 2,
      show: async (s, next) => {
        shown.push(s);
        ahead.push(next);
        at = s;
        return loads;
      },
      unproject: (x, y) => {
        const world = 512 * 2 ** at.zoom;
        return { lng: lngOf(mercX(at.lng) + (x - 500) / world), lat: latOf(mercY(at.lat) + (y - 350) / world) };
      },
      capturing: (n) => notes.push(n),
      keep: () => restore,
    };
    return { h, shown, ahead, notes, restore, resize: (w: number) => (box = { ...box, width: w }), pin: (lat: number) => (at = { ...at, lat }) };
  }

  it("takes each page's pictures in order for its capture, names that capture in the print, then puts everything back", async () => {
    plan.mockResolvedValue(started([town, { ...town, west: -73.89, east: -73.87 }]));
    capture.mockResolvedValue(true);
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

  it('says how many of all the pictures are taken, across pages', async () => {
    plan.mockResolvedValue(started([town, { ...town, west: -73.89, east: -73.87 }]));
    capture.mockResolvedValue(true);
    const { h, shown } = host();
    const heard: [number, number][] = [];
    await captureGoogle(h, { print: req() }, undefined, (done, total) => heard.push([done, total]));
    expect(heard).toEqual(Array.from({ length: shown.length + 1 }, (_, i) => [i, shown.length]));
  });

  it('looks at a view again while it is still drawing, before moving on', async () => {
    plan.mockResolvedValue(started([town]));
    capture.mockResolvedValueOnce(false).mockResolvedValueOnce(false).mockResolvedValue(true);
    const { h, shown } = host();
    await captureGoogle(h, { print: req() });
    expect(capture).toHaveBeenCalledTimes(shown.length + 2);
    const bounds = capture.mock.calls.map((c) => c[0].bounds);
    expect(bounds[1]).toEqual(bounds[0]);
    expect(bounds[2]).toEqual(bounds[0]);
    expect(bounds[3]).not.toEqual(bounds[0]);
  });

  it('names the next pictures to load ahead, across pages, up to the limit', async () => {
    plan.mockResolvedValue(started([town, { ...town, west: -73.89, east: -73.87 }]));
    capture.mockResolvedValue(true);
    const { h, shown, ahead } = host();
    await captureGoogle(h, { print: req() });
    expect(shown.length).toBeGreaterThan(PAGES_AHEAD);
    ahead.forEach((next, i) => expect(next).toEqual(shown.slice(i + 1, i + 1 + PAGES_AHEAD)));
  });

  it("captures Google's terrain map no deeper than its own last step", async () => {
    plan.mockResolvedValue(started([town]));
    capture.mockResolvedValue(true);
    const { h, shown } = host();
    const r = { title: 'T', imagery: { source: 'google-terrain', planPrints: false } } as unknown as PrintRequest;
    await captureGoogle(h, { print: r });
    expect(shown.length).toBeGreaterThan(0);
    expect(shown.every((s) => s.zoom <= 12)).toBe(true);
    // The same page over Google's satellite map goes deeper.
    const sat = host();
    await captureGoogle(sat.h, { print: req() });
    expect(Math.max(...sat.shown.map((s) => s.zoom))).toBeGreaterThan(12);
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
    capture.mockResolvedValue(true);
    const { h, resize } = host();
    const show = h.show;
    let n = 0;
    h.show = async (s, next) => {
      if (++n === 2) resize(1200);
      return show(s, next);
    };
    await expect(captureGoogle(h, { print: req() })).rejects.toBe(FRAME_CHANGED);
    expect(capture).toHaveBeenCalledTimes(1);
  });

  it('gives the resize, not the connection, when a resize keeps the page from loading', async () => {
    plan.mockResolvedValue(started([town]));
    const { h, resize } = host();
    h.show = async () => {
      resize(1200);
      return false;
    };
    await expect(captureGoogle(h, { print: req() })).rejects.toBe(FRAME_CHANGED);
  });

  it("stops when the map cannot be moved where a picture needs it (review G2)", async () => {
    plan.mockResolvedValue(started([town]));
    const { h, pin } = host();
    const show = h.show;
    // Like MapLibre near its latitude limit: the map stays short of the asked centre.
    h.show = async (s, next) => {
      const ok = await show(s, next);
      pin(s.lat - 0.01);
      return ok;
    };
    await expect(captureGoogle(h, { print: req() })).rejects.toMatch(/could not be moved over all of page 1/);
    expect(capture).not.toHaveBeenCalled();
  });
});
