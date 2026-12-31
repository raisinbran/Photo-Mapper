import { describe, expect, it } from 'vitest';
import { keepSpots, moveSpot, resetSpot, styleSpot } from './highlightSpots';

describe('highlight spots', () => {
  it('remembers where a frame was dragged, within the map window', () => {
    expect(moveSpot([], 4, [0.25, 1.4])).toEqual([{ id: 4, at: [0.25, 1] }]);
    expect(moveSpot([{ id: 4, at: [0.1, 0.1] }], 4, [0.5, 0.5])).toEqual([{ id: 4, at: [0.5, 0.5] }]);
  });

  it('keeps a style when the place is reset, and drops an entry that says nothing', () => {
    const both = moveSpot(styleSpot([], 4, 'cards'), 4, [0.5, 0.5]);
    expect(resetSpot(both, 4)).toEqual([{ id: 4, style: 'cards' }]);
    expect(resetSpot([{ id: 4, at: [0.5, 0.5] }], 4)).toEqual([]);
    expect(styleSpot([{ id: 4, style: 'pins' }], 4, null)).toEqual([]);
  });

  it('forgets photos no longer highlighted', () => {
    expect(keepSpots([{ id: 1, style: 'pins' }, { id: 2, style: 'cards' }], [2])).toEqual([{ id: 2, style: 'cards' }]);
  });
});
