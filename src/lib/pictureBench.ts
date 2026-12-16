// A diagnostic for the small map pictures: how long after the map reports that the camera stopped
// until every picture chosen for the new view is on the map with its image decoded, seen on a
// later animation frame. It does not see when the screen physically shows that frame, and it is not
// the hover check (pointer to larger cached preview, 150 ms at the 95th percentile), which is timed
// separately in hoverTiming.svelte.ts. Kept free of Svelte and MapLibre so the sequencing can be tested with fakes.

import { percentile } from './geo';

/** What the map shows at one look after a stop. */
export type Snapshot = {
  moving: boolean;
  /** The map has finished loading since this stop, so an empty choice is final. */
  settled: boolean;
  /** Pictures chosen for this view. */
  chosen: number;
  /** Chosen pictures on the map whose image has finished decoding. */
  ready: number;
  /** Chosen pictures known to have no preview (or one that cannot be decoded). */
  missing: number;
};

export type PictureState = 'shown' | 'none' | 'waiting';

export function pictureState(s: Snapshot): PictureState {
  if (s.moving) return 'waiting';
  if (s.chosen === 0) return s.settled ? 'none' : 'waiting';
  if (s.ready + s.missing < s.chosen) return 'waiting';
  return s.ready > 0 ? 'shown' : 'none';
}

/** The run was stopped before it finished; nothing it measured is reported. */
export class PictureBenchStopped extends Error {
  constructor(
    readonly reason: string,
    readonly byPerson = false,
  ) {
    super(reason);
  }
}

export type PictureBenchDeps = {
  now: () => number;
  /**
   * Moves the camera to place `place` (0 to places - 1). Resolves with the time the map reported
   * the stop, taken before the map starts putting pictures back; rejects if the move fails.
   */
  move: (place: number) => Promise<number>;
  look: () => Snapshot;
  /** Preview reads started for map pictures so far, a running count. */
  reads: () => number;
  /**
   * Resolves true on the next animation frame, or false when a short timer ran out first (so a
   * page that stops drawing cannot hang the run). Only a real frame is ever looked at.
   */
  nextFrame: () => Promise<boolean>;
  /** Why the run must stop, or null to carry on. Checked after every wait. */
  stopped: () => { reason: string; byPerson: boolean } | null;
};

export type Timings = { stops: number; p50Ms: number; p95Ms: number; maxMs: number };

export type PictureBenchResult = {
  /** Counted stops (the warm-up round is left out). */
  stops: number;
  /**
   * Stops during which the map pictures made no new preview request: the request counter did not
   * change from the move's start to the stop being ready. A request already pending from an
   * earlier stop is not seen, so this is the counter's view, not a proof of what was in memory.
   */
  fromMemory: Timings;
  /** Stops during which the map pictures requested at least one preview. */
  loaded: Timings;
  /** Stops where the view had no photo chosen for a picture. */
  noPictures: number;
  /** Stops where every chosen photo had no preview, so no picture could show. */
  allMissing: number;
  /** Stops still not ready when the time limit passed (also when first seen ready after it). */
  timedOut: number;
  /** Timed stops where some chosen picture had no preview; the others were timed. */
  withMissing: number;
  /** The most pictures ready at one stop. */
  mostPictures: number;
};

/** Frames in a row the timer may win before the run stops: the map is not drawing. */
export const MAX_MISSED_FRAMES = 4;

/** What the map's timing test gives Settings: a result, or why it stopped with none. */
export type PictureTimingOutcome =
  | ({ ok: true; frames: number; frameP50Ms: number; frameP95Ms: number } & PictureBenchResult)
  | { ok: false; reason: string; byPerson: boolean };

function timings(times: number[]): Timings {
  return {
    stops: times.length,
    p50Ms: percentile(times, 50),
    p95Ms: percentile(times, 95),
    maxMs: Math.max(0, ...times),
  };
}

