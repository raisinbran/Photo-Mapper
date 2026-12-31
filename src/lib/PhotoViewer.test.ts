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

/** The picture's zoom and shift, read from its style. */
const view = (box: HTMLElement) => {
  const m = /translate\((-?[\d.]+)px, (-?[\d.]+)px\) scale\(([\d.]+)\)/.exec(box.querySelector('img')!.style.transform)!;
  return { x: Number(m[1]), y: Number(m[2]), zoom: Number(m[3]) };
};

it('zooms by wheel, buttons and keys within 1 and 8, pans by dragging, and starts each photo whole', async () => {
  vi.mocked(api.thumbnail).mockResolvedValueOnce(new ArrayBuffer(2));
  const { target: box, destroy } = render(PhotoViewer, props(7));
  await vi.advanceTimersByTimeAsync(0);
  flushSync();
  const stage = box.querySelector('.stage') as HTMLElement;
  const dialog = box.querySelector('[role="dialog"]') as HTMLElement;
  const zoomIn = box.querySelector('[aria-label="Zoom in"]') as HTMLButtonElement;
  const zoomOut = box.querySelector('[aria-label="Zoom out"]') as HTMLButtonElement;
  // Whole at first: nothing to zoom out of, and a drag moves nothing.
  expect(zoomOut.getAttribute('aria-disabled')).toBe('true');
  stage.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: 10, clientY: 10 }));
  stage.dispatchEvent(new MouseEvent('pointermove', { bubbles: true, clientX: 50, clientY: 50 }));
  flushSync();
  expect(view(box)).toEqual({ x: 0, y: 0, zoom: 1 });

  zoomIn.click();
  flushSync();
  expect(view(box).zoom).toBeCloseTo(1.5);
  expect(zoomOut.getAttribute('aria-disabled')).toBe('false');
  // The wheel zooms in on a negative delta and out on a positive one, and keeps the page from scrolling.
  const wheel = new WheelEvent('wheel', { deltaY: -300, cancelable: true });
  stage.dispatchEvent(wheel);
  flushSync();
  expect(wheel.defaultPrevented).toBe(true);
  expect(view(box).zoom).toBeGreaterThan(1.5);
  stage.dispatchEvent(new WheelEvent('wheel', { deltaY: 300 }));
  flushSync();
  expect(view(box).zoom).toBeCloseTo(1.5);
  // Dragging moves the picture by the distance dragged.
  stage.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: 10, clientY: 10 }));
  stage.dispatchEvent(new MouseEvent('pointermove', { bubbles: true, clientX: 40, clientY: 25 }));
  stage.dispatchEvent(new MouseEvent('pointerup', { bubbles: true }));
  stage.dispatchEvent(new MouseEvent('pointermove', { bubbles: true, clientX: 99, clientY: 99 }));
  flushSync();
  expect(view(box)).toMatchObject({ x: 30, y: 15 });
  // The keys zoom, and 0 puts the whole photo back and the shift with it.
  dialog.dispatchEvent(new KeyboardEvent('keydown', { key: '+', bubbles: true }));
  flushSync();
  expect(view(box).zoom).toBeCloseTo(2.25);
  dialog.dispatchEvent(new KeyboardEvent('keydown', { key: '0', bubbles: true }));
  flushSync();
  expect(view(box)).toEqual({ x: 0, y: 0, zoom: 1 });
  // Never past 8, where the button greys out and says why.
  for (let i = 0; i < 12; i++) zoomIn.click();
  flushSync();
  expect(view(box).zoom).toBe(8);
  expect(zoomIn.getAttribute('aria-disabled')).toBe('true');
  dialog.dispatchEvent(new KeyboardEvent('keydown', { key: '-', bubbles: true }));
  flushSync();
  expect(view(box).zoom).toBeCloseTo(8 / 1.5);
  for (let i = 0; i < 12; i++) zoomOut.click();
  flushSync();
  expect(view(box)).toEqual({ x: 0, y: 0, zoom: 1 });
  destroy();
});
