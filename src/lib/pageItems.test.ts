import { describe, expect, it } from 'vitest';
import { defaultItems, pageItems, today } from './pageItems';

const now = new Date(2026, 0, 5, 23, 30);

describe('page items', () => {
  it('add only the photo count to start', () => {
    expect(pageItems(defaultItems(), now)).toEqual({ count: true, dateRange: false, printed: null, revised: null, caption: null, logo: null, places: { count: 'left', dateRange: 'left', printed: 'left', revised: 'left' }, pictures: true, dateFormat: 'YYYY/MM/DD' });
  });

  it("send the computer's own date as the print date, and typed items as they are", () => {
    expect(today(now)).toBe('2026-01-05');
    const items = { ...defaultItems(), printDate: true, revised: '2025-12-20', caption: 'North lot', corner: 'topRight' as const };
    expect(pageItems(items, now)).toMatchObject({ printed: '2026-01-05', revised: '2025-12-20', caption: { text: 'North lot', corner: 'topRight' } });
    expect(pageItems({ ...items, caption: '  \n ' }, now).caption).toBeNull();
    expect(pageItems({ ...items, logo: 'right', logoVersion: 2 }, now).logo).toEqual({ side: 'right', version: 2 });
  });
});
