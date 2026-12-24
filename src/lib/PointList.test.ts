// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import { render } from '../test/dom';
import PointList from './PointList.svelte';
import PhotoPreview from './PhotoPreview.svelte';
import { api } from './api';
import { ThumbCache } from './thumbCache';
import { MarkerLoader, loadForMarker } from './thumbMarkers';

vi.mock('./api', () => ({ api: { thumbnail: vi.fn(() => new Promise<ArrayBuffer>(() => {})) } }));

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it('a backlog of rows and map pictures leaves the other decode place to the picked photo’s preview', async () => {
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
  // The map's pictures, wired as MapView wires them: its own cache over the same command.
  const cache = new ThumbCache((id) => api.thumbnail(id));
  const markers = new MarkerLoader(cache, loadForMarker(cache), () => {});
  markers.want([101, 102, 103].map((id) => ({ id, rev: 'r' })) as never);
  let preview;
  try {
    await vi.advanceTimersByTimeAsync(500);
    expect(list.target.querySelectorAll('[role="option"]').length).toBeGreaterThan(2);
    expect(api.thumbnail).toHaveBeenCalledTimes(1);
    preview = render(PhotoPreview, { id: 40, rev: 'r', label: 'SYN_40.jpg' });
    flushSync();
    // At once, not behind them: one background read and the preview fill the two places.
    expect(api.thumbnail).toHaveBeenCalledTimes(2);
    expect(api.thumbnail).toHaveBeenLastCalledWith(40);
  } finally {
    markers.stop();
    preview?.destroy();
    list.destroy();
  }
});
