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
  const sel = box(selected);
  const onapply = vi.fn(async (_k: string, _id: number, photoIds: number[]) => photoIds.length - 1);
  const m = render(OrganizeBar, {
    groups,
    get listed() { return ids.value; },
    get selectedId() { return sel.value; },
    onapply,
    onmanage: vi.fn(),
  } as never);
  const button = (text: string) => [...m.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;
  const choose = (label: string, value: string) => {
    const s = m.target.querySelector<HTMLSelectElement>(`select[aria-label="${label}"]`)!;
    s.value = value;
    s.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const text = () => m.target.textContent ?? '';
  return { ...m, ids, sel, onapply, button, choose, text };
}

it('shows what the selected photo is in and changes only that photo, at once', async () => {
  const m = bar(5);
  try {
    expect(m.text()).toContain('Projects: Site A.');
    expect(m.text()).toContain('Tags: Damage.');
    m.choose('Project or tag', 'tag:2');
    m.button('Remove').click();
    await m.settle();
    expect(m.onapply).toHaveBeenCalledWith('tag', 2, [5], false);
    expect(m.text()).toContain('Removed 0 photos from tag "Damage". 1 photo was not in it.');
    expect(document.activeElement).toBe(m.button('Remove'));
  } finally {
    m.destroy();
  }
});

it('never widens Selected photo to the list when the selection goes', async () => {
  for (const listed of [[5, 6, 7], [6]]) {
    const m = bar(5, listed.includes(5) ? listed : [5, ...listed]);
    try {
      m.sel.value = null;
      m.ids.value = listed;
      await m.settle();
      expect(m.target.querySelector<HTMLSelectElement>('select[aria-label="Which photos"]')!.value).toBe('selected');
      expect(m.button('Add').disabled).toBe(true);
      expect(m.text()).toContain('Select a photo in the list');
      m.button('Add').click();
      await m.settle();
      expect(m.onapply).not.toHaveBeenCalled();
    } finally {
      m.destroy();
    }
  }
});

it('does not change a selected photo that is not listed, such as one outside the map view', () => {
  const m = bar(9, [5, 6]);
  try {
    expect(m.button('Add').disabled).toBe(true);
    expect(m.button('Remove').disabled).toBe(true);
  } finally {
    m.destroy();
  }
});

it('always asks before changing the listed photos, even one', async () => {
  const m = bar(null, [6]);
  try {
    m.choose('Which photos', 'listed');
    await m.settle();
    m.button('Add').click();
    await m.settle();
    expect(m.onapply).not.toHaveBeenCalled();
    const question = m.target.querySelector('[role="status"]')!;
    expect(question.textContent).toContain('Add the 1 listed photo to project "Site A"?');
    expect(m.target.querySelector('[aria-labelledby="organize-question"]')).not.toBeNull();
    expect(document.activeElement?.textContent?.trim()).toBe('Add');
    m.button('Add').click();
    await m.settle();
    expect(m.onapply).toHaveBeenCalledWith('project', 1, [6], true);
    expect(m.text()).toContain('Added 0 photos to project "Site A". 1 photo was already in it.');
  } finally {
    m.destroy();
  }
});

it('cancels the question when the list changes, even to the same count', async () => {
  const m = bar(null);
  try {
    m.choose('Which photos', 'listed');
    await m.settle();
    m.button('Remove').click();
    await m.settle();
    expect(m.text()).toContain('Remove the 3 listed photos from project "Site A"?');
    expect(document.activeElement?.textContent?.trim()).toBe('Cancel');
    m.ids.value = [5, 6, 8];
    await m.settle();
    expect(m.text()).not.toContain('listed photos from');
    m.button('Remove').click();
    await m.settle();
    m.button('Remove').click();
    await m.settle();
    expect(m.onapply).toHaveBeenCalledWith('project', 1, [5, 6, 8], false);
  } finally {
    m.destroy();
  }
});

it('Escape and Cancel close the question and return to the button that opened it', async () => {
  const m = bar(null);
  try {
    m.choose('Which photos', 'listed');
    await m.settle();
    m.button('Add').click();
    await m.settle();
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await m.settle();
    expect(m.text()).not.toContain('listed photos to');
    expect(document.activeElement).toBe(m.button('Add'));
    expect(m.onapply).not.toHaveBeenCalled();
  } finally {
    m.destroy();
  }
});

it('moves focus to the photo choice when the question it was in goes away', async () => {
  const m = bar(null);
  try {
    m.choose('Which photos', 'listed');
    await m.settle();
    m.button('Remove').click();
    await m.settle();
    expect(document.activeElement?.textContent?.trim()).toBe('Cancel');
    m.ids.value = [5, 6];
    await m.settle();
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Which photos');
  } finally {
    m.destroy();
  }
});

it('moves focus to the photo choice when the change leaves the button it came from disabled', async () => {
  const m = bar(5);
  m.onapply.mockImplementationOnce(async () => {
    m.sel.value = null;
    return 1;
  });
  try {
    m.button('Remove').click();
    await m.settle();
    await m.settle();
    expect(m.button('Remove').disabled).toBe(true);
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Which photos');
  } finally {
    m.destroy();
  }
});

it('leaves focus where the person moved it during a slow change', async () => {
  const m = bar(5);
  const elsewhere = document.body.appendChild(document.createElement('button'));
  let finish = (_n: number) => {};
  m.onapply.mockImplementationOnce(() => new Promise<number>((r) => (finish = r)));
  try {
    m.button('Add').click();
    await m.settle();
    elsewhere.focus();
    finish(1);
    await m.settle();
    await m.settle();
    expect(m.text()).toContain('Added 1 photo');
    expect(document.activeElement).toBe(elsewhere);
  } finally {
    elsewhere.remove();
    m.destroy();
  }
});

it('leaves focus on a picker in the bar that the person moved to during a slow change', async () => {
  for (const name of ['Project or tag', 'Which photos']) {
    const m = bar(5);
    let finish = (_n: number) => {};
    m.onapply.mockImplementationOnce(() => new Promise<number>((r) => (finish = r)));
    try {
      m.button('Add').focus();
      m.button('Add').click();
      await m.settle();
      const picker = m.target.querySelector<HTMLSelectElement>(`[aria-label="${name}"]`)!;
      picker.focus();
      finish(1);
      await m.settle();
      await m.settle();
      expect(m.text()).toContain('Added 1 photo');
      expect(document.activeElement).toBe(picker);
    } finally {
      m.destroy();
    }
  }
});

it('brings focus back to the bar when the change took it away', async () => {
  const m = bar(5);
  let finish = (_n: number) => {};
  m.onapply.mockImplementationOnce(() => new Promise<number>((r) => (finish = r)));
  try {
    m.button('Add').focus();
    m.button('Add').click();
    await m.settle();
    (document.activeElement as HTMLElement | null)?.blur();
    finish(1);
    await m.settle();
    await m.settle();
    expect(document.activeElement).toBe(m.button('Add'));
  } finally {
    m.destroy();
  }
});

it('allows 10,000 listed photos and refuses more', async () => {
  const m = bar(null, Array.from({ length: 10_000 }, (_, i) => i + 1));
  try {
    m.choose('Which photos', 'listed');
    await m.settle();
    m.button('Add').click();
    await m.settle();
    expect(m.text()).toContain('Add the 10000 listed photos');
    m.ids.value = Array.from({ length: 10_001 }, (_, i) => i + 1);
    await m.settle();
    m.button('Add').click();
    await m.settle();
    expect(m.onapply).not.toHaveBeenCalled();
    expect(m.text()).toContain('Filter the list to 10,000 or fewer');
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
