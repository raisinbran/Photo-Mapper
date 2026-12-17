import { describe, expect, it } from 'vitest';
import { HoverTracker } from './hover';
import { HoverTiming, MAX_SAMPLES, summarize } from './hoverTiming.svelte';

describe('HoverTiming', () => {
  it('times each card from the pointer to its picture, split by whether the picture was in memory', () => {
    const t = new HoverTiming();
    t.start();
    t.begin(1, 100);
    t.shown(1, true, 130);
    t.begin(2, 200);
    t.shown(2, false, 290);
    expect(t.cached).toEqual([30]);
    expect(t.loaded).toEqual([90]);
    expect(t.leftEarly).toBe(0);
  });

  it('counts a card that closed or moved on before its picture showed, and ignores a late report', () => {
    const t = new HoverTiming();
    t.start();
    t.begin(1, 100);
    t.end();
    t.begin(2, 200);
    t.begin(3, 210); // the pointer slid to a neighbour
    t.shown(2, true, 260); // the first card's picture, too late to count
    t.shown(3, true, 250);
    expect(t.leftEarly).toBe(2);
    expect(t.cached).toEqual([40]);
  });

  it('counts cards with no picture, records nothing while stopped, and starts afresh', () => {
    const t = new HoverTiming();
    t.begin(1, 0);
    t.shown(1, true, 10);
    expect(t.cached).toEqual([]);
    t.start();
    t.begin(1, 0);
    t.none(1);
    t.end();
    expect(t.noPicture).toBe(1);
    expect(t.leftEarly).toBe(0);
    t.begin(2, 0);
    t.stop();
    t.shown(2, true, 10);
    expect(t.cached).toEqual([]);
    t.start();
    expect([t.noPicture, t.leftEarly, t.cached.length, t.loaded.length]).toEqual([0, 0, 0, 0]);
  });

  it('summarizes median, 95th percentile and slowest', () => {
    expect(summarize([])).toBeNull();
    const times = Array.from({ length: 20 }, (_, i) => (i + 1) * 10);
    expect(summarize(times)).toEqual({ count: 20, p50Ms: 100, p95Ms: 190, maxMs: 200 });
  });

  it('stops recording by itself once a list is full, and summarizes a list of any length', () => {
    const t = new HoverTiming();
    t.start();
    for (let i = 0; i <= MAX_SAMPLES; i += 1) {
      t.begin(i, 0);
      t.shown(i, true, 10);
    }
    expect(t.cached.length).toBe(MAX_SAMPLES);
    expect(t.recording).toBe(false);
    // Far more than any engine takes as spread arguments.
    const many = Array.from({ length: 300_000 }, (_, i) => i % 1000);
    expect(summarize(many)).toEqual({ count: 300_000, p50Ms: 499, p95Ms: 949, maxMs: 999 });
  });

  // The map's own wiring: the tracker hides and reshows the card, and hiding closes its timing.
  function wired(t: HoverTiming) {
    let open: number | null = null;
    let at = 0;
    const tracker = new HoverTracker(
      ({ id }) => {
        open = id;
        t.begin(id, at);
      },
      () => {
        if (open !== null) t.close(open);
        open = null;
      },
    );
    return { tracker, at: (ms: number) => (at = ms) };
  }
  const tick = () => new Promise<void>((done) => queueMicrotask(done));

  it('keeps a shown card done when the pointer moves from its picture onto its dot', async () => {
    const t = new HoverTiming();
    t.start();
    const w = wired(t);
    w.at(100);
    w.tracker.move(1, 0, 56); // over the photo's picture
    t.shown(1, true, 120);
    w.at(300);
    w.tracker.move(1, 0); // onto the same photo's dot: the card only moves
    await tick();
    w.tracker.leave();
    await tick();
    expect(t.cached).toEqual([20]);
    expect(t.leftEarly).toBe(0);
  });

  it('times a card from its first pointer event when it moves before its picture shows', async () => {
    const t = new HoverTiming();
    t.start();
    const w = wired(t);
    w.at(100);
    w.tracker.move(1, 0, 56);
    w.at(300);
    w.tracker.move(1, 0); // moved while the picture was still decoding
    await tick();
    t.shown(1, false, 400); // the decode from the first open finishes
    expect(t.loaded).toEqual([300]);
    expect(t.leftEarly).toBe(0);
  });

  it('still counts a card that closed and later reopened for the same photo', async () => {
    const t = new HoverTiming();
    t.start();
    const w = wired(t);
    w.at(100);
    w.tracker.move(1, 0);
    w.tracker.leave();
    await tick(); // the card really went away
    w.at(500);
    w.tracker.move(1, 0);
    t.shown(1, true, 530);
    expect(t.leftEarly).toBe(1);
    expect(t.cached).toEqual([30]);
  });
});
