// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import FilterBar from './FilterBar.svelte';
import { noFilters, type Filters } from './filters';
import type { PhotoGroup } from './api';

const groups: PhotoGroup[] = [
  { id: 1, kind: 'project', name: 'Site A', photoIds: [] },
  { id: 2, kind: 'tag', name: 'Damage', photoIds: [] },
  { id: 3, kind: 'tag', name: 'Roof', photoIds: [] },
];

it('filters by project and tags, and Clear removes them too', async () => {
  const filters = box<Filters>({ ...noFilters });
  const m = render(FilterBar, {
    get filters() { return filters.value; },
    set filters(f: Filters) { filters.value = f; },
    cameras: [], matched: 0, total: 3, groups,
  } as never);
  const button = (t: string) => [...m.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === t)!;
  try {
    const project = m.target.querySelector('option[value="none"]')!.parentElement as HTMLSelectElement;
    project.value = 'none';
    project.dispatchEvent(new Event('change', { bubbles: true }));
    expect(filters.value.project).toBe('none');
    project.value = '1';
    project.dispatchEvent(new Event('change', { bubbles: true }));
    button('Damage').click();
    button('Roof').click();
    await m.settle();
    expect(filters.value).toMatchObject({ project: 1, tags: [2, 3] });
    expect(button('Roof').getAttribute('aria-pressed')).toBe('true');
    expect(m.target.textContent).toContain('A photo needs every chosen tag.');
    button('Clear').click();
    await m.settle();
    expect(filters.value).toEqual(noFilters);
    expect(button('Roof').getAttribute('aria-pressed')).toBe('false');
  } finally {
    m.destroy();
  }
});

it('offers no project or tag controls before there are any', () => {
  const m = render(FilterBar, { filters: { ...noFilters }, cameras: [], matched: 0, total: 0 } as never);
  try {
    expect(m.target.textContent).not.toContain('Project');
    expect(m.target.querySelector('[aria-label^="Tags"]')).toBeNull();
  } finally {
    m.destroy();
  }
});
