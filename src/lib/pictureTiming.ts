// Runs the map pictures timing test on a map. Kept apart from MapView and from MapLibre's types,
// so the whole adapter can be tested with a fake map: which camera events are the test's own,
// when it stops, and what it cleans up and puts back.

import { percentile } from './geo';
import {
  PictureBenchStopped,
  PictureRun,
  runPictureBench,
  type PictureTimingOutcome,
  type Snapshot,
} from './pictureBench';

/** Marks a camera move as the test's own; MapLibre copies it onto that move's events. */
export type MoveTag = { pictureRun: number; pictureMove: number };

type CameraEvent = Partial<MoveTag> & { originalEvent?: unknown };

/** The parts of the map the test uses, as MapLibre's Map provides them. */
export type CameraMap<C> = {
  on(type: 'movestart' | 'moveend' | 'idle' | 'render', fn: (e: CameraEvent) => void): unknown;
  off(type: 'movestart' | 'moveend' | 'idle' | 'render', fn: (e: CameraEvent) => void): unknown;
  easeTo(options: C & { duration: number }, eventData: MoveTag): unknown;
  jumpTo(options: C): unknown;
  isMoving(): boolean;
  loaded(): boolean;
};

export type TimingEnv<C> = {
  map: CameraMap<C>;
  /** Where the camera is now, put back at the end. */
  home: C;
  /** Where each move goes. */
  places: C[];
  now: () => number;
  /** When the map's own stop handler last ran, before it put any picture back. */
  lastStopAt: () => number;
  /** Chosen, ready and missing pictures now. */
  pictures: () => Pick<Snapshot, 'chosen' | 'ready' | 'missing'>;
  /** Preview requests the map pictures have made so far. */
  reads: () => number;
  hidden: () => boolean;
  hoverOpen: () => boolean;
  /** Adds a listener for the person's own input on the map; returns its removal. */
  onInput: (fn: () => void) => () => void;
  /** True while this is still the live map the test started on. */
  live: () => boolean;
  requestFrame: (fn: () => void) => () => void;
  setTimer: (fn: () => void, ms: number) => () => void;
};

/** How long a frame wait may last before the timer ends it; the frame, not the timer, is timed. */
export const FRAME_WAIT_MS = 250;
/** How long one move may take, beyond its own 400 ms, before the run stops. */
export const MOVE_GRACE_MS = 2000;

let runs = 0;

/**
 * Starts a run. `run` is available at once, so the map can stop it before its own camera actions
 * (a list activation, showing an area); `done` settles with the outcome after everything the run
 * set up is removed.
 */
export function startPictureTiming<C>(env: TimingEnv<C>): { run: PictureRun; done: Promise<PictureTimingOutcome> } {
  const run = new PictureRun();
  const done = timing(env, run, ++runs);
  return { run, done };
}

async function timing<C>(env: TimingEnv<C>, run: PictureRun, id: number): Promise<PictureTimingOutcome> {
  const { map: m } = env;
  const intervals: number[] = [];
  let last = 0;
  const onRender = () => {
    const t = env.now();
    if (last) intervals.push(t - last);
    last = t;
  };
  /** The move the test is waiting on, 0 between moves. */
  let current = 0;
  let moves = 0;
  const ours = (e: CameraEvent) => e.pictureRun === id && e.pictureMove === current && current !== 0;
  try {
    const byPerson = () => run.stop('You used the map while the test was running.', true);
    run.own(env.onInput(byPerson));
    // Any camera move that is not the one the test is making, from the person or from the app,
    // stops the run before it can be taken for the test's own; the camera then stays where it went.
    const onMoveStart = (e: CameraEvent) => {
      if (!ours(e)) run.stop('The map was moved while the test was running.', true);
    };
    const onIdle = () => {
      if (!m.isMoving()) run.idle();
    };
    m.on('movestart', onMoveStart);
    m.on('idle', onIdle);
    run.own(() => {
      m.off('movestart', onMoveStart);
      m.off('idle', onIdle);
      m.off('render', onRender);
    });

    const result = await runPictureBench({
      now: env.now,
      move: (place) =>
        run.move((ended, failed) => {
          current = ++moves;
          last = 0;
          const stopListening = () => {
            cancelTimer();
            m.off('moveend', onEnd);
            m.off('render', onRender);
            current = 0;
          };
          const onEnd = (e: CameraEvent) => {
            if (!ours(e)) return;
            stopListening();
            ended(env.lastStopAt());
          };
          // A move that never reports its own end is a failure, never a stop.
          const cancelTimer = env.setTimer(() => {
            stopListening();
            failed('The test could not finish one of its moves.');
          }, 400 + MOVE_GRACE_MS);
          run.own(stopListening);
          m.on('render', onRender);
          m.on('moveend', onEnd);
          try {
            m.easeTo({ ...env.places[place], duration: 400 }, { pictureRun: id, pictureMove: current });
          } catch (e) {
            stopListening();
            failed(`The map could not move: ${e}`);
          }
        }),
      look: () => ({ moving: m.isMoving(), settled: m.loaded() || run.idleSinceStop, ...env.pictures() }),
      reads: env.reads,
      nextFrame: () =>
        run.wait<boolean>((done) => {
          const cancelFrame = env.requestFrame(() => done(true));
          const cancelTimer = env.setTimer(() => done(false), FRAME_WAIT_MS);
          return () => {
            cancelFrame();
            cancelTimer();
          };
        }, false),
      stopped: () => {
        if (!run.stopped && !env.live()) run.stop('The map was closed while the test was running.');
        if (!run.stopped && env.hidden()) run.stop('The map was hidden while the test was running.');
        if (!run.stopped && env.hoverOpen()) run.stop('A preview card opened while the test was running.');
        // Between its own moves the test never moves the camera, so any movement is someone else's.
        if (!run.stopped && m.isMoving()) run.stop('The map was moved while the test was running.', true);
        return run.stopped;
      },
    });
    return {
      ok: true,
      ...result,
      frames: intervals.length,
      frameP50Ms: percentile(intervals, 50),
      frameP95Ms: percentile(intervals, 95),
    };
  } catch (e) {
    if (e instanceof PictureBenchStopped) return { ok: false, reason: e.reason, byPerson: e.byPerson };
    return { ok: false, reason: `The test failed: ${e}`, byPerson: false };
  } finally {
    run.dispose();
    // Only on the same live map, and never over a move the person or the app made.
    if (env.live() && !run.stopped?.byPerson) env.map.jumpTo(env.home);
  }
}
