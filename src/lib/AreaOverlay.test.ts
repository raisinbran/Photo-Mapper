// @vitest-environment happy-dom
import { flushSync, type ComponentProps } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import { box, effect } from '../test/reactive.svelte';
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
  margin: '0.5in',
  scale: null,
  bearing: 0,
  included: true,
  revision: 1,
  ...over,
});

/** 100 pixels a degree, x from longitude 0 and y down from latitude 0, shifted by `offset` degrees. */
function host(level = true) {
  const views = new Set<() => void>();
  const state = { moving: false, offset: 0 };
  const h: AreaHost & { state: typeof state; fire: () => void } = {
    state,
    fire: () => views.forEach((cb) => cb()),
    project: (lon, lat) => ({ x: (lon - state.offset) * 100, y: -lat * 100 }),
    unproject: (x, y) => ({ lon: x / 100 + state.offset, lat: -y / 100 }),
    centerLon: () => 0,
    moving: () => state.moving,
    level: () => level,
    makeLevel: vi.fn(),
    onview: (cb) => {
      views.add(cb);
      return () => views.delete(cb);
    },
  };
  return { h };
}

type Props = ComponentProps<typeof AreaOverlay>;
/** Mounts the overlay; `live` changes its host, areas, drawing and busy props after mounting. */
function mountOverlay(props: Partial<Props> = {}) {
  const calls = { onselect: vi.fn(), onchange: vi.fn(), onturn: vi.fn(), ondraw: vi.fn(), oncanceldraw: vi.fn() };
  const live = {
    host: box<AreaHost | null>(props.host === undefined ? host().h : props.host),
    areas: box(props.areas ?? [area(1)]),
    drawing: box(props.drawing ?? false),
    busy: box(props.busy ?? false),
  };
  mounted = render(AreaOverlay, {
    get host() { return live.host.value; },
    get areas() { return live.areas.value; },
    get drawing() { return live.drawing.value; },
    get busy() { return live.busy.value; },
    selectedId: props.selectedId ?? null,
    ...calls,
  } as never);
  return { ...calls, live };
}
const q = (sel: string) => mounted!.target.querySelector(sel) as HTMLElement;
const pointer = (el: Element, type: string, x: number, y: number, pointerId = 1) =>
  el.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, pointerId }));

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

  it('moves the area with the arrow keys from its label, and resizes a fit-to-page one with Alt', () => {
    const calls = mountOverlay();
    const key = (k: string, more: KeyboardEventInit = {}) =>
      q('.tag').dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, ...more }));
    key('ArrowRight', { shiftKey: true });
    expect(calls.onchange.mock.calls[0][1]).toEqual({ west: 1.5, south: -2, east: 3.5, north: -1 });
    key('ArrowRight', { altKey: true });
    expect(calls.onchange.mock.calls[1][1]).toEqual({ west: 1, south: -2, east: 3.1, north: -1 });
    key('ArrowUp', { altKey: true });
    expect(calls.onchange.mock.calls[2][1]).toEqual({ west: 1, south: -1.9, east: 3, north: -1 });
    mounted!.destroy();
    const fixed = mountOverlay({ areas: [area(1, { scale: 480 })] });
    q('.tag').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', altKey: true, bubbles: true }));
    expect(fixed.onchange).not.toHaveBeenCalled();
  });

  it('saves where the pointer was let go, even with no move event before it', () => {
    const calls = mountOverlay();
    const tag = q('.tag');
    pointer(tag, 'pointerdown', 150, 90);
    pointer(tag, 'pointerup', 350, 90);
    expect(calls.onchange.mock.calls[0][1]).toEqual({ west: 3, south: -2, east: 5, north: -1 });
  });

  it('drops a drag, without saving, when the view changes before it is let go', () => {
    const h = host().h;
    const { onchange } = mountOverlay({ host: h });
    const tag = q('.tag');
    pointer(tag, 'pointerdown', 150, 90);
    pointer(tag, 'pointermove', 160, 90);
    h.state.offset = 1;
    h.fire();
    flushSync();
    pointer(q('.tag'), 'pointerup', 160, 90);
    expect(onchange).not.toHaveBeenCalled();
  });

  it('does not tie an effect that moves the map to its own redraw', () => {
    // A map tells of a move at once, so from inside whatever effect moved it.
    const h = host().h;
    mountOverlay({ host: h });
    flushSync();
    let runs = 0;
    const stop = effect(() => {
      runs++;
      h.fire();
    });
    flushSync();
    expect(runs).toBe(1);
    // A later move of the map is the frames' business alone.
    h.fire();
    flushSync();
    expect(runs).toBe(1);
    stop();
  });

  it('starts no drag while the map is moving', () => {
    const h = host().h;
    h.state.moving = true;
    const { onchange, ondraw, live } = mountOverlay({ host: h });
    const tag = q('.tag');
    pointer(tag, 'pointerdown', 150, 90);
    pointer(tag, 'pointerup', 250, 90);
    live.drawing.value = true;
    flushSync();
    pointer(q('.sketch-layer'), 'pointerdown', 300, 100);
    pointer(q('.sketch-layer'), 'pointerup', 100, 300);
    expect(onchange).not.toHaveBeenCalled();
    expect(ondraw).not.toHaveBeenCalled();
  });

  it('lets only the pointer that started a drag move or end it', () => {
    const { onchange } = mountOverlay();
    const tag = q('.tag');
    pointer(tag, 'pointerdown', 150, 90, 1);
    pointer(tag, 'pointerdown', 150, 90, 2);
    pointer(tag, 'pointermove', 450, 90, 2);
    pointer(tag, 'pointerup', 450, 90, 2);
    expect(onchange).not.toHaveBeenCalled();
    pointer(tag, 'lostpointercapture', 150, 90, 2);
    pointer(tag, 'pointerup', 250, 90, 1);
    expect(onchange).toHaveBeenCalledOnce();
    expect(onchange.mock.calls[0][1].west).toBe(2);
  });

  it('drops a drag when its pointer loses capture or is cancelled', () => {
    const { onchange, ondraw, live } = mountOverlay();
    const tag = q('.tag');
    pointer(tag, 'pointerdown', 150, 90);
    pointer(tag, 'lostpointercapture', 150, 90);
    pointer(tag, 'pointerup', 250, 90);
    live.drawing.value = true;
    flushSync();
    const layer = q('.sketch-layer');
    pointer(layer, 'pointerdown', 300, 100);
    pointer(layer, 'pointercancel', 300, 100);
    pointer(layer, 'pointerup', 100, 300);
    expect(onchange).not.toHaveBeenCalled();
    expect(ondraw).not.toHaveBeenCalled();
  });

  it('drops a drag when the areas are read again, the map is replaced or drawing is switched', () => {
    const { onchange, ondraw, live } = mountOverlay();
    pointer(q('.tag'), 'pointerdown', 150, 90);
    live.areas.value = [area(1, { revision: 2 }), area(2)];
    flushSync();
    pointer(q('.tag'), 'pointerup', 250, 90);
    pointer(q('.tag'), 'pointerdown', 150, 90);
    live.host.value = host().h;
    flushSync();
    pointer(q('.tag'), 'pointerup', 250, 90);
    live.drawing.value = true;
    flushSync();
    pointer(q('.sketch-layer'), 'pointerdown', 300, 100);
    live.drawing.value = false;
    live.drawing.value = true;
    flushSync();
    pointer(q('.sketch-layer'), 'pointerup', 100, 300);
    expect(onchange).not.toHaveBeenCalled();
    expect(ondraw).not.toHaveBeenCalled();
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

describe('turned areas', () => {
  it('draws the frame turned, and the turn handle and [ ] keys change the turn', () => {
    // The frame spans (100, 100) to (300, 200), so its middle is (200, 150).
    const { onturn, onchange } = mountOverlay({ areas: [area(1, { bearing: 30 })], selectedId: 1 });
    expect(q('.frame').getAttribute('style')).toContain('rotate(30deg)');
    const handle = q('.turn');
    pointer(handle, 'pointerdown', 200, 80);
    pointer(handle, 'pointermove', 270, 150);
    flushSync();
    expect(q('.frame').getAttribute('style')).toContain('rotate(120deg)');
    pointer(handle, 'pointerup', 270, 150);
    expect(onturn).toHaveBeenLastCalledWith(expect.objectContaining({ id: 1 }), 120);
    q('.tag').dispatchEvent(new KeyboardEvent('keydown', { key: '[', bubbles: true }));
    expect(onturn).toHaveBeenLastCalledWith(expect.objectContaining({ id: 1 }), 25);
    expect(onchange).not.toHaveBeenCalled();
  });
});
