// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import HoverPreview from './HoverPreview.svelte';
import { ThumbCache } from './thumbCache';

let mounted: ReturnType<typeof render> | undefined;
beforeEach(() => {
  URL.createObjectURL = vi.fn(() => 'blob:x');
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => {
  mounted?.destroy();
  mounted = undefined;
});
const props = (cache: ThumbCache) => ({ cache, id: 1, rev: null, label: 'IMG_1', shared: 1, x: 5, y: 5, below: false });

describe('HoverPreview', () => {
  it('shows the picture, and "No preview" only for a file that cannot be read', async () => {
    mounted = render(HoverPreview, props(new ThumbCache(async () => new ArrayBuffer(2))));
    await mounted.settle();
    expect(mounted.target.querySelector('img')).not.toBeNull();
    mounted.destroy();
    mounted = render(HoverPreview, props(new ThumbCache(async () => Promise.reject('gone'))));
    await mounted.settle();
    expect(mounted.target.textContent).toContain('No preview');
  });

  it('does not call a read pushed out by newer ones a missing preview', async () => {
    const cache = new ThumbCache(() => new Promise<ArrayBuffer>(() => {}));
    cache.load(100, null).catch(() => {});
    cache.load(101, null).catch(() => {});
    mounted = render(HoverPreview, props(cache));
    for (let i = 0; i < 3; i++) {
      await mounted.settle();
      cache.load(200 + i, null).catch(() => {});
    }
    await mounted.settle();
    expect(mounted.target.textContent).not.toContain('No preview');
    expect(mounted.target.textContent).toContain('Not loaded');
  });

  it('holds automatic loading back while it shows and lets it resume when it goes', async () => {
    const cache = new ThumbCache(async () => new ArrayBuffer(2));
    const idle = vi.fn();
    cache.onForegroundIdle(idle);
    mounted = render(HoverPreview, props(cache));
    expect(cache.foregroundActive).toBe(true);
    mounted.destroy();
    mounted = undefined;
    expect(cache.foregroundActive).toBe(false);
    expect(idle).toHaveBeenCalledTimes(1);
  });

  it('reports to the hover timer when the picture is ready, and when there is no picture', async () => {
    const cache = new ThumbCache(async () => new ArrayBuffer(2));
    const onshown = vi.fn();
    const onnone = vi.fn();
    mounted = render(HoverPreview, { ...props(cache), onshown, onnone });
    await mounted.settle();
    mounted.target.querySelector('img')!.dispatchEvent(new Event('load'));
    await vi.waitFor(() => expect(onshown).toHaveBeenCalledWith(1, false, expect.any(Number)));
    mounted.destroy();
    // The same picture again comes from memory.
    mounted = render(HoverPreview, { ...props(cache), onshown, onnone });
    await mounted.settle();
    mounted.target.querySelector('img')!.dispatchEvent(new Event('load'));
    await vi.waitFor(() => expect(onshown).toHaveBeenLastCalledWith(1, true, expect.any(Number)));
    mounted.destroy();
    mounted = render(HoverPreview, { ...props(cache), shared: 3, onshown, onnone });
    await mounted.settle();
    expect(onnone).toHaveBeenCalledWith(1);
    mounted.destroy();
    mounted = render(HoverPreview, { ...props(new ThumbCache(async () => Promise.reject('gone'))), id: 2, onshown, onnone });
    await mounted.settle();
    expect(onnone).toHaveBeenLastCalledWith(2);
    expect(onshown).toHaveBeenCalledTimes(2);
  });

  it('reports a picture that fails to decode as no picture, not as a timed sample', async () => {
    const decode = vi
      .spyOn(HTMLImageElement.prototype, 'decode')
      .mockImplementation(() => Promise.reject(new Error('cannot decode')));
    try {
      const onshown = vi.fn();
      const onnone = vi.fn();
      mounted = render(HoverPreview, { ...props(new ThumbCache(async () => new ArrayBuffer(2))), onshown, onnone });
      await mounted.settle();
      mounted.target.querySelector('img')!.dispatchEvent(new Event('load'));
      await vi.waitFor(() => expect(onnone).toHaveBeenCalledWith(1));
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      expect(onshown).not.toHaveBeenCalled();
    } finally {
      decode.mockRestore();
    }
  });

  it('falls back to "No preview" and reports no picture when the picture fails to load', async () => {
    const onshown = vi.fn();
    const onnone = vi.fn();
    mounted = render(HoverPreview, { ...props(new ThumbCache(async () => new ArrayBuffer(2))), onshown, onnone });
    await mounted.settle();
    mounted.target.querySelector('img')!.dispatchEvent(new Event('error'));
    await mounted.settle();
    expect(onnone).toHaveBeenCalledTimes(1);
    expect(onnone).toHaveBeenCalledWith(1);
    expect(onshown).not.toHaveBeenCalled();
    expect(mounted.target.querySelector('img')).toBeNull();
    expect(mounted.target.textContent).toContain('No preview');
  });
});
