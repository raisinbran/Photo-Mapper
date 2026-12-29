import { describe, expect, it } from 'vitest';
import { noFilters } from './filters';
import { defaultItems } from './pageItems';
import { captureView, viewFilters, viewItems } from './sheetView';

describe('what a sheet set remembers', () => {
  it('comes back as it was, with the set’s project as the project filter', () => {
    const filters = { ...noFilters, search: 'roof', tags: [2], from: '2026-01-01', project: 9 };
    const items = { ...defaultItems(), printDate: true, logos: ['right' as const, '' as const, 'left' as const], notes: 'N', logoSize: 'large' as const, logoVersion: 3 };
    const view = captureView('North', filters, 'usgs', false, items);
    expect(view.filters).not.toHaveProperty('project');
    expect(viewFilters(view, 4, noFilters)).toEqual({ ...filters, project: 4 });
    expect(viewItems(view, { ...defaultItems(), logoVersion: 3 })).toEqual(items);
  });

  it('leaves the filters alone for a set with nothing saved and no project', () => {
    const now = { ...noFilters, search: 'x' };
    expect(viewFilters(null, null, now)).toBe(now);
    expect(viewFilters(null, 7, now)).toEqual({ ...now, project: 7 });
  });
});