export async function runPictureBench(
  deps: PictureBenchDeps,
  { places = 4, rounds = 4, timeoutMs = 3000 } = {},
): Promise<PictureBenchResult> {
  const check = () => {
    const why = deps.stopped();
    if (why) throw new PictureBenchStopped(why.reason, why.byPerson);
  };
  const fromMemory: number[] = [];
  const loaded: number[] = [];
  let stops = 0;
  let noPictures = 0;
  let allMissing = 0;
  let timedOut = 0;
  let withMissing = 0;
  let mostPictures = 0;
  for (let round = 0; round < rounds; round++) {
    for (let place = 0; place < places; place++) {
      check();
      const readsBefore = deps.reads();
      const stopAt = await deps.move(place);
      check();
      // Always look on a later frame, so work done before that frame is never counted as zero.
      let state: PictureState = 'waiting';
      let snap: Snapshot | null = null;
      let at = deps.now();
      let missed = 0;
      while (at - stopAt <= timeoutMs) {
        const framed = await deps.nextFrame();
        check();
        at = deps.now();
        if (!framed) {
          if (++missed >= MAX_MISSED_FRAMES)
            throw new PictureBenchStopped('The map stopped drawing frames, so the pictures could not be timed.');
          continue;
        }
        missed = 0;
        snap = deps.look();
        state = pictureState(snap);
        if (state !== 'waiting') break;
      }
      // The first round loads the previews it needs; it is not counted.
      if (round === 0) continue;
      stops++;
      if (state === 'waiting' || at - stopAt > timeoutMs) timedOut++;
      else if (state === 'none') {
        if (snap!.chosen > 0) allMissing++;
        else noPictures++;
      }
      else {
        (deps.reads() === readsBefore ? fromMemory : loaded).push(at - stopAt);
        if (snap!.missing > 0) withMissing++;
        mostPictures = Math.max(mostPictures, snap!.ready);
      }
    }
  }
  return {
    stops,
    fromMemory: timings(fromMemory),
    loaded: timings(loaded),
    noPictures,
    allMissing,
    timedOut,
    withMissing,
    mostPictures,
  };
}

/**
 * What one run owns on the live map: the stop reason, pending frame waits and move, idle seen since
 * the current stop, and the listeners and timers to remove. `stop` ends every wait at once;
 * `dispose` removes everything exactly once.
 */
export class PictureRun {
  private why: { reason: string; byPerson: boolean } | null = null;
  private waits = new Set<() => void>();
  private failMove: ((e: Error) => void) | null = null;
  private serial = 0;
  private stoppedSerial = -1;
  private idleSerial = -1;
  private cleanups: (() => void)[] = [];
  private disposed = false;

  get stopped(): { reason: string; byPerson: boolean } | null {
    return this.why;
  }

  /** Stops the run; the first reason wins. Pending waits end and a pending move fails. */
  stop(reason: string, byPerson = false): void {
    if (this.why) return;
    this.why = { reason, byPerson };
    for (const done of [...this.waits]) done();
    this.failMove?.(new PictureBenchStopped(reason, byPerson));
  }

  /** Registers a removal to run once, at `dispose`. */
  own(cleanup: () => void): void {
    if (this.disposed) cleanup();
    else this.cleanups.push(cleanup);
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    for (const done of [...this.waits]) done();
    for (const c of this.cleanups.splice(0).reverse()) c();
  }

  /**
   * Waits for something that calls `done` once with a value; `schedule` returns its own cancel.
   * Ends at once with `ifStopped` when the run stops.
   */
  wait<T>(schedule: (done: (value: T) => void) => () => void, ifStopped: T): Promise<T> {
    return new Promise((resolve) => {
      if (this.why || this.disposed) return resolve(ifStopped);
      let cancel = () => {};
      const end = (value: T) => {
        if (!this.waits.delete(stop)) return;
        cancel();
        resolve(value);
      };
      const stop = () => end(ifStopped);
      this.waits.add(stop);
      cancel = schedule(end);
    });
  }

  /**
   * One camera move. `start` begins it and calls `ended(stopAt)` or `failed(reason)`; the result
   * settles once. A stop of the run fails it.
   */
  move(start: (ended: (stopAt: number) => void, failed: (reason: string) => void) => void): Promise<number> {
    this.serial++;
    return new Promise((resolve, reject) => {
      if (this.why) return reject(new PictureBenchStopped(this.why.reason, this.why.byPerson));
      let settled = false;
      const finish = (f: () => void) => {
        if (settled) return;
        settled = true;
        this.failMove = null;
        f();
      };
      this.failMove = (e) => finish(() => reject(e));
      start(
        (stopAt) =>
          finish(() => {
            this.stoppedSerial = this.serial;
            resolve(stopAt);
          }),
        (reason) => finish(() => reject(new PictureBenchStopped(reason))),
      );
    });
  }

  /** The map went idle; it counts only once the current move has stopped. */
  idle(): void {
    if (this.stoppedSerial === this.serial) this.idleSerial = this.serial;
  }

  /** True when the map went idle after the current move stopped. */
  get idleSinceStop(): boolean {
    return this.idleSerial === this.serial && this.stoppedSerial === this.serial;
  }
}
