// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import RemovePhotos from './RemovePhotos.svelte';

function panel(selected: number[], blocked = false) {
  const ids = box(selected);
  const stop = box(blocked);
  const onremove = vi.fn(async (_photoIds: number[]) => {});
  const m = render(RemovePhotos, {
    get ids() { return ids.value; },
    get blocked() { return stop.value; },
    onremove,
  } as never);
  const button = (text: string) => [...m.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;
  const text = () => m.target.textContent ?? '';
  return { ...m, ids, stop, onremove, button, text };
}

async function ask(m: ReturnType<typeof panel>) {
  m.button('Remove…').click();
  await m.settle();
}

it('asks first, says the files stay, and removes exactly the selected photos', async () => {
  const m = panel([5, 6]);
  try {
    await ask(m);
    expect(m.onremove).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(m.button('Cancel'));
    expect(m.text()).toContain('Remove 2 photos from the library?');
    expect(m.text()).toContain('Your files stay on your disk.');
    m.button('Remove').click();
    await m.settle();
    expect(m.onremove).toHaveBeenCalledWith([5, 6]);
    expect(m.target.querySelector('[data-confirm]')).toBeNull();
    expect(document.activeElement).toBe(m.button('Remove…'));
  } finally {
    m.destroy();
  }
});

it('closes the question without removing anything when the selection changes', async () => {
  const m = panel([5, 6]);
  try {
    await ask(m);
    m.ids.value = [5];
    await m.settle();
    expect(m.target.querySelector('[data-confirm]')).toBeNull();
    expect(m.text()).toContain('The selection changed, so nothing was removed.');
    expect(m.onremove).not.toHaveBeenCalled();
  } finally {
    m.destroy();
  }
});

it('a reload with the same selection does not close the question', async () => {
  const m = panel([5]);
  try {
    await ask(m);
    m.ids.value = [5];
    await m.settle();
    expect(m.button('Remove')).toBeDefined();
  } finally {
    m.destroy();
  }
});

it('Escape and Cancel close the question; a running job blocks removal', async () => {
  const m = panel([5]);
  try {
    await ask(m);
    m.button('Cancel').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await m.settle();
    expect(m.target.querySelector('[data-confirm]')).toBeNull();
    expect(document.activeElement).toBe(m.button('Remove…'));
    await ask(m);
    m.stop.value = true;
    await m.settle();
    expect(m.button('Remove').disabled).toBe(true);
    m.button('Cancel').click();
    await m.settle();
    expect(m.button('Remove…').disabled).toBe(true);
    expect(m.onremove).not.toHaveBeenCalled();
  } finally {
    m.destroy();
  }
});

it('leaves focus where the person moved it during a slow removal', async () => {
  const m = panel([5]);
  const elsewhere = document.body.appendChild(document.createElement('button'));
  let finish = () => {};
  m.onremove.mockImplementationOnce(() => new Promise<void>((r) => (finish = r)));
  try {
    await ask(m);
    m.button('Remove').click();
    await m.settle();
    elsewhere.focus();
    finish();
    await m.settle();
    await m.settle();
    expect(document.activeElement).toBe(elsewhere);
  } finally {
    elsewhere.remove();
    m.destroy();
  }
});

it('using anything else puts the question away without removing anything', async () => {
  const m = panel([5, 6]);
  const elsewhere = document.body.appendChild(document.createElement('button'));
  try {
    await ask(m);
    // As the keyboard presses a button: a click with no pointerdown.
    elsewhere.click();
    await m.settle();
    expect(m.target.querySelector('[data-confirm]')).toBeNull();
    expect(m.onremove).not.toHaveBeenCalled();
  } finally {
    elsewhere.remove();
    m.destroy();
  }
});

it('stays open while the photos are being removed', async () => {
  const m = panel([5]);
  const elsewhere = document.body.appendChild(document.createElement('button'));
  let finish = () => {};
  m.onremove.mockImplementationOnce(() => new Promise<void>((r) => (finish = r)));
  try {
    await ask(m);
    m.button('Remove').click();
    await m.settle();
    elsewhere.click();
    await m.settle();
    expect(m.text()).toContain('Removing…');
    finish();
    await m.settle();
  } finally {
    elsewhere.remove();
    m.destroy();
  }
});

it('refuses more than 10,000 photos before asking the library', async () => {
  const m = panel(Array.from({ length: 10_001 }, (_, i) => i + 1));
  try {
    await ask(m);
    expect(m.text()).toContain('Select 10,000 or fewer.');
    expect(m.button('Remove').disabled).toBe(true);
  } finally {
    m.destroy();
  }
});
