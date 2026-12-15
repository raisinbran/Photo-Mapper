import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PictureTimingOutcome } from './pictureBench';
import { startPictureTiming, type CameraMap, type MoveTag, type TimingEnv } from './pictureTiming';

type Cam = { x: number };
type Ev = Partial<MoveTag> & { originalEvent?: unknown };
type Fn = (e: Ev) => void;

/**
 * A fake map that moves the way MapLibre 6.21's scheduler does: an animated move starts on the
 * next frame and ends after its duration, a new move interrupts it (its `moveend`, with its own
 * event data, before the new `movestart`), and `jumpTo` moves at once.
 */
class FakeMap implements CameraMap<Cam> {
  listeners = new Map<string, Set<Fn>>();
  cam: Cam = { x: 0 };
  jumps: Cam[] = [];
  /** Set false to make every animated move hang without ending. */
  ends = true;
  private active: { data?: Ev; timer: ReturnType<typeof setTimeout> } | null = null;

  on(type: string, fn: Fn) {
    if (!this.listeners.has(type)) this.listeners.set(type, new Set());
    this.listeners.get(type)!.add(fn);
  }
  off(type: string, fn: Fn) {
    this.listeners.get(type)?.delete(fn);
  }
  count(): number {
    return [...this.listeners.values()].reduce((n, s) => n + s.size, 0);
  }
  fire(type: string, data: Ev = {}) {
    for (const fn of [...(this.listeners.get(type) ?? [])]) fn({ ...data });
  }
  private interrupt() {
    if (!this.active) return;
    clearTimeout(this.active.timer);
    const { data } = this.active;
    this.active = null;
    this.fire('moveend', data);
  }
  easeTo(o: Cam & { duration: number }, data?: Ev) {
    this.animate(o, o.duration, data);
  }
  /** An animated move with no test tag, as the list's flyTo or the area control make. */
  flyTo(o: Cam) {
    this.animate(o, 600);
  }
  private animate(o: Cam, duration: number, data?: Ev) {
    this.interrupt();
    const target = o.x;
    const entry = {
      data,
      timer: setTimeout(() => {
        this.fire('movestart', data);
        entry.timer = setTimeout(() => {
          this.cam = { x: target };
          if (!this.ends) return;
          this.active = null;
          this.fire('moveend', data);
          setTimeout(() => this.fire('idle'), 20);
        }, duration);
      }, 16),
    };
    this.active = entry;
  }
  jumpTo(o: Cam) {
    this.interrupt();
    this.cam = { x: o.x };
    this.jumps.push({ x: o.x });
    this.fire('movestart');
    this.fire('moveend');
  }
  isMoving() {
    return this.active !== null;
  }
  loaded() {
    return true;
  }
}

/** The map's own stop handler, registered before the test, records the stop and restores pictures. */
function rig(overrides: Partial<TimingEnv<Cam>> = {}) {
  const map = new FakeMap();
  let lastStopAt = 0;
  let readyAfter = -1;
  map.on('moveend', () => {
    lastStopAt = Date.now();
    // Pictures decode 30 ms after the stop.
    readyAfter = Date.now() + 30;
  });
  map.on('movestart', () => (readyAfter = -1));
  const base = map.count();
  let live = true;
  let hidden = false;
  let frames = true;
  const input = new Set<() => void>();
  const env: TimingEnv<Cam> = {
    map,
    home: { x: 0 },
    places: [{ x: 1 }, { x: 2 }, { x: 3 }, { x: 0 }],
    now: () => Date.now(),
    lastStopAt: () => lastStopAt,
    pictures: () => {
      const ready = readyAfter >= 0 && Date.now() >= readyAfter ? 3 : 0;
      return { chosen: readyAfter >= 0 ? 3 : 0, ready, missing: 0 };
    },
    reads: () => 0,
    hidden: () => hidden,
    hoverOpen: () => false,
    onInput: (fn) => {
      input.add(fn);
      return () => input.delete(fn);
    },
    live: () => live,
    requestFrame: (fn) => {
      if (!frames) return () => {};
      const t = setTimeout(fn, 16);
      return () => clearTimeout(t);
    },
    setTimer: (fn, ms) => {
      const t = setTimeout(fn, ms);
      return () => clearTimeout(t);
    },
    ...overrides,
  };
  return {
    map,
    env,
    base,
    input,
    hide: () => (hidden = true),
    close: () => (live = false),
    stopFrames: () => (frames = false),
  };
}

/** Moves the fake clock on until the run has settled. */
async function finish(done: Promise<PictureTimingOutcome>): Promise<PictureTimingOutcome> {
  let out: PictureTimingOutcome | null = null;
  void done.then((o) => (out = o));
  for (let i = 0; i < 2000 && !out; i++) await vi.advanceTimersByTimeAsync(25);
  if (!out) throw new Error('The run did not settle.');
  return out;
}

