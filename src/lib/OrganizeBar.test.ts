// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import OrganizeBar from './OrganizeBar.svelte';
import type { PhotoGroup } from './api';

const groups: PhotoGroup[] = [
  { id: 1, kind: 'project', name: 'Site A', photoIds: [5] },
  { id: 2, kind: 'tag', name: 'Damage', photoIds: [5, 6] },
];

function bar(selected: number | null, listed = [5, 6, 7]) {
  const ids = box(listed);
  const onapply = vi.fn(async (_k: string, _id: number, photoIds: number[]) => photoIds.length - 1);
  const onmanage = vi.fn();
  const m = render(OrganizeBar, {
    groups,
    get listed() { return ids.value; },
    selectedId: selected,
    onapply,
    onmanage,
  } as never);
  const button = (text: string) => [...m.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;
  const choose = (label: string, value: string) => {
    const s = m.target.querySelector<HTMLSelectElement>(`select[aria-label="${label}"]`)!;
    s.value = value;
    s.dispatchEvent(new Event('change', { bubbles: true }));
  };
  return { ...m, ids, onapply, onmanage, button, choose };
}

it('shows what the selected photo is in and changes it at once', async () => {
  const m = bar(5);
  try {
    expect(m.target.textContent).toContain('Projects: Site A.');
    expect(m.target.textContent).toContain('Tags: Damage.');
    m.choose('Project or tag', 'tag:2');
    m.button('Remove').click();
    await m.settle();
    expect(m.onapply).toHaveBeenCalledWith('tag', 2, [5], false);
    expect(m.target.textContent).toContain('Removed 0 photos from tag "Damage". 1 photo was not in it.');
  } finally {
    m.destroy();
  }
});

it('asks before changing the listed photos, and a list change cancels the question', async () => {
  const m = bar(null);
  try {
    m.button('Add').click();
    await m.settle();
    expect(m.onapply).not.toHaveBeenCalled();
    expect(m.target.textContent).toContain('Add the 3 listed photos to project "Site A"?');
    m.ids.value = [5, 6];
    await m.settle();
    expect(m.target.textContent).not.toContain('listed photos to');
    m.button('Add').click();
    await m.settle();
    m.button('Add').click();
    await m.settle();
    expect(m.onapply).toHaveBeenCalledWith('project', 1, [5, 6], true);
    expect(m.target.textContent).toContain('Added 1 photo to project "Site A". 1 photo was already in it.');
  } finally {
    m.destroy();
  }
});

it('refuses more photos than one change may touch', async () => {
  const m = bar(null, Array.from({ length: 10_001 }, (_, i) => i + 1));
  try {
    m.button('Add').click();
    await m.settle();
    expect(m.onapply).not.toHaveBeenCalled();
    expect(m.target.textContent).toContain('Filter the list to 10,000 or fewer');
  } finally {
    m.destroy();
  }
});

it('reports a refused change as nothing changed', async () => {
  const m = bar(5);
  m.onapply.mockRejectedValueOnce('That project no longer exists.');
  try {
    m.button('Add').click();
    await m.settle();
    expect(m.target.querySelector('[role="alert"]')?.textContent).toContain('Nothing was changed: That project no longer exists.');
  } finally {
    m.destroy();
  }
});
