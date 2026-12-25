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
    expect(mounted.target.textContent).not.toContain('+');
    expect(mounted.target.querySelector('.card')?.getAttribute('aria-hidden')).toBe('true');
  });

  it('badges the last picture with the number of photos not pictured', async () => {
    const cache = new ThumbCache(async () => new ArrayBuffer(2));
    mounted = render(ClusterPreview, props(cache, 40));
    await mounted.settle();
    expect(mounted.target.textContent).toContain('40 photos');
    expect(mounted.target.querySelector('.slot:last-child .more')?.textContent).toBe('+37');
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

  it('asks again for a read pushed out by a newer one, and completes it', async () => {
    const gates = new Map<number, () => void>();
    const cache = new ThumbCache(
      (id) => new Promise<ArrayBuffer>((resolve) => gates.set(id, () => resolve(new ArrayBuffer(2)))),
    );
    cache.load(100, null).catch(() => {});
    cache.load(101, null).catch(() => {});
    mounted = render(ClusterPreview, props(cache, 3));
    await mounted.settle();
    // A competing read takes the waiting slot, so the card's first read is pushed out.
    cache.load(200, null).catch(() => {});
    await mounted.settle();
    expect(mounted.target.textContent).not.toContain('No preview');
    gates.get(100)!();
    gates.get(101)!();
    const released = new Set<number>();
    for (let i = 0; i < 12; i++) {
      await mounted.settle();
      for (const id of [1, 2, 3, 200]) {
        if (gates.has(id) && !released.has(id)) {
          released.add(id);
          gates.get(id)!();
        }
      }
    }
    expect(mounted.target.querySelectorAll('img')).toHaveLength(3);
    expect(mounted.target.textContent).not.toContain('No preview');
  });

  it('says a read was never run, not that its preview is missing, when it is pushed out twice', async () => {
    const cache = new ThumbCache(() => new Promise<ArrayBuffer>(() => {}));
    cache.load(100, null).catch(() => {});
    cache.load(101, null).catch(() => {});
    mounted = render(ClusterPreview, props(cache, 3));
    for (let i = 0; i < 3; i++) {
      await mounted.settle();
      cache.load(200 + i, null).catch(() => {});
    }
    await mounted.settle();
    expect(mounted.target.textContent).not.toContain('No preview');
    expect(mounted.target.textContent).toContain('Not loaded');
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

describe('ClusterPreview lifecycle', () => {
  it('a replaced card does not retry its displaced read or disturb the new card', async () => {
    const gates = new Map<number, () => void>();
    const fetched: number[] = [];
    const cache = new ThumbCache((id) => {
      fetched.push(id);
      return new Promise<ArrayBuffer>((resolve) => gates.set(id, () => resolve(new ArrayBuffer(2))));
    });
    cache.load(100, null).catch(() => {});
    cache.load(101, null).catch(() => {});
    const a = render(ClusterPreview, { ...props(cache, 3), items: [{ id: 11, rev: null, label: 'a' }] });
    await a.settle();
    a.destroy();
    mounted = render(ClusterPreview, props(cache, 3));
    await mounted.settle();
    gates.get(100)!();
    gates.get(101)!();
    const released = new Set<number>();
    for (let i = 0; i < 12; i++) {
      await mounted.settle();
      for (const id of [1, 2, 3]) {
        if (gates.has(id) && !released.has(id)) {
          released.add(id);
          gates.get(id)!();
        }
      }
    }
    expect(fetched).not.toContain(11);
    expect(mounted.target.querySelectorAll('img')).toHaveLength(3);
    expect(mounted.target.textContent).not.toContain('Not loaded');
  });

  it('starts no read and makes no address after the cache is cleared with the card gone', async () => {
    const gates = new Map<number, () => void>();
    const fetched: number[] = [];
    const cache = new ThumbCache((id) => {
      fetched.push(id);
      return new Promise<ArrayBuffer>((resolve) => gates.set(id, () => resolve(new ArrayBuffer(2))));
    });
    mounted = render(ClusterPreview, props(cache, 3));
    await mounted.settle();
    mounted.destroy();
    mounted = undefined;
    cache.clear();
    gates.get(1)!();
    await new Promise((r) => setTimeout(r, 0));
    expect(fetched).toEqual([1]);
    expect(URL.createObjectURL).not.toHaveBeenCalled();
  });

  it('does not retry a read whose cache was cleared while the card is still shown', async () => {
    const gates = new Map<number, () => void>();
    const fetched: number[] = [];
    const cache = new ThumbCache((id) => {
      fetched.push(id);
      return new Promise<ArrayBuffer>((resolve) => gates.set(id, () => resolve(new ArrayBuffer(2))));
    });
    mounted = render(ClusterPreview, props(cache, 3));
    await mounted.settle();
    cache.clear();
    gates.get(1)!();
    await mounted.settle();
    await mounted.settle();
    expect(fetched.filter((id) => id === 1)).toHaveLength(1);
    expect(URL.createObjectURL).not.toHaveBeenCalled();
  });
});

describe('foreground priority over automatic loading', () => {
  it('lets a showing card win the single waiting slot against marker loading, then resumes the markers', async () => {
    const { MarkerLoader, loadForMarker } = await import('./thumbMarkers');
    const gates = new Map<number, () => void>();
    const fetched: number[] = [];
    const cache = new ThumbCache((id) => {
      fetched.push(id);
      return new Promise<ArrayBuffer>((resolve) => gates.set(id, () => resolve(new ArrayBuffer(2))));
    });
    // Two older reads hold both slots.
    cache.load(100, null).catch(() => {});
    cache.load(101, null).catch(() => {});
    const changed = vi.fn();
    const loader = new MarkerLoader(cache, loadForMarker(cache), changed);
    // The card is showing before the markers ask: they must not take or evict its waiting read.
    mounted = render(ClusterPreview, props(cache, 3));
    loader.want([30, 31, 32].map((id) => ({ id, rev: null })));
    for (let i = 0; i < 4; i++) await mounted.settle();
    gates.get(100)!();
    gates.get(101)!();
    const released = new Set<number>();
    for (let i = 0; i < 12; i++) {
      await mounted.settle();
      for (const id of [1, 2, 3]) {
        if (gates.has(id) && !released.has(id)) {
          released.add(id);
          gates.get(id)!();
        }
      }
    }
    expect(mounted.target.querySelectorAll('img')).toHaveLength(3);
    expect(mounted.target.textContent).not.toContain('Not loaded');
    expect(fetched.filter((id) => id >= 30 && id < 100)).toEqual([]);
    // With the card gone the cache announces it, and the markers may load.
    const idle = vi.fn();
    cache.onForegroundIdle(idle);
    mounted.destroy();
    mounted = undefined;
    expect(idle).toHaveBeenCalledTimes(1);
    loader.want([30].map((id) => ({ id, rev: null })));
    await new Promise((r) => setTimeout(r, 0));
    expect(fetched).toContain(30);
  });

  it('does not announce idle until the last of several cards is gone', () => {
    const cache = new ThumbCache(async () => new ArrayBuffer(2));
    const idle = vi.fn();
    cache.onForegroundIdle(idle);
    const a = cache.acquireForeground();
    const b = cache.acquireForeground();
    a();
    a();
    expect(idle).not.toHaveBeenCalled();
    b();
    expect(idle).toHaveBeenCalledTimes(1);
    expect(cache.foregroundActive).toBe(false);
  });
});
