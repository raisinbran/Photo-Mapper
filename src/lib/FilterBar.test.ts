// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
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

it('searches file names and sets a map area from the view, separate from moving the map', async () => {
  const filters = box<Filters>({ ...noFilters });
  const view = box<{ west: number; south: number; east: number; north: number } | null>(null);
  const onshowarea = vi.fn();
  const m = render(FilterBar, {
    get filters() { return filters.value; },
    set filters(f: Filters) { filters.value = f; },
    get view() { return view.value; },
    cameras: [], matched: 0, total: 3, onshowarea,
  } as never);
  const button = (t: string) => [...m.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === t);
  try {
    const search = m.target.querySelector<HTMLInputElement>('input[type="search"]')!;
    search.value = 'IMG_00';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    await m.settle();
    expect(filters.value.search).toBe('IMG_00');
    expect(button('Use map view as area')!.disabled).toBe(true);
    view.value = { west: 170, south: 0, east: 190, north: 20 };
    await m.settle();
    button('Use map view as area')!.click();
    await m.settle();
    expect(filters.value.area).toEqual({ west: 170, south: 0, east: 190, north: 20 });
    // Moving the map afterwards leaves the area as it was set.
    view.value = { west: 0, south: 0, east: 1, north: 1 };
    await m.settle();
    expect(filters.value.area).toEqual({ west: 170, south: 0, east: 190, north: 20 });
    expect(m.target.textContent).toContain('Photos without a location are left out');
    button('Show area')!.click();
    expect(onshowarea).toHaveBeenCalledWith({ west: 170, south: 0, east: 190, north: 20 });
    button('Remove area')!.click();
    await m.settle();
    expect(filters.value.area).toBeNull();
    button('Clear')!.click();
    await m.settle();
    expect(filters.value).toEqual(noFilters);
  } finally {
    m.destroy();
  }
});
