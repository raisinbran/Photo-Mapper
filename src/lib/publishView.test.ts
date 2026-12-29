import { describe, expect, it } from 'vitest';
import type { Paper } from './api';
import { metricPaper, PAPER_GROUPS } from './paper';
import { mapWindow, marginPt, pageLayout } from './publishView';

describe('pageLayout', () => {
  it('reads inch and millimetre margins as points', () => {
    expect(marginPt('0.5in')).toBe(36);
    expect(marginPt('25mm')).toBeCloseTo(70.866, 3);
  });

  it('gives the map the box the composer does, scaled with the page', () => {
    const l = pageLayout(840, 708, 'letter', true, '0.5in')!;
    // 792 x 612 points fitted into 792 x 612 pixels, so one point is one pixel.
    expect(l.sheet).toEqual({ left: 24, top: 24, width: 792, height: 612 });
    // 6 3/8 in of the 6.47 in of room, centred.
    expect(l.map).toEqual({ left: 60, top: 93.5, width: 720, height: 459 });
  });

  it('turns the page for portrait and has none for a stage with no room', () => {
    const l = pageLayout(600, 800, 'letter', false, '0.5in')!;
    expect(l.sheet.height).toBeGreaterThan(l.sheet.width);
    expect(pageLayout(0, 0, 'a4', true, '6mm')).toBeNull();
  });
});

describe('mapWindow', () => {
  it('is in whole eighths of an inch on inch paper and whole millimetres on metric, for every size', () => {
    const margins = ['0.25in', '0.5in', '1.25in', '6mm', '25mm'] as const;
    for (const { value } of PAPER_GROUPS.flatMap((g) => g.sizes)) {
      const step = metricPaper(value) ? 72 / 25.4 : 9;
      for (const margin of margins)
        for (const landscape of [true, false]) {
          const w = mapWindow(value as Paper, landscape, margin);
          for (const side of [w.width, w.height]) expect(Math.abs(side / step - Math.round(side / step))).toBeLessThan(1e-6);
        }
    }
  });
});
