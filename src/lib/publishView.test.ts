import { describe, expect, it } from 'vitest';
import { marginPt, pageLayout } from './publishView';

describe('pageLayout', () => {
  it('reads inch and millimetre margins as points', () => {
    expect(marginPt('0.5in')).toBe(36);
    expect(marginPt('25mm')).toBeCloseTo(70.866, 3);
  });

  it('gives the map the box the composer does, scaled with the page', () => {
    const l = pageLayout(840, 708, 'letter', true, '0.5in')!;
    // 792 x 612 points fitted into 792 x 612 pixels, so one point is one pixel.
    expect(l.sheet).toEqual({ left: 24, top: 24, width: 792, height: 612 });
    expect(l.map).toEqual({ left: 60, top: 90, width: 720, height: 484 });
  });

  it('turns the page for portrait and has none for a stage with no room', () => {
    const l = pageLayout(600, 800, 'letter', false, '0.5in')!;
    expect(l.sheet.height).toBeGreaterThan(l.sheet.width);
    expect(pageLayout(0, 0, 'a4', true, '6mm')).toBeNull();
  });
});
