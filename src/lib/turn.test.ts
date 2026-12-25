import { describe, expect, it } from 'vitest';
import { dragTurn, wrapBearing } from './turn';

describe('dragTurn', () => {
  it('is a click until the pointer moves, then turns against the pointer so the needle follows it', () => {
    const drag = dragTurn({ x: 0, y: 0 }, { x: 0, y: -10 }, 0);
    expect(drag({ x: 1, y: -10 })).toBeNull();
    // A quarter turn clockwise: the needle points right, so east is down and west is up.
    expect(drag({ x: 10, y: 0 })).toBeCloseTo(-90);
    expect(drag({ x: 0, y: -10 })).toBeCloseTo(0);
  });

  it('wraps to a half turn each way', () => {
    expect([wrapBearing(190), wrapBearing(-190), wrapBearing(180), wrapBearing(-180)]).toEqual([-170, 170, 180, 180]);
  });
});
