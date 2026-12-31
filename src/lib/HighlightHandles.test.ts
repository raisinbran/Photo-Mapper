// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import HighlightHandles from './HighlightHandles.svelte';

// A page 600 x 400 points shown at 1.5 pixels to the point inside a host at the window's origin.
function setup() {
  const host = document.createElement('div');
  const img = document.createElement('img');
  host.append(img);
  document.body.append(host);
  host.getBoundingClientRect = () => ({ left: 0, top: 0, width: 900, height: 600 }) as DOMRect;
  img.getBoundingClientRect = () => ({ left: 0, top: 0, width: 900, height: 600 }) as DOMRect;
  return img;
}

it('moves a frame with the arrow keys and puts it back with Backspace', async () => {
  const img = setup();
  const onmove = vi.fn();
  const onreset = vi.fn();
  const m = render(HighlightHandles, {
    img,
    frames: [{ id: 7, rect: [100, 100, 100, 100], byHand: false }],
    mapBox: [0, 0, 600, 400],
    widthPt: 600,
    heightPt: 400,
    onmove,
    onreset,
  } as never);
  try {
    await m.settle();
    const handle = m.target.querySelector<HTMLElement>('[role="button"]')!;
    expect(handle.style.left).toBe('150px');
    expect(handle.style.width).toBe('150px');
    handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    // The frame's centre was 150 of 600 points across; one step is 6 points.
    const [id, at] = onmove.mock.calls[0];
    expect(id).toBe(7);
    expect(at[0]).toBeCloseTo((150 + 6) / 600, 6);
    expect(at[1]).toBeCloseTo(1 - 150 / 400, 6);
    handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'Backspace', bubbles: true }));
    expect(onreset).toHaveBeenCalledWith(7);
  } finally {
    m.destroy();
  }
});
