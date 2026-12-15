import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  PictureBenchStopped,
  PictureRun,
  pictureState,
  runPictureBench,
  type PictureBenchDeps,
  type Snapshot,
} from './pictureBench';
import { loadPreview, ThumbCache } from './thumbCache';
import { MarkerLoader } from './thumbMarkers';

type Visit = {
  /** Frames before the view is ready. */
  frames?: number;
  /** What the view shows once ready. */
  end?: Partial<Snapshot>;
  /** Preview reads started during this stop. */
  reads?: number;
  /** Ms of picture restoring between the stop and the move resolving. */
  restoreMs?: number;
  /** Ms each frame takes. */
  frameMs?: number;
  /** The move fails with this reason. */
  fail?: string;
  /** Waits the timer wins (250 ms each) before each real frame. */
  timerFirst?: number;
};

const shown: Partial<Snapshot> = { chosen: 3, ready: 3 };

/** A fake map: each visit is scripted; the clock moves 400 ms per move and 10 ms per frame. */
function fake(script: (visit: number, place: number) => Visit) {
  let clock = 0;
  let visit = -1;
  let left = 0;
  let reads = 0;
  let current: Visit = {};
  let timerLeft = 0;
  let stop: { reason: string; byPerson: boolean } | null = null;
  const moves: number[] = [];
  const deps: PictureBenchDeps = {
    now: () => clock,
    move: async (place) => {
      moves.push(place);
      visit++;
      current = script(visit, place);
      if (current.fail) throw new PictureBenchStopped(current.fail);
      left = current.frames ?? 0;
      timerLeft = current.timerFirst ?? 0;
      clock += 400;
      const stopAt = clock;
      reads += current.reads ?? 0;
      clock += current.restoreMs ?? 0;
      return stopAt;
    },
    look: () => {
      const base: Snapshot = { moving: false, settled: true, chosen: 0, ready: 0, missing: 0 };
      if (left > 0) return { ...base, chosen: 3, ready: 0 };
      return { ...base, ...current.end };
    },
    reads: () => reads,
    nextFrame: async () => {
      if (timerLeft > 0) {
        timerLeft--;
        clock += 250;
        return false;
      }
      timerLeft = current.timerFirst ?? 0;
      clock += current.frameMs ?? 10;
      left--;
      return true;
    },
    stopped: () => stop,
  };
  return { moves, deps, stopWith: (reason: string, byPerson = false) => (stop = { reason, byPerson }) };
}

describe('pictureState', () => {
  const s = (o: Partial<Snapshot>): Snapshot => ({ moving: false, settled: true, chosen: 0, ready: 0, missing: 0, ...o });

  it('waits while pictures are on the map but their images are not decoded', () => {
    expect(pictureState(s({ chosen: 3, ready: 0 }))).toBe('waiting');
    expect(pictureState(s({ chosen: 3, ready: 2 }))).toBe('waiting');
    expect(pictureState(s({ chosen: 3, ready: 3 }))).toBe('shown');
  });

  it('waits for an empty choice until the map has settled, and while moving', () => {
    expect(pictureState(s({ settled: false }))).toBe('waiting');
    expect(pictureState(s({}))).toBe('none');
    expect(pictureState(s({ moving: true, chosen: 2, ready: 2 }))).toBe('waiting');
  });

  it('does not wait for pictures with no preview', () => {
    expect(pictureState(s({ chosen: 3, ready: 2, missing: 1 }))).toBe('shown');
    expect(pictureState(s({ chosen: 2, ready: 0, missing: 2 }))).toBe('none');
  });
});

