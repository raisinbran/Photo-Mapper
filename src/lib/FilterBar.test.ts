// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import FilterBar from './FilterBar.svelte';
import { noFilters, type Filters } from './filters';
import type { PhotoGroup } from './api';
import type { Bounds } from './geo';

const groups: PhotoGroup[] = [
  { id: 1, kind: 'project', name: 'Site A', photoIds: [], drawingIds: [] },
  { id: 2, kind: 'tag', name: 'Damage', photoIds: [], drawingIds: [] },
  { id: 3, kind: 'tag', name: 'Roof', photoIds: [], drawingIds: [] },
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
    button('More filters').click();
    await m.settle();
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
    expect(m.target.textContent).toContain('Photos need every chosen tag.');
    button('Clear').focus();
    button('Clear').click();
    await m.settle();
    expect(filters.value).toEqual(noFilters);
    expect(button('Roof').getAttribute('aria-pressed')).toBe('false');
    // Clear takes itself away, so focus goes to the first filter instead of the page.
    expect(button('Clear')).toBeUndefined();
    expect(document.activeElement).toBe(m.target.querySelector('input[type="search"]'));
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

it('searches file names and sets a map area from the camera as it is now', async () => {
  const filters = box<Filters>({ ...noFilters });
  const camera = box<Bounds | string>('The map is still moving. Use it as the area once it stops.');
  const onshowarea = vi.fn();
  const m = render(FilterBar, {
    get filters() { return filters.value; },
    set filters(f: Filters) { filters.value = f; },
    takearea: () => camera.value,
    cameras: [], matched: 0, total: 3, onshowarea,
  } as never);
  const button = (t: string) => [...m.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === t);
  try {
    button('More filters')!.click();
    await m.settle();
    const search = m.target.querySelector<HTMLInputElement>('input[type="search"]')!;
    search.value = 'IMG_00';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    await m.settle();
    expect(filters.value.search).toBe('IMG_00');
    // A moving map is refused and the filter is left as it was.
    button('Use map view as area')!.click();
    await m.settle();
    expect(filters.value.area).toBeNull();
    expect(m.target.querySelector('[role="alert"]')?.textContent).toContain('still moving');
    camera.value = { west: 170, south: 0, east: 190, north: 20 };
    button('Use map view as area')!.click();
    await m.settle();
    expect(filters.value.area).toEqual({ west: 170, south: 0, east: 190, north: 20 });
    expect(m.target.querySelector('[role="alert"]')).toBeNull();
    expect(document.activeElement).toBe(button('Remove area'));
    expect(m.target.textContent).toContain('Photos without a location are hidden.');
    button('Show area')!.click();
    expect(onshowarea).toHaveBeenCalledWith({ west: 170, south: 0, east: 190, north: 20 });
    button('Remove area')!.click();
    await m.settle();
    expect(filters.value.area).toBeNull();
    expect(document.activeElement).toBe(button('Use map view as area'));
    button('Clear')!.click();
    await m.settle();
    expect(filters.value).toEqual(noFilters);
  } finally {
    m.destroy();
  }
});

it('offers no area without a map', async () => {
  const m = render(FilterBar, { filters: { ...noFilters }, cameras: [], matched: 0, total: 0 } as never);
  try {
    [...m.target.querySelectorAll('button')].find((x) => x.textContent?.trim() === 'More filters')!.click();
    await m.settle();
    const b = [...m.target.querySelectorAll('button')].find((x) => x.textContent?.trim() === 'Use map view as area')!;
    expect(b.disabled).toBe(true);
  } finally {
    m.destroy();
  }
});

it('keeps all but the name search folded away, and says how many folded filters are on', async () => {
  const filters = box<Filters>({ ...noFilters });
  const m = render(FilterBar, {
    get filters() { return filters.value; },
    set filters(f: Filters) { filters.value = f; },
    cameras: ['Cam'], matched: 0, total: 3, groups,
  } as never);
  const more = () => m.target.querySelector<HTMLButtonElement>('button[aria-controls$="-more"]')!;
  try {
    // Folded at first, so a small window still shows the photo list (issue 185).
    expect(more().getAttribute('aria-expanded')).toBe('false');
    expect(m.target.querySelector('input[type="search"]')).not.toBeNull();
    expect(m.target.querySelector('input[type="date"]')).toBeNull();
    expect(m.target.querySelector('[aria-label^="Tags"]')).toBeNull();
    more().click();
    await m.settle();
    expect(more().getAttribute('aria-expanded')).toBe('true');
    expect(m.target.querySelectorAll('.dates input[type="date"]')).toHaveLength(2);
    // An empty date box shows the chosen format as its hint.
    const boxes = () => [...m.target.querySelectorAll<HTMLInputElement>('.dates input[type="text"]')];
    expect(boxes().map((b) => [b.value, b.placeholder])).toEqual([['', 'YYYY/MM/DD'], ['', 'YYYY/MM/DD']]);
    filters.value = { ...filters.value, camera: 'Cam', from: '2024-01-01', tags: [2, 3], search: 'IMG' };
    await m.settle();
    expect(boxes().map((b) => b.value)).toEqual(['2024/01/01', '']);
    more().click();
    await m.settle();
    // The name search is always in view, so only the folded filters count.
    expect(more().textContent?.trim()).toBe('More filters (3 on)');
    expect(m.target.querySelector('input[type="date"]')).toBeNull();
  } finally {
    m.destroy();
  }
});

it('starts unfolded when a folded filter is already on', () => {
  const m = render(FilterBar, {
    filters: { ...noFilters, undated: 'only' }, cameras: [], matched: 0, total: 0,
  } as never);
  try {
    const more = m.target.querySelector('button[aria-controls$="-more"]')!;
    expect(more.getAttribute('aria-expanded')).toBe('true');
    expect(more.textContent?.trim()).toBe('More filters (1 on)');
  } finally {
    m.destroy();
  }
});

it('does not count kept From and To dates while "No date" shows only undated photos', () => {
  const m = render(FilterBar, {
    filters: { ...noFilters, undated: 'only', from: '2024-01-01', to: '2024-02-01' }, cameras: [], matched: 0, total: 0,
  } as never);
  try {
    // applyFilters ignores the dates in this mode, so only "No date" itself is on.
    expect(m.target.querySelector('button[aria-controls$="-more"]')!.textContent?.trim()).toBe('More filters (1 on)');
  } finally {
    m.destroy();
  }
});
