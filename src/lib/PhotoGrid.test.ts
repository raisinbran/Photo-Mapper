// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import { render } from '../test/dom';
import PhotoGrid from './PhotoGrid.svelte';
import PhotoPreview from './PhotoPreview.svelte';
import { noSelection } from './photoSelect';
import { api } from './api';

vi.mock('./api', () => ({ api: { thumbnail: vi.fn(() => new Promise<ArrayBuffer>(() => {})) } }));

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it('a grid of waiting tiles leaves the other decode place to the picked photo’s preview', async () => {
  const items = Array.from({ length: 50 }, (_, i) => ({ id: i + 1, label: `SYN_${i + 1}.jpg`, lat: 1, lon: 1, rev: 'r', missing: false }));
  const grid = render(PhotoGrid, {
    items: items as never,
    flagged: new SvelteSet<number>(),
    selection: noSelection,
    onchange: () => {},
    onactivate: () => {},
  });
  let preview;
  try {
    await vi.advanceTimersByTimeAsync(500);
    expect(grid.target.querySelectorAll('[role="option"]').length).toBeGreaterThan(1);
    expect(api.thumbnail).toHaveBeenCalledTimes(1);
    preview = render(PhotoPreview, { id: 40, rev: 'r', label: 'SYN_40.jpg' });
    flushSync();
    expect(api.thumbnail).toHaveBeenCalledTimes(2);
    expect(api.thumbnail).toHaveBeenLastCalledWith(40);
  } finally {
    preview?.destroy();
    grid.destroy();
  }
});
