import { describe, expect, it } from 'vitest';
import { defaultItems, pageItems, today } from './pageItems';

const now = new Date(2026, 0, 5, 23, 30);

describe('page items', () => {
  it('add only the photo count to start', () => {
    expect(pageItems(defaultItems(), now)).toEqual({ count: true, dateRange: false, printed: null, revised: null, notes: null, caption: null, logos: [], logoSize: 'medium', places: { count: 'left', dateRange: 'left', printed: 'left', revised: 'left' }, pictures: true, photoPages: false, highlights: [], highlightStyle: 'off', highlightSide: 'right', keepClear: true, highlightSpots: [], dateFormat: 'YYYY/MM/DD' });
  });

  it("send the computer's own date as the print date, and typed items as they are", () => {
    expect(today(now)).toBe('2026-01-05');
    const items = { ...defaultItems(), printDate: true, revised: '2025-12-20', caption: 'North lot', notes: 'Grid north', corner: 'topRight' as const };
    expect(pageItems(items, now)).toMatchObject({ printed: '2026-01-05', revised: '2025-12-20', caption: 'North lot', notes: { text: 'Grid north', corner: 'topRight' } });
    expect(pageItems({ ...items, caption: '  \n ' }, now).caption).toBeNull();
    expect(pageItems({ ...items, logos: ['', 'right', 'left'], logoVersion: 2 }, now).logos).toEqual([
      { slot: 1, side: 'right', version: 2 },
      { slot: 2, side: 'left', version: 2 },
    ]);
  });
});

describe('highlights', () => {
  it('go to the composer with their style, side and keep-clear choice', () => {
    const items = { ...defaultItems(), highlights: [4, 9], highlightStyle: 'cards' as const, highlightSide: 'top' as const, keepClear: false };
    const sent = pageItems(items, new Date(2026, 11, 30));
    expect([sent.highlights, sent.highlightStyle, sent.highlightSide, sent.keepClear]).toEqual([[4, 9], 'cards', 'top', false]);
    expect(pageItems(defaultItems()).highlightStyle).toBe('off');
  });
});
