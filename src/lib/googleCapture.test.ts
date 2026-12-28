import { afterEach, describe, expect, it, vi } from 'vitest';
import { api, type GooglePagePlan, type PrintRequest } from './api';
import { EMBED_TOP_CUT, leftCut } from './embedCover';
import { captureGoogle, DRAFT_SHOTS, DRAFT_SPARE, needsCapture, OVERLAP, PAGES_AHEAD, PAUSED, planShots, STOPPED, viewBounds, withSpare, type GoogleHost, type Shot } from './googleCapture';

vi.mock('./api', () => ({ api: { planGooglePrint: vi.fn(), showGoogleView: vi.fn(), captureGoogleView: vi.fn(), endGooglePrint: vi.fn() } }));

const plan = vi.mocked(api.planGooglePrint);
const capture = vi.mocked(api.captureGoogleView);
const show = vi.mocked(api.showGoogleView);
const end = vi.mocked(api.endGooglePrint);
afterEach(() => vi.resetAllMocks());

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
  // A one-page map zoomed out to photos on three continents, in a window wider than a small world.
  it('never plans a picture wider than the world, and still covers a whole-world page', () => {
    const page = { west: -180, east: 180, north: 80, south: -60, width: 2100, height: 1500 };
    for (const [vw, vh] of [[800, 560], [1280, 800], [1920, 1040], [2560, 1440]]) {
      const part: [number, number, number, number] = [52, 52, vw - 108, vh - 160];
      for (const budget of [1, 4, 36]) {
        const shots = planShots(page, { width: part[2], height: part[3] }, { x: -2, y: -28 }, 1, budget, 19, { x: 28, y: 28 });
        const spans = shots.map((shot) => {
          const { bounds, off } = viewBounds('google', shot, [vw, vh], part);
          expect(off).toBe(false);
          expect(bounds.east - bounds.west).toBeLessThanOrEqual(360);
          // Native code paints the copy of a picture nearest the page.
          const [a, b] = [mercX(bounds.west), mercX(bounds.east)];
          const shift = Math.round(0.5 - (a + b) / 2);
          return { x0: a + shift, x1: b + shift, y0: mercY(bounds.north), y1: mercY(bounds.south) };
        });
        for (let x = 0; x <= 1; x += 0.01) {
          for (let y = mercY(80); y <= mercY(-60); y += 0.01) {
            expect(spans.some((r) => x >= r.x0 - 1e-9 && x <= r.x1 + 1e-9 && y >= r.y0 - 1e-9 && y <= r.y1 + 1e-9)).toBe(true);
          }
        }
      }
    }
  });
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

describe('viewBounds', () => {
  const usable: [number, number, number, number] = [12, 100, 924, 552];
  const shot = planShots(town, { width: 924, height: 552 }, { x: -26, y: 26 }, 2, 36, 19, { x: 28, y: 28 })[0];
  it('gives the area under the usable part of a view centred where the shot asks', () => {
    const { bounds, off } = viewBounds('google', shot, [1000, 700], usable);
    expect(off).toBe(false);
    const world = 512 * 2 ** shot.zoom;
    expect((mercX(bounds.west) - mercX(shot.lng)) * world).toBeCloseTo(12 - 500, 0);
    expect((mercX(bounds.east) - mercX(bounds.west)) * world).toBeCloseTo(924, 6);
    expect((mercY(bounds.south) - mercY(shot.lat)) * world).toBeCloseTo(652 - 350, 0);
  });
  it('keeps west in range and lets east pass the 180° meridian, for every planned shot', () => {
    const area = { ...town, west: 179.99, east: 180.01 };
    const shots = planShots(area, { width: 924, height: 552 }, { x: -26, y: 26 }, 1, 36, 19, { x: 28, y: 28 });
    const all = shots.map((s) => viewBounds('google', s, [1000, 700], usable));
    expect(all.some((v) => v.off)).toBe(false);
    expect(all.every((v) => v.bounds.west >= -180 && v.bounds.west < 180 && v.bounds.east > v.bounds.west)).toBe(true);
    expect(all.some((v) => v.bounds.east > 180)).toBe(true);
  });
  it("says when Google's page cannot be put where the shot asks (review G2)", () => {
    expect(viewBounds('google', { lng: 0, lat: 85.04, zoom: 12 }, [1000, 700], usable).off).toBe(true);
  });
});

describe('withSpare', () => {
  it('grows a page on every side at the same detail, and stops at the ends of the map', () => {
    const more = withSpare(town, 0.1);
    expect((town.west - more.west) / (town.east - town.west)).toBeCloseTo(0.1, 6);
    expect((more.east - town.east) / (town.east - town.west)).toBeCloseTo(0.1, 6);
    expect(more.width).toBe(Math.round(town.width * 1.2));
    expect(more.height).toBe(Math.round(town.height * 1.2));
    const world = withSpare({ west: -180, east: 180, south: -85, north: 85, width: 2000, height: 2000 }, 0.1);
    expect([world.west, world.east]).toEqual([-180, 180]);
    expect(world.north).toBeCloseTo(85.0511, 3);
    expect(world.south).toBeCloseTo(-85.0511, 3);
  });
});

