// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import { render } from '../test/dom';
import PointList from './PointList.svelte';
import PhotoPreview from './PhotoPreview.svelte';
import { api } from './api';

vi.mock('./api', () => ({ api: { thumbnail: vi.fn(() => new Promise<ArrayBuffer>(() => {})) } }));

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it('a backlog of rows leaves the other decode place to the picked photo’s preview', async () => {
  const items = Array.from({ length: 50 }, (_, i) => ({ id: i + 1, label: `SYN_${i + 1}.jpg`, lat: 1, lon: 1, rev: 'r', missing: false }));
  const list = render(PointList, {
    items: items as never,
    flagged: new SvelteSet<number>(),
    selectedId: null,
    onselect: () => {},
    onactivate: () => {},
    label: 'Photos',
    pictures: true,
  });
  let preview;
  try {
    await vi.advanceTimersByTimeAsync(500);
    expect(list.target.querySelectorAll('[role="option"]').length).toBeGreaterThan(2);
    expect(api.thumbnail).toHaveBeenCalledTimes(1);
    preview = render(PhotoPreview, { id: 40, rev: 'r', label: 'SYN_40.jpg' });
    flushSync();
    // At once, not behind the rows: one row read and the preview fill the two places.
    expect(api.thumbnail).toHaveBeenCalledTimes(2);
    expect(api.thumbnail).toHaveBeenLastCalledWith(40);
  } finally {
    preview?.destroy();
    list.destroy();
  }
});
