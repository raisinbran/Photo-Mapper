// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import RemovePhotos from './RemovePhotos.svelte';

function panel(selected: number | null, listed = [5, 6, 7], blocked = false) {
  const ids = box(listed);
  const sel = box(selected);
  const stop = box(blocked);
  const onremove = vi.fn(async (_photoIds: number[]) => {});
  const m = render(RemovePhotos, {
    get listed() { return ids.value; },
    get selectedId() { return sel.value; },
    get blocked() { return stop.value; },
    onremove,
  } as never);
  const button = (text: string) => [...m.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;
  const which = () => m.target.querySelector<HTMLSelectElement>('select[aria-label="Which photos to remove"]')!;
  const choose = (value: string) => {
    which().value = value;
    which().dispatchEvent(new Event('change', { bubbles: true }));
  };
  const text = () => m.target.textContent ?? '';
  return { ...m, ids, sel, stop, onremove, button, which, choose, text };
}

it('asks first, says the files stay, and removes only the selected photo', async () => {
  const m = panel(6);
  try {
    m.button('Remove from library…').click();
    await m.settle();
    expect(m.onremove).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(m.which());
    expect(m.which().value).toBe('selected');
    expect(m.text()).toContain('Remove 1 photo from the library?');
    expect(m.text()).toContain('The files on your disk are not changed or deleted.');
    m.button('Remove').click();
    await m.settle();
    expect(m.onremove).toHaveBeenCalledWith([6]);
    expect(m.target.querySelector('[data-confirm]')).toBeNull();
    expect(document.activeElement).toBe(m.button('Remove from library…'));
  } finally {
    m.destroy();
  }
});

it('removes the listed photos only when the person chooses them', async () => {
  const m = panel(null);
  try {
    m.button('Remove from library…').click();
    await m.settle();
    expect(m.button('Remove').disabled).toBe(true);
    expect(m.text()).toContain('Select a photo in the list, or choose the listed photos.');
    m.choose('listed');
    await m.settle();
    expect(m.text()).toContain('Remove 3 photos from the library?');
    m.button('Remove').click();
    await m.settle();
    expect(m.onremove).toHaveBeenCalledWith([5, 6, 7]);
  } finally {
    m.destroy();
  }
});

it('closes the question without removing anything when the list or selection changes', async () => {
  for (const change of ['list', 'selection'] as const) {
    const m = panel(5);
    try {
      m.button('Remove from library…').click();
      await m.settle();
      m.choose('listed');
      if (change === 'list') m.ids.value = [5, 6];
      else m.sel.value = 6;
      await m.settle();
      expect(m.target.querySelector('[data-confirm]')).toBeNull();
      expect(m.text()).toContain('The list changed, so nothing was removed.');
      expect(m.onremove).not.toHaveBeenCalled();
      expect(document.activeElement).toBe(m.button('Remove from library…'));
    } finally {
      m.destroy();
    }
  }
});

it('a reload with the same photos does not close the question', async () => {
  const m = panel(5);
  try {
    m.button('Remove from library…').click();
    await m.settle();
    m.ids.value = [5, 6, 7];
    await m.settle();
    expect(m.button('Remove')).toBeDefined();
    expect(m.text()).not.toContain('The list changed');
  } finally {
    m.destroy();
  }
});

it('Escape and Cancel close the question; a running job blocks removal', async () => {
  const m = panel(5);
  try {
    m.button('Remove from library…').click();
    await m.settle();
    m.which().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await m.settle();
    expect(m.target.querySelector('[data-confirm]')).toBeNull();
    expect(document.activeElement).toBe(m.button('Remove from library…'));
    m.button('Remove from library…').click();
    await m.settle();
    m.stop.value = true;
    await m.settle();
    expect(m.button('Remove').disabled).toBe(true);
    m.button('Cancel').click();
    await m.settle();
    expect(m.button('Remove from library…').disabled).toBe(true);
    expect(m.onremove).not.toHaveBeenCalled();
  } finally {
    m.destroy();
  }
});

it('leaves focus where the person moved it during a slow removal', async () => {
  const m = panel(5);
  const elsewhere = document.body.appendChild(document.createElement('button'));
  let finish = () => {};
  m.onremove.mockImplementationOnce(() => new Promise<void>((r) => (finish = r)));
  try {
    m.button('Remove from library…').click();
    await m.settle();
    m.button('Remove').click();
    await m.settle();
    elsewhere.focus();
    finish();
    await m.settle();
    await m.settle();
    expect(m.target.querySelector('[data-confirm]')).toBeNull();
    expect(document.activeElement).toBe(elsewhere);
  } finally {
    elsewhere.remove();
    m.destroy();
  }
});

it('leaves focus alone when the list changes and the person is elsewhere', async () => {
  const m = panel(5);
  const elsewhere = document.body.appendChild(document.createElement('button'));
  try {
    m.button('Remove from library…').click();
    await m.settle();
    elsewhere.focus();
    m.ids.value = [5, 6];
    await m.settle();
    expect(m.text()).toContain('The list changed, so nothing was removed.');
    expect(document.activeElement).toBe(elsewhere);
  } finally {
    elsewhere.remove();
    m.destroy();
  }
});

it('allows exactly 10,000 listed photos', async () => {
  const m = panel(null, Array.from({ length: 10_000 }, (_, i) => i + 1));
  try {
    m.button('Remove from library…').click();
    await m.settle();
    m.choose('listed');
    await m.settle();
    expect(m.text()).toContain('Remove 10000 photos from the library?');
    expect(m.button('Remove').disabled).toBe(false);
  } finally {
    m.destroy();
  }
});

it('refuses more than 10,000 listed photos before asking the library', async () => {
  const m = panel(null, Array.from({ length: 10_001 }, (_, i) => i + 1));
  try {
    m.button('Remove from library…').click();
    await m.settle();
    m.choose('listed');
    await m.settle();
    expect(m.text()).toContain('Filter the list to 10,000 or fewer.');
    expect(m.button('Remove').disabled).toBe(true);
  } finally {
    m.destroy();
  }
});
