// @vitest-environment happy-dom
import type { ComponentProps } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import AreaOverlay from './AreaOverlay.svelte';
import type { PrintArea } from './api';
import type { AreaHost } from './printAreas';

let mounted: ReturnType<typeof render> | undefined;

const area = (id: number, over: Partial<PrintArea> = {}): PrintArea => ({
  id,
  setId: 1,
  name: `Area ${id}`,
  extent: { west: 1, south: -2, east: 3, north: -1 },
  paper: 'letter',
  landscape: true,
  scale: null,
  included: true,
  revision: 1,
  ...over,
});

/** 100 pixels a degree, x from longitude 0 and y down from latitude 0. */
function host(level = true) {
  let view: (() => void) | null = null;
  const h: AreaHost = {
    project: (lon, lat) => ({ x: lon * 100, y: -lat * 100 }),
    unproject: (x, y) => ({ lon: x / 100, lat: -y / 100 }),
    centerLon: () => 0,
    level: () => level,
    makeLevel: vi.fn(),
    onview: (cb) => {
      view = cb;
      return () => (view = null);
    },
  };
  return { h, moveView: () => view?.() };
}

function mountOverlay(props: Partial<ComponentProps<typeof AreaOverlay>> = {}) {
  const calls = { onselect: vi.fn(), onchange: vi.fn(), ondraw: vi.fn(), oncanceldraw: vi.fn() };
  mounted = render(AreaOverlay, {
    host: host().h,
    areas: [area(1)],
    selectedId: null,
    drawing: false,
    busy: false,
    ...calls,
    ...props,
  });
  return calls;
}
const q = (sel: string) => mounted!.target.querySelector(sel) as HTMLElement;
const pointer = (el: Element, type: string, x: number, y: number) =>
  el.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, pointerId: 1 }));

afterEach(() => {
  mounted?.destroy();
  mounted = undefined;
});

describe('AreaOverlay', () => {
  it('draws each area where the map shows it, numbered in sheet order', () => {
    mountOverlay({ areas: [area(1), area(2, { name: 'South', included: false })] });
    const frames = mounted!.target.querySelectorAll('.frame');
    expect(frames).toHaveLength(2);
    expect((frames[0] as HTMLElement).style.left).toBe('100px');
    expect((frames[0] as HTMLElement).style.width).toBe('200px');
    expect(frames[1].classList.contains('left-out')).toBe(true);
    expect(frames[1].textContent).toContain('2. South');
  });

  it('makes a new area from a box dragged on the map, and ignores a click', () => {
    const calls = mountOverlay({ drawing: true });
    const layer = q('.sketch-layer');
    pointer(layer, 'pointerdown', 100, 100);
    pointer(layer, 'pointerup', 103, 102);
    expect(calls.ondraw).not.toHaveBeenCalled();
    pointer(layer, 'pointerdown', 300, 100);
    pointer(layer, 'pointermove', 100, 300);
    pointer(layer, 'pointerup', 100, 300);
    expect(calls.ondraw).toHaveBeenCalledWith({ west: 1, south: -3, east: 3, north: -1 });
  });

  it('moves an area dragged by its label, and leaves one that was only clicked', () => {
    const calls = mountOverlay();
    const tag = q('.tag');
    pointer(tag, 'pointerdown', 150, 90);
    pointer(tag, 'pointerup', 150, 90);
    expect(calls.onselect).toHaveBeenCalledWith(1);
    expect(calls.onchange).not.toHaveBeenCalled();
    pointer(tag, 'pointerdown', 150, 90);
    pointer(tag, 'pointermove', 250, 190);
    pointer(tag, 'pointerup', 250, 190);
    expect(calls.onchange).toHaveBeenCalledWith(expect.objectContaining({ id: 1 }), {
      west: 2,
      south: -3,
      east: 4,
      north: -2,
    });
  });

  it('resizes a fit-to-page area by its corner, but offers no corners at a fixed scale', () => {
    const calls = mountOverlay({ selectedId: 1 });
    const corner = q('.handle.se');
    pointer(corner, 'pointerdown', 300, 200);
    pointer(corner, 'pointermove', 400, 300);
    pointer(corner, 'pointerup', 400, 300);
    expect(calls.onchange.mock.calls[0][1]).toEqual({ west: 1, south: -3, east: 4, north: -1 });
    mounted!.destroy();
    mountOverlay({ selectedId: 1, areas: [area(1, { scale: 480 })] });
    expect(mounted!.target.querySelector('.handle')).toBeNull();
  });

  it('moves the area with the arrow keys from its label', () => {
    const calls = mountOverlay();
    q('.tag').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', shiftKey: true, bubbles: true }));
    expect(calls.onchange.mock.calls[0][1]).toEqual({ west: 1.5, south: -2, east: 3.5, north: -1 });
  });

  it('changes nothing while a change is being saved', () => {
    const calls = mountOverlay({ busy: true });
    const tag = q('.tag');
    pointer(tag, 'pointerdown', 150, 90);
    pointer(tag, 'pointermove', 250, 190);
    pointer(tag, 'pointerup', 250, 190);
    tag.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    expect(calls.onchange).not.toHaveBeenCalled();
  });

  it('hides the frames and offers to turn the map while it is turned or tilted', () => {
    const { h } = host(false);
    mountOverlay({ host: h });
    expect(mounted!.target.querySelector('.frame')).toBeNull();
    [...mounted!.target.querySelectorAll('button')].find((b) => b.textContent?.includes('north-up'))!.click();
    expect(h.makeLevel).toHaveBeenCalledOnce();
  });

  it('stops drawing on Esc', () => {
    const calls = mountOverlay({ drawing: true });
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(calls.oncanceldraw).toHaveBeenCalledOnce();
  });
});