describe('captureGoogle', () => {
  const req = () => ({ title: 'T', imagery: { source: 'google', planPrints: false } }) as unknown as PrintRequest;
  const started = (pages: GooglePagePlan[]) => ({ session: 9, pages, usable: [12, 100, 924, 552] as [number, number, number, number] });
  /** An app window 1000 by 700 CSS pixels whose view loads every page, unless told otherwise. */
  function host() {
    const notes: (string | null)[] = [];
    let stopped = false;
    const h: GoogleHost = {
      viewport: () => [1000, 700],
      dpr: () => 2,
      capturing: (n) => notes.push(n),
      stopped: () => stopped,
    };
    return { h, notes, stop: () => (stopped = true) };
  }
  const shown = () => show.mock.calls.map((c) => c[0].shots[0] as Shot);

  it("takes each page's pictures in order for its capture, names that capture in the print, then closes the view", async () => {
    plan.mockResolvedValue(started([town, { ...town, west: -73.89, east: -73.87 }]));
    show.mockResolvedValue('ready');
    capture.mockResolvedValue(true);
    const { h, notes } = host();
    const r = req();
    await captureGoogle(h, { print: r });
    const frame = { map: [0, 0, 1000, 700], viewport: [1000, 700] };
    expect(plan).toHaveBeenCalledWith({ print: r, frame, preview: false });
    expect(capture).toHaveBeenCalledTimes(shown().length);
    const calls = capture.mock.calls.map((c) => c[0]);
    expect(calls.every((c) => c.session === 9)).toBe(true);
    expect(calls[0].page).toBe(0);
    expect(calls.at(-1)!.page).toBe(1);
    expect(calls[0].frame).toEqual(frame);
    // The place sent is that of the usable part native code keeps.
    expect(calls[0].bounds).toEqual(viewBounds('google', shown()[0], [1000, 700], [12, 100, 924, 552]).bounds);
    expect(r.imagery!.capture).toBe(9);
    expect(notes.at(-1)).toBeNull();
    expect(notes[0]).toMatch(/page 1 of 2/);
    expect(end).toHaveBeenCalledOnce();
  });

  it('says how many of all the pictures are taken, across pages', async () => {
    plan.mockResolvedValue(started([town, { ...town, west: -73.89, east: -73.87 }]));
    show.mockResolvedValue('ready');
    capture.mockResolvedValue(true);
    const heard: [number, number][] = [];
    await captureGoogle(host().h, { print: req() }, undefined, (done, total) => heard.push([done, total]));
    const all = capture.mock.calls.length;
    expect(all).toBeGreaterThan(2);
    expect(heard).toEqual(Array.from({ length: all + 1 }, (_, i) => [i, all]));
  });

  it('takes a little more map than the page for the preview, and exactly the page to save', async () => {
    plan.mockResolvedValue(started([town]));
    show.mockResolvedValue('ready');
    capture.mockResolvedValue(true);
    const areaOf = () => capture.mock.calls.map((c) => c[0].bounds);
    const margins = () => {
      const [w, h] = [town.east - town.west, town.north - town.south];
      const b = areaOf();
      return [
        (town.west - Math.min(...b.map((v) => v.west))) / w,
        (Math.max(...b.map((v) => v.east)) - town.east) / w,
        (town.south - Math.min(...b.map((v) => v.south))) / h,
        (Math.max(...b.map((v) => v.north)) - town.north) / h,
      ];
    };
    await captureGoogle(host().h, { print: req() }, true);
    expect(plan).toHaveBeenLastCalledWith(expect.objectContaining({ preview: true }));
    expect(capture.mock.calls.length).toBeLessThanOrEqual(DRAFT_SHOTS);
    for (const m of margins()) expect(m).toBeGreaterThan(DRAFT_SPARE * 0.99);
    capture.mockClear();
    show.mockClear();
    await captureGoogle(host().h, { print: req() });
    const align = { x: leftCut(1000) / 2, y: EMBED_TOP_CUT / 2 };
    const exact = planShots(town, { width: 924, height: 552 }, { x: -26, y: 26 }, 2, 36, 19, align);
    expect(shown()).toEqual(exact);
  });

  it('gives up the extra map rather than fail where the map ends', async () => {
    const north = { west: 10, east: 16, south: 82, north: 84.9, width: 1500, height: 1200 };
    plan.mockResolvedValue(started([north]));
    show.mockResolvedValue('ready');
    capture.mockResolvedValue(true);
    const alone = captureGoogle(host().h, { print: req() }).then(() => true, () => false);
    const saves = await alone;
    const previews = await captureGoogle(host().h, { print: req() }, true).then(() => true, () => false);
    expect(previews).toBe(saves);
  });

  it('looks at a view again while it is still drawing, before moving on', async () => {
    plan.mockResolvedValue(started([town]));
    show.mockResolvedValue('ready');
    capture.mockResolvedValueOnce(false).mockResolvedValueOnce(false).mockResolvedValue(true);
    await captureGoogle(host().h, { print: req() });
    // Each new look first makes sure the view still shows the picture.
    expect(capture).toHaveBeenCalledTimes(show.mock.calls.length);
    const bounds = capture.mock.calls.map((c) => c[0].bounds);
    expect(bounds[1]).toEqual(bounds[0]);
    expect(bounds[2]).toEqual(bounds[0]);
    expect(bounds[3]).not.toEqual(bounds[0]);
  });

  it('waits, saying so, while the app is covered or minimized', async () => {
    plan.mockResolvedValue(started([town]));
    show.mockResolvedValueOnce('hidden').mockResolvedValueOnce('hidden').mockResolvedValue('ready');
    capture.mockResolvedValue(true);
    const { h, notes } = host();
    await captureGoogle(h, { print: req() });
    // Once paused, the note stays until the view is seen again.
    const first = notes.indexOf(PAUSED);
    const last = notes.lastIndexOf(PAUSED);
    expect(first).toBeGreaterThan(-1);
    expect(notes.slice(first, last + 1).every((n) => n === PAUSED)).toBe(true);
    expect(notes[last + 1]).toMatch(/picture 1 of/);
    expect(show.mock.calls[2][0]).toEqual(show.mock.calls[0][0]);
    expect(capture).toHaveBeenCalledTimes(show.mock.calls.length - 2);
  });

  it('names the next pictures to load ahead, across pages, up to the limit', async () => {
    plan.mockResolvedValue(started([town, { ...town, west: -73.89, east: -73.87 }]));
    show.mockResolvedValue('ready');
    capture.mockResolvedValue(true);
    await captureGoogle(host().h, { print: req() });
    const all = shown();
    expect(all.length).toBeGreaterThan(PAGES_AHEAD);
    show.mock.calls.forEach((c, i) => expect(c[0].shots).toEqual(all.slice(i, i + 1 + PAGES_AHEAD)));
  });

  it("captures Google's terrain map no deeper than its own last step", async () => {
    plan.mockResolvedValue(started([town]));
    show.mockResolvedValue('ready');
    capture.mockResolvedValue(true);
    const r = { title: 'T', imagery: { source: 'google-terrain', planPrints: false } } as unknown as PrintRequest;
    await captureGoogle(host().h, { print: r });
    expect(shown().length).toBeGreaterThan(0);
    expect(shown().every((s) => s.zoom <= 12)).toBe(true);
    // The same page over Google's satellite map goes deeper.
    show.mockClear();
    await captureGoogle(host().h, { print: req() });
    expect(Math.max(...shown().map((s) => s.zoom))).toBeGreaterThan(12);
  });

  it("stops with a message when Google's map does not load, and still closes the view", async () => {
    plan.mockResolvedValue(started([town]));
    show.mockResolvedValue('waiting');
    const { h, notes } = host();
    const r = req();
    await expect(captureGoogle(h, { print: r })).rejects.toMatch(/did not finish loading/);
    expect(capture).not.toHaveBeenCalled();
    expect(r.imagery!.capture).toBeUndefined();
    expect(notes.at(-1)).toBeNull();
    expect(end).toHaveBeenCalledOnce();
  });

  it('stops at the next picture once nobody wants them', async () => {
    plan.mockResolvedValue(started([town]));
    show.mockResolvedValue('ready');
    const { h, stop } = host();
    capture.mockImplementation(async () => {
      stop();
      return true;
    });
    await expect(captureGoogle(h, { print: req() })).rejects.toBe(STOPPED);
    expect(capture).toHaveBeenCalledOnce();
    expect(end).toHaveBeenCalledOnce();
  });

  it('runs one capture at a time, and a failed one does not block the next', async () => {
    plan.mockResolvedValue(started([town]));
    show.mockResolvedValueOnce('waiting').mockResolvedValue('ready');
    capture.mockResolvedValue(true);
    const first = captureGoogle(host().h, { print: req() });
    const second = captureGoogle(host().h, { print: req() });
    await expect(first).rejects.toMatch(/did not finish loading/);
    await second;
    expect(plan).toHaveBeenCalledTimes(2);
    expect(plan.mock.invocationCallOrder[1]).toBeGreaterThan(end.mock.invocationCallOrder[0]);
  });
});
