import { describe, expect, it } from 'vitest';
import { runPictureBench, type PictureState } from './pictureBench';

/** A fake map: each visit to a place takes the listed number of frames before its state settles. */
function fake(script: (visit: number, place: number) => { frames: number; end: PictureState; pictures?: number }) {
  let clock = 0;
  let visit = -1;
  let left = 0;
  let current: { frames: number; end: PictureState; pictures?: number } = { frames: 0, end: 'none' };
  const moves: number[] = [];
  return {
    moves,
    deps: {
      now: () => clock,
      move: async (place: number) => {
        moves.push(place);
        visit++;
        current = script(visit, place);
        left = current.frames;
        clock += 400;
      },
      state: (): PictureState => (left > 0 ? 'waiting' : current.end),
      pictures: () => current.pictures ?? 0,
      nextFrame: async () => {
        clock += 10;
        left--;
      },
    },
  };
}

describe('runPictureBench', () => {
  it('visits each place in turn and leaves the warm-up round out', async () => {
    const f = fake(() => ({ frames: 2, end: 'shown', pictures: 5 }));
    const r = await runPictureBench(f.deps, { places: 3, rounds: 3 });
    expect(f.moves).toEqual([0, 1, 2, 0, 1, 2, 0, 1, 2]);
    expect(r).toMatchObject({ stops: 6, timed: 6, noPictures: 0, timedOut: 0, p50Ms: 20, p95Ms: 20, maxMs: 20, mostPictures: 5 });
  });

  it('does not count a slow first visit that loads the pictures', async () => {
    const f = fake((visit) => ({ frames: visit < 2 ? 200 : 1, end: 'shown', pictures: 3 }));
    const r = await runPictureBench(f.deps, { places: 2, rounds: 2 });
    expect(r.maxMs).toBe(10);
    expect(r.timed).toBe(2);
  });

  it('counts pictures already drawn when the move ends as zero ms', async () => {
    const f = fake(() => ({ frames: 0, end: 'shown', pictures: 1 }));
    const r = await runPictureBench(f.deps, { places: 1, rounds: 2 });
    expect(r).toMatchObject({ timed: 1, p95Ms: 0 });
  });

  it('keeps views with no picture and timeouts out of the times', async () => {
    const f = fake((visit, place) =>
      place === 0 ? { frames: 1, end: 'none' } : place === 1 ? { frames: 1000, end: 'shown', pictures: 9 } : { frames: 3, end: 'shown', pictures: 4 },
    );
    const r = await runPictureBench(f.deps, { places: 3, rounds: 2, timeoutMs: 100 });
    expect(r).toMatchObject({ stops: 3, timed: 1, noPictures: 1, timedOut: 1, p50Ms: 30, mostPictures: 4 });
  });

  it('reports zeros when nothing was timed', async () => {
    const f = fake(() => ({ frames: 0, end: 'none' }));
    const r = await runPictureBench(f.deps, { places: 2, rounds: 2 });
    expect(r).toMatchObject({ stops: 2, timed: 0, noPictures: 2, p50Ms: 0, p95Ms: 0, maxMs: 0, mostPictures: 0 });
  });
});
