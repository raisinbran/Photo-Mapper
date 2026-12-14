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

  it('loads a card whose predecessor still holds both read slots and a waiting read', async () => {
    const gates = new Map<number, () => void>();
    const fetched: number[] = [];
    const cache = new ThumbCache((id) => {
      fetched.push(id);
      return new Promise<ArrayBuffer>((resolve) => gates.set(id, () => resolve(new ArrayBuffer(2))));
    });
    // The previous card: two reads running and one waiting.
    const old = [100, 101, 102].map((id) => cache.load(id, null));
    old[2].catch(() => {});
    mounted = render(ClusterPreview, props(cache, 3));
    gates.get(100)!();
    gates.get(101)!();
    const released = new Set<number>();
    for (let i = 0; i < 8; i++) {
      await mounted.settle();
      for (const id of [1, 2, 3]) {
        if (gates.has(id) && !released.has(id)) {
          released.add(id);
          gates.get(id)!();
        }
      }
    }
    await mounted.settle();
    expect(mounted.target.querySelectorAll('img')).toHaveLength(3);
    expect(mounted.target.textContent).not.toContain('No preview');
  });

  it('does not call a read pushed out by a newer one a missing preview', async () => {
    const cache = new ThumbCache(() => new Promise<ArrayBuffer>(() => {}));
    cache.load(100, null).catch(() => {});
    cache.load(101, null).catch(() => {});
    mounted = render(ClusterPreview, props(cache, 3));
    await mounted.settle();
    cache.load(200, null).catch(() => {});
    await mounted.settle();
    expect(mounted.target.textContent).not.toContain('No preview');
  });

  it('schedules nothing more once the card is gone', async () => {
    const gates = new Map<number, () => void>();
    const fetched: number[] = [];
    const cache = new ThumbCache((id) => {
      fetched.push(id);
      return new Promise<ArrayBuffer>((resolve) => gates.set(id, () => resolve(new ArrayBuffer(2))));
    });
    mounted = render(ClusterPreview, props(cache, 3));
    await mounted.settle();
    expect(fetched).toEqual([1]);
    mounted.destroy();
    mounted = undefined;
    gates.get(1)!();
    await new Promise((r) => setTimeout(r, 0));
    expect(fetched).toEqual([1]);
  });
});
