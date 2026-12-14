// Times how long the map pictures take to come back after the camera stops. Kept free of Svelte
// and MapLibre so the sequencing can be tested with fakes. The camera visits a few nearby places
// in turn; the first round loads the pictures and is not counted, so the numbers are for pictures
// whose previews are already cached.

import { percentile } from './geo';

/** What the map shows one frame after a stop. */
export type PictureState = 'shown' | 'none' | 'waiting';

export type PictureBenchDeps = {
  now: () => number;
  /** Moves the camera to place `place` (0 to places - 1) and resolves when the move has ended. */
  move: (place: number) => Promise<void>;
  /**
   * 'shown' when every picture chosen for this view is drawn, 'none' when the map settled with no
   * picture chosen, 'waiting' otherwise.
   */
  state: () => PictureState;
  /** How many pictures are chosen for the current view. */
  pictures: () => number;
  /** Resolves on the next animation frame. */
  nextFrame: () => Promise<void>;
};

export type PictureBenchResult = {
  /** Counted stops (the warm-up round is left out). */
  stops: number;
  /** Counted stops where every picture came back in time. */
  timed: number;
  /** Counted stops where the view had no picture to show. */
  noPictures: number;
  /** Counted stops where some picture was still missing after the time limit. */
  timedOut: number;
  /** Ms from the end of a move to every picture drawn, over the timed stops; 0 with none. */
  p50Ms: number;
  p95Ms: number;
  maxMs: number;
  /** The most pictures shown at one stop. */
  mostPictures: number;
};

export async function runPictureBench(
  deps: PictureBenchDeps,
  { places = 4, rounds = 4, timeoutMs = 3000 } = {},
): Promise<PictureBenchResult> {
  const times: number[] = [];
  let stops = 0;
  let noPictures = 0;
  let timedOut = 0;
  let mostPictures = 0;
  for (let round = 0; round < rounds; round++) {
    for (let place = 0; place < places; place++) {
      await deps.move(place);
      const t0 = deps.now();
      let state: PictureState = deps.state();
      while (state === 'waiting' && deps.now() - t0 < timeoutMs) {
        await deps.nextFrame();
        state = deps.state();
      }
      if (round === 0) continue;
      stops++;
      if (state === 'shown') {
        times.push(deps.now() - t0);
        mostPictures = Math.max(mostPictures, deps.pictures());
      } else if (state === 'none') noPictures++;
      else timedOut++;
    }
  }
  return {
    stops,
    timed: times.length,
    noPictures,
    timedOut,
    p50Ms: percentile(times, 50),
    p95Ms: percentile(times, 95),
    maxMs: Math.max(0, ...times),
    mostPictures,
  };
}
