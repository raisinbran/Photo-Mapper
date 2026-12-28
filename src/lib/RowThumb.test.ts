// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { render } from '../test/dom';
import RowThumb from './RowThumb.svelte';
import { ThumbCache } from './thumbCache';

beforeEach(() => {
  vi.useFakeTimers();
  URL.createObjectURL = () => 'blob:row';
  URL.revokeObjectURL = () => {};
});
afterEach(() => vi.useRealTimers());

it('asks once more after a failed read, in the same row', async () => {
  const fetch = vi.fn().mockRejectedValueOnce('busy').mockResolvedValue(new ArrayBuffer(2));
  const m = render(RowThumb, { cache: new ThumbCache(fetch), id: 1, rev: 'r' });
  try {
    flushSync();
    await vi.advanceTimersByTimeAsync(100);
    expect(m.target.querySelector('img')).toBeNull();
    await vi.advanceTimersByTimeAsync(2000);
    flushSync();
    expect(m.target.querySelector('img')?.getAttribute('src')).toBe('blob:row');
  } finally {
    m.destroy();
  }
});

it('gives up after the second failure', async () => {
  const fetch = vi.fn().mockRejectedValue('gone');
  const m = render(RowThumb, { cache: new ThumbCache(fetch), id: 1, rev: 'r' });
  try {
    flushSync();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(fetch).toHaveBeenCalledTimes(2);
  } finally {
    m.destroy();
  }
});
