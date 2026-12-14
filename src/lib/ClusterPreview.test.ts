// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import ClusterPreview from './ClusterPreview.svelte';
import { ThumbCache } from './thumbCache';

let mounted: ReturnType<typeof render> | undefined;
let n = 0;

beforeEach(() => {
  n = 0;
  URL.createObjectURL = vi.fn(() => `blob:${++n}`);
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => {
  mounted?.destroy();
  mounted = undefined;
});

const items = [1, 2, 3].map((id) => ({ id, rev: null, label: `IMG_${id}` }));
const props = (cache: ThumbCache, count: number) => ({ cache, items, count, x: 50, y: 60, below: false });

describe('ClusterPreview', () => {
  it('shows the count and one picture per photo, and hides itself from assistive technology', async () => {
    const cache = new ThumbCache(async () => new ArrayBuffer(2));
    mounted = render(ClusterPreview, props(cache, 3));
    await mounted.settle();
    expect(mounted.target.querySelectorAll('img')).toHaveLength(3);
    expect(mounted.target.textContent).toContain('3 photos');
    expect(mounted.target.textContent).not.toContain('more not shown');
    expect(mounted.target.querySelector('.card')?.getAttribute('aria-hidden')).toBe('true');
  });

  it('says how many photos are not pictured', async () => {
    const cache = new ThumbCache(async () => new ArrayBuffer(2));
    mounted = render(ClusterPreview, props(cache, 40));
    await mounted.settle();
    expect(mounted.target.textContent).toContain('40 photos, 37 more not shown');
  });

  it('marks a photo whose preview cannot be read without hiding the others', async () => {
    const cache = new ThumbCache(async (id) => {
      if (id === 2) throw new Error('missing');
      return new ArrayBuffer(2);
    });
    mounted = render(ClusterPreview, props(cache, 3));
    await mounted.settle();
    expect(mounted.target.querySelectorAll('img')).toHaveLength(2);
    expect(mounted.target.textContent).toContain('No preview');
  });
});