/** Moves the clock on until the test's `n`th move is under way. */
async function untilMove(map: FakeMap, n: number) {
  let seen = 0;
  const count = (e: Ev) => {
    if (e.pictureMove) seen = Math.max(seen, e.pictureMove);
  };
  map.on('movestart', count);
  for (let i = 0; i < 2000 && seen < n; i++) await vi.advanceTimersByTimeAsync(5);
  map.off('movestart', count);
}

describe('startPictureTiming on a map', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(1_000_000);
  });
  afterEach(() => vi.useRealTimers());

  it('times every stop from the map’s own stop record to a later frame, then puts the camera back', async () => {
    const r = rig();
    const out = await finish(startPictureTiming(r.env).done);
    expect(out).toMatchObject({ ok: true, stops: 12, timedOut: 0 });
    if (!out.ok) return;
    expect(out.fromMemory.stops).toBe(12);
    // Pictures decode 30 ms after the stop; a frame comes every 16 ms, so the first frame after it.
    expect(out.fromMemory.p95Ms).toBeGreaterThanOrEqual(30);
    expect(out.fromMemory.p95Ms).toBeLessThan(50);
    expect(r.map.jumps).toEqual([{ x: 0 }]);
    expect(r.map.count()).toBe(r.base);
    expect(r.input.size).toBe(0);
  });

  it('stops before a list or area move, and leaves the camera where the person sent it', async () => {
    const r = rig();
    const timing = startPictureTiming(r.env);
    await untilMove(r.map, 2);
    // What MapView.flyTo and frameBox do: stop the run, then move the camera.
    timing.run.stop('You moved the map while the test was running.', true);
    r.map.flyTo({ x: 42 });
    const out = await finish(timing.done);
    expect(out).toEqual({ ok: false, reason: 'You moved the map while the test was running.', byPerson: true });
    await vi.advanceTimersByTimeAsync(1000);
    expect(r.map.cam).toEqual({ x: 42 });
    expect(r.map.jumps).toEqual([]);
    expect(r.map.count()).toBe(r.base);
  });

  it('stops on a camera move it did not make, even one that interrupts its own move', async () => {
    const r = rig();
    const timing = startPictureTiming(r.env);
    await untilMove(r.map, 3);
    // No guard ran: the interrupted move's own moveend comes first, then the stranger's start.
    r.map.flyTo({ x: 9 });
    const out = await finish(timing.done);
    expect(out).toMatchObject({ ok: false, byPerson: true });
    await vi.advanceTimersByTimeAsync(1000);
    expect(r.map.cam).toEqual({ x: 9 });
    expect(r.map.jumps).toEqual([]);
  });

  it('stops on an instant jump between its moves and does not jump back over it', async () => {
    const r = rig();
    const timing = startPictureTiming(r.env);
    await untilMove(r.map, 2);
    // Let that move end, then jump while the test is looking at the stop.
    const ended = new Promise<void>((res) => r.map.on('moveend', () => res()));
    await vi.advanceTimersByTimeAsync(500);
    await ended;
    r.map.jumpTo({ x: 7 });
    const out = await finish(timing.done);
    expect(out).toMatchObject({ ok: false, byPerson: true });
    expect(r.map.jumps).toEqual([{ x: 7 }]);
  });

  it('fails a move that never reports its own end, without inventing a stop', async () => {
    const r = rig();
    r.map.ends = false;
    const out = await finish(startPictureTiming(r.env).done);
    expect(out).toEqual({ ok: false, reason: 'The test could not finish one of its moves.', byPerson: false });
    expect(r.map.count()).toBe(r.base);
  });

  it('stops with no result when the map draws no frames, though its pictures are ready', async () => {
    const r = rig();
    r.stopFrames();
    const out = await finish(startPictureTiming(r.env).done);
    expect(out).toMatchObject({ ok: false, reason: 'The map stopped drawing frames, so the pictures could not be timed.' });
  });

  it('stops when the map is hidden or the person uses it, and only puts the camera back when hidden', async () => {
    const r = rig();
    const timing = startPictureTiming(r.env);
    await untilMove(r.map, 2);
    r.hide();
    const out = await finish(timing.done);
    expect(out).toMatchObject({ ok: false, reason: 'The map was hidden while the test was running.', byPerson: false });
    expect(r.map.jumps).toEqual([{ x: 0 }]);

    const s = rig();
    const second = startPictureTiming(s.env);
    await untilMove(s.map, 1);
    for (const fn of s.input) fn();
    expect(await finish(second.done)).toMatchObject({ ok: false, byPerson: true });
    expect(s.map.jumps).toEqual([]);
  });

  it('leaves a closed map alone', async () => {
    const r = rig();
    const timing = startPictureTiming(r.env);
    await untilMove(r.map, 2);
    r.close();
    timing.run.stop('The map was closed while the test was running.');
    const out = await finish(timing.done);
    expect(out).toMatchObject({ ok: false, reason: 'The map was closed while the test was running.' });
    expect(r.map.jumps).toEqual([]);
    expect(r.map.count()).toBe(r.base);
  });
});
