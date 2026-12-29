// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { render } from '../test/dom';
import PhotoViewer, { SETTLE_MS } from './PhotoViewer.svelte';
import { api } from './api';

vi.mock('./api', () => ({ api: { thumbnail: vi.fn(() => new Promise<ArrayBuffer>(() => {})), photoView: vi.fn() } }));

const photoView = vi.mocked(api.photoView);
const props = (id: number) => ({
  photo: { id, label: `SYN_${id}.jpg`, lat: 1, lon: 1, rev: 'r', missing: false } as never,
  onstep: () => {},
  onshow: () => {},
  onclose: () => {},
});

beforeEach(() => {
  vi.useFakeTimers();
  URL.createObjectURL = vi.fn(() => 'blob:view');
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => vi.useRealTimers());

it('reads in full only a photo that is stayed on, and never two at once', async () => {
  const release: (() => void)[] = [];
  photoView.mockImplementation(() => new Promise<ArrayBuffer>((resolve) => release.push(() => resolve(new ArrayBuffer(2)))));

  // Passed by before it settles: nothing is read.
  const passed = render(PhotoViewer, props(1));
  flushSync();
  passed.destroy();
  await vi.advanceTimersByTimeAsync(SETTLE_MS);
  expect(photoView).not.toHaveBeenCalled();

  const first = render(PhotoViewer, props(2));
  flushSync();
  await vi.advanceTimersByTimeAsync(SETTLE_MS);
  const next = render(PhotoViewer, props(3));
  flushSync();
  await vi.advanceTimersByTimeAsync(SETTLE_MS);
  expect(photoView.mock.calls).toEqual([[2]]);
  release[0]();
  await vi.advanceTimersByTimeAsync(0);
  expect(photoView.mock.calls).toEqual([[2], [3]]);
  release[1]();
  first.destroy();
  next.destroy();
});