describe('runPictureBench', () => {
  it('visits each place in turn and leaves the warm-up round out', async () => {
    const f = fake(() => ({ frames: 2, end: shown }));
    const r = await runPictureBench(f.deps, { places: 3, rounds: 3 });
    expect(f.moves).toEqual([0, 1, 2, 0, 1, 2, 0, 1, 2]);
    expect(r).toMatchObject({ stops: 6, noPictures: 0, timedOut: 0, mostPictures: 3 });
    expect(r.fromMemory).toEqual({ stops: 6, p50Ms: 20, p95Ms: 20, maxMs: 20 });
    expect(r.loaded.stops).toBe(0);
  });

  it('times from the stop, before pictures are put back, and always to a later frame', async () => {
    const f = fake(() => ({ frames: 0, end: shown, restoreMs: 25 }));
    const r = await runPictureBench(f.deps, { places: 1, rounds: 2 });
    // 25 ms of restoring plus the one frame it is seen on, never zero.
    expect(r.fromMemory).toMatchObject({ stops: 1, p95Ms: 35 });
  });

  it('keeps stops that had to read a preview apart from those served from memory', async () => {
    // Four places whose pictures do not all fit in memory: two of them read again every round.
    const f = fake((_visit, place) => ({ frames: place < 2 ? 1 : 5, end: shown, reads: place < 2 ? 0 : 2 }));
    const r = await runPictureBench(f.deps, { places: 4, rounds: 3 });
    expect(r.fromMemory).toMatchObject({ stops: 4, p95Ms: 10 });
    expect(r.loaded).toMatchObject({ stops: 4, p95Ms: 50 });
  });

  it('times the other pictures when one has no preview, and counts a view of only missing ones as none', async () => {
    const f = fake((_visit, place) => ({
      frames: 1,
      end: place === 0 ? { chosen: 3, ready: 2, missing: 1 } : { chosen: 2, ready: 0, missing: 2 },
    }));
    const r = await runPictureBench(f.deps, { places: 2, rounds: 2 });
    expect(r).toMatchObject({ stops: 2, withMissing: 1, noPictures: 0, allMissing: 1, mostPictures: 2 });
    expect(r.fromMemory.stops).toBe(1);
  });

  it('does not count a warm-up round that times out, and carries on', async () => {
    const f = fake((visit) => ({ frames: visit < 2 ? 1000 : 1, end: shown }));
    const r = await runPictureBench(f.deps, { places: 2, rounds: 2, timeoutMs: 100 });
    expect(r).toMatchObject({ stops: 2, timedOut: 0 });
    expect(r.fromMemory.maxMs).toBe(10);
  });

  it('counts a view first seen ready after the time limit as timed out', async () => {
    const f = fake((visit) => ({ frames: 0, end: shown, frameMs: visit === 1 ? 3500 : 10 }));
    const r = await runPictureBench(f.deps, { places: 1, rounds: 3 });
    expect(r).toMatchObject({ stops: 2, timedOut: 1 });
    expect(r.fromMemory).toMatchObject({ stops: 1, maxMs: 10 });
  });

  it('reports percentiles over ready stops only, with the timeouts and empty views beside them', async () => {
    const f = fake((_visit, place) =>
      place === 0 ? { frames: 1, end: {} } : place === 1 ? { frames: 1000, end: shown } : { frames: 3, end: shown },
    );
    const r = await runPictureBench(f.deps, { places: 3, rounds: 2, timeoutMs: 100 });
    expect(r).toMatchObject({ stops: 3, noPictures: 1, timedOut: 1 });
    expect(r.fromMemory).toEqual({ stops: 1, p50Ms: 30, p95Ms: 30, maxMs: 30 });
  });

  it('reports zeros when nothing was timed', async () => {
    const f = fake(() => ({ frames: 0, end: {} }));
    const r = await runPictureBench(f.deps, { places: 2, rounds: 2 });
    expect(r).toMatchObject({ stops: 2, noPictures: 2, mostPictures: 0 });
    expect(r.fromMemory).toEqual({ stops: 0, p50Ms: 0, p95Ms: 0, maxMs: 0 });
  });

  it('stops at once, with no result and no further move, when the run is stopped while waiting', async () => {
    const f = fake((visit) => {
      if (visit === 2) setTimeout(() => f.stopWith('You used the map.', true));
      return { frames: visit === 2 ? 1_000_000 : 1, end: shown };
    });
    const slow = { ...f.deps, nextFrame: async () => {
      const framed = await f.deps.nextFrame();
      await new Promise((r) => setTimeout(r));
      return framed;
    } };
    const err = await runPictureBench(slow, { places: 2, rounds: 4, timeoutMs: 1e9 }).catch((e) => e);
    expect(err).toBeInstanceOf(PictureBenchStopped);
    expect(err).toMatchObject({ reason: 'You used the map.', byPerson: true });
    expect(f.moves).toEqual([0, 1, 0]);
  });

  it('never looks at the map when the timer, not a frame, ended the wait', async () => {
    // Pictures ready from the start, but each frame comes only after two timer waits.
    const f = fake(() => ({ frames: 0, end: shown, timerFirst: 2 }));
    const r = await runPictureBench(f.deps, { places: 1, rounds: 2 });
    expect(r.fromMemory).toMatchObject({ stops: 1, p95Ms: 510 });
    // With the limit passing during timer waits, the stop is timed out, not ready.
    const g = fake(() => ({ frames: 0, end: shown, timerFirst: 3 }));
    expect(await runPictureBench(g.deps, { places: 1, rounds: 2, timeoutMs: 600 })).toMatchObject({ timedOut: 1 });
  });

  it('stops with no result when the map stops drawing frames', async () => {
    const f = fake(() => ({ frames: 0, end: shown, timerFirst: 100 }));
    await expect(runPictureBench(f.deps, { places: 1, rounds: 2 })).rejects.toMatchObject({
      reason: 'The map stopped drawing frames, so the pictures could not be timed.',
    });
  });

  it('stops with the reason when a move fails', async () => {
    const f = fake((visit) => (visit === 1 ? { fail: 'The map did not stop moving.' } : { frames: 1, end: shown }));
    await expect(runPictureBench(f.deps, { places: 2, rounds: 2 })).rejects.toMatchObject({
      reason: 'The map did not stop moving.',
    });
    expect(f.moves).toEqual([0, 1]);
  });
});

