// @vitest-environment happy-dom
import { describe, expect, it, vi } from 'vitest';
import { buildThumbElement, thumbShift } from './thumbElement';
import { HoverTracker } from './hover';

describe('buildThumbElement', () => {
  const handlers = () => ({ enter: vi.fn(), leave: vi.fn(), select: vi.fn() });

  it('reports hover enter and leave and a click, and hides itself from assistive technology', () => {
    const h = handlers();
    const { el, img } = buildThumbElement('blob:a', h);
    expect(img.getAttribute('src')).toBe('blob:a');
    expect(el.getAttribute('aria-hidden')).toBe('true');
    el.dispatchEvent(new MouseEvent('mouseenter'));
    el.dispatchEvent(new MouseEvent('mouseleave'));
    el.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(h.enter).toHaveBeenCalledTimes(1);
    expect(h.leave).toHaveBeenCalledTimes(1);
    expect(h.select).toHaveBeenCalledTimes(1);
  });

  it('keeps a click from reaching the map beneath', () => {
    const parent = document.createElement('div');
    const onParent = vi.fn();
    parent.addEventListener('click', onParent);
    const { el } = buildThumbElement('blob:a', handlers());
    parent.append(el);
    el.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(onParent).not.toHaveBeenCalled();
  });
});

describe('thumbShift', () => {
  it('is the whole worlds between the stored and the drawn longitude', () => {
    expect(thumbShift(-179.9999, 180.0001)).toBe(360);
    expect(thumbShift(10, 10)).toBe(0);
  });
});

describe('hover card for a picture', () => {
  it('shows again when the same photo is reached from its picture instead of its dot', () => {
    const show = vi.fn();
    const t = new HoverTracker(show, vi.fn());
    t.move(1, 0);
    t.move(1, 0);
    t.move(1, 0, 56);
    expect(show.mock.calls.map((c) => c[0])).toEqual([
      { id: 1, shift: 0, lift: 0 },
      { id: 1, shift: 0, lift: 56 },
    ]);
  });
});
