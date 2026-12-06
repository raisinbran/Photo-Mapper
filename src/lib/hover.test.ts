import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HoverTracker, worldShift } from './hover';

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

function make() {
  const shown: { id: number; shift: number }[] = [];
  let hides = 0;
  const t = new HoverTracker(100, (x) => shown.push(x), () => hides++);
  return { t, shown, hides: () => hides };
}

describe('HoverTracker', () => {
  it('shows a photo after the pause, once, however often the pointer moves on it', () => {
    const { t, shown } = make();
    t.move(1, 0);
    vi.advanceTimersByTime(60);
    t.move(1, 0);
    vi.advanceTimersByTime(60);
    expect(shown).toEqual([{ id: 1, shift: 0 }]);
  });
  it('restarts the pause and hides the old card when the pointer slides to a neighbour', () => {
    const { t, shown, hides } = make();
    t.move(1, 0);
    vi.advanceTimersByTime(150);
    t.move(2, 0);
    expect(hides()).toBe(1);
    vi.advanceTimersByTime(99);
    expect(shown).toEqual([{ id: 1, shift: 0 }]);
    vi.advanceTimersByTime(1);
    expect(shown).toEqual([
      { id: 1, shift: 0 },
      { id: 2, shift: 0 },
    ]);
  });
  it('never shows a photo the pointer left during the pause', () => {
    const { t, shown } = make();
    t.move(1, 0);
    vi.advanceTimersByTime(50);
    t.leave();
    vi.advanceTimersByTime(200);
    expect(shown).toEqual([]);
  });
  it('treats another world copy of the same photo as a new target', () => {
    const { t, shown } = make();
    t.move(1, 0);
    vi.advanceTimersByTime(150);
    t.move(1, 360);
    vi.advanceTimersByTime(150);
    expect(shown.map((s) => s.shift)).toEqual([0, 360]);
  });
});

describe('worldShift', () => {
  it('is zero on the home copy and a whole turn on another', () => {
    expect(worldShift(-122.4, -122.4)).toBe(0);
    expect(worldShift(237.6, -122.4)).toBe(360);
    expect(worldShift(-482.4, -122.4)).toBe(-360);
  });
});