describe('map picture reads with the real cache', () => {
  let n = 0;
  beforeEach(() => {
    URL.createObjectURL = vi.fn(() => `blob:${++n}`);
    URL.revokeObjectURL = vi.fn();
  });
  afterEach(() => vi.restoreAllMocks());

  async function visit(loader: MarkerLoader, ids: number[]) {
    const before = loader.reads;
    loader.want(ids.map((id) => ({ id, rev: null })));
    await vi.waitFor(() => expect(cache.peek(ids[ids.length - 1], null)).toBeDefined());
    return loader.reads - before;
  }
  let cache: ThumbCache;

  it('reads nothing on a second visit when the pictures fit in memory', async () => {
    cache = new ThumbCache(async () => new ArrayBuffer(1), 4);
    const loader = new MarkerLoader(cache, (id, rev, stale) => loadPreview(cache, id, rev, stale), () => {});
    expect(await visit(loader, [1, 2, 3])).toBe(3);
    expect(await visit(loader, [1, 2, 3])).toBe(0);
  });

  it('reads again when the places together need more pictures than memory holds', async () => {
    cache = new ThumbCache(async () => new ArrayBuffer(1), 4);
    const loader = new MarkerLoader(cache, (id, rev, stale) => loadPreview(cache, id, rev, stale), () => {});
    await visit(loader, [1, 2, 3]);
    await visit(loader, [4, 5, 6]);
    // The first place's pictures were pushed out by the second's, so the test sees reads, not memory.
    expect(await visit(loader, [1, 2, 3])).toBeGreaterThan(0);
  });

  it('does not ask again for a missing preview, and the view can still be timed', async () => {
    cache = new ThumbCache(async (id) => {
      if (id === 2) throw new Error('missing');
      return new ArrayBuffer(1);
    }, 4);
    const loader = new MarkerLoader(cache, (id, rev, stale) => loadPreview(cache, id, rev, stale), () => {});
    expect(await visit(loader, [2, 3])).toBe(2);
    expect(loader.isMissing({ id: 2, rev: null })).toBe(true);
    expect(await visit(loader, [2, 3])).toBe(0);
  });
});

describe('PictureRun', () => {
  it('ends pending frame waits and fails the pending move when stopped; the first reason wins', async () => {
    const run = new PictureRun();
    const cancel = vi.fn();
    const frame = run.wait(() => cancel, 'stopped');
    const move = run.move(() => {});
    run.stop('The photos changed.');
    run.stop('Later reason.', true);
    expect(await frame).toBe('stopped');
    expect(cancel).toHaveBeenCalledOnce();
    await expect(move).rejects.toMatchObject({ reason: 'The photos changed.', byPerson: false });
    expect(run.stopped).toEqual({ reason: 'The photos changed.', byPerson: false });
    // Nothing waits once stopped.
    expect(await run.wait(() => () => {}, false)).toBe(false);
    await expect(run.move(() => {})).rejects.toBeInstanceOf(PictureBenchStopped);
  });

  it('settles a move once, from its first outcome', async () => {
    const run = new PictureRun();
    let end = (_t: number) => {};
    const move = run.move((ended, failed) => {
      end = ended;
      failed('The map could not move.');
    });
    end(5);
    await expect(move).rejects.toMatchObject({ reason: 'The map could not move.' });
  });

  it('removes what it owns once, newest first, even when disposed twice', () => {
    const run = new PictureRun();
    const order: string[] = [];
    run.own(() => order.push('listeners'));
    run.own(() => order.push('timer'));
    run.dispose();
    run.dispose();
    expect(order).toEqual(['timer', 'listeners']);
    run.own(() => order.push('late'));
    expect(order).toEqual(['timer', 'listeners', 'late']);
  });

  it('counts an idle only after the current move stopped, never one left from before', async () => {
    const run = new PictureRun();
    let end = (_t: number) => {};
    const first = run.move((ended) => (end = ended));
    run.idle();
    expect(run.idleSinceStop).toBe(false);
    end(1);
    await first;
    expect(run.idleSinceStop).toBe(false);
    run.idle();
    expect(run.idleSinceStop).toBe(true);
    // The next move starts: the earlier idle no longer counts, even if one arrives before it stops.
    const second = run.move((ended) => (end = ended));
    expect(run.idleSinceStop).toBe(false);
    run.idle();
    end(2);
    await second;
    expect(run.idleSinceStop).toBe(false);
  });
});
