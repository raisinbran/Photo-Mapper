<script lang="ts">
  import { untrack } from 'svelte';
  import { tooltip } from './tooltip';
  import type { Extent, PrintArea } from './api';
  import {
    extentOf,
    MIN_DRAW_PX,
    halfTurn,
    rectOf,
    resizedTurned,
    shapedBox,
    shapeOf,
    shifted,
    type AreaHost,
    type Handle,
    type PageSettings,
    type Pt,
    type Rect,
  } from './printAreas';

  let {
    host,
    areas,
    selectedId,
    drawing,
    next,
    busy,
    onselect,
    onchange,
    onturn,
    ondraw,
    oncanceldraw,
  }: {
    host: AreaHost | null;
    /** The chosen set's areas in sheet order. */
    areas: PrintArea[];
    selectedId: number | null;
    /** Whether a drag on the map draws a new area instead of moving the map. */
    drawing: boolean;
    /** The page a new area is for: its frame has this map window's shape. */
    next: PageSettings;
    /** While a change is being saved, frames can't be moved. */
    busy: boolean;
    onselect: (id: number) => void;
    /** `sized` says the box changed size, not just place. */
    onchange: (area: PrintArea, extent: Extent, sized: boolean) => void;
    onturn: (area: PrintArea, bearing: number) => void;
    ondraw: (extent: Extent) => void;
    oncanceldraw: () => void;
  } = $props();

  /**
   * A drag is a box on screen read against the camera it started with, so anything that could
   * change what that box means ends it without saving: the view moving or resizing, another map,
   * the areas being read again, drawing switched, or a change being saved.
   */
  type Drag = { pointer: number; id: number; handle: Handle | 'move'; from: Pt; start: Rect; rect: Rect };
  type Sketch = { pointer: number; from: Pt; to: Pt };
  let drag = $state<Drag | null>(null);
  let sketch = $state<Sketch | null>(null);
  /** A drag of the turn handle: `from` is the pointer's direction from the frame's middle. */
  type Twist = { pointer: number; id: number; middle: Pt; from: number; start: number; bearing: number };
  let twist = $state<Twist | null>(null);
  let layer = $state<HTMLDivElement>();
  /** Where the pointer is while placing, so the frame to be placed follows it. */
  let hover = $state<Pt | null>(null);

  function cancel() {
    drag = null;
    sketch = null;
    twist = null;
  }

  /** A pointer lost or cancelled ends its own drag, never another one. */
  function lose(e: PointerEvent) {
    if (drag?.pointer === e.pointerId || sketch?.pointer === e.pointerId || twist?.pointer === e.pointerId) cancel();
  }

  // Bumped on every view change so the frames follow the map.
  let tick = $state(0);
  let level = $state(true);
  $effect(() => {
    if (!host) return;
    const h = host;
    // Untracked: the map calls this at once from inside whatever effect moved it, and reading
    // `tick` there would tie that effect to the redraw it causes, round and round.
    const update = () =>
      untrack(() => {
        cancel();
        tick++;
        level = h.level();
      });
    update();
    return h.onview(update);
  });

  $effect(() => {
    void host;
    void areas;
    void drawing;
    void busy;
    untrack(cancel);
    untrack(() => (hover = null));
  });

  /** A new drag starts only with no other under way, on a settled map, with nothing being saved. */
  const canStart = (e: PointerEvent) => e.button === 0 && !drag && !sketch && !twist && !busy && !!host && !host.moving();

  const rects = $derived.by(() => {
    void tick;
    if (!host || !level) return new Map<number, Rect>();
    const h = host;
    return new Map(areas.map((a) => [a.id, rectOf(a.extent, h)]));
  });

  function point(e: PointerEvent): Pt {
    const box = layer!.getBoundingClientRect();
    return { x: e.clientX - box.left, y: e.clientY - box.top };
  }

  function grab(e: PointerEvent, a: PrintArea, handle: Handle | 'move') {
    if (e.button !== 0) return;
    onselect(a.id);
    const start = rects.get(a.id);
    if (!canStart(e) || !start) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    drag = { pointer: e.pointerId, id: a.id, handle, from: point(e), start, rect: start };
  }

  function follow(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointer) return;
    const p = point(e);
    const dx = p.x - drag.from.x;
    const dy = p.y - drag.from.y;
    const turn = areas.find((x) => x.id === drag!.id)?.bearing ?? 0;
    drag.rect =
      drag.handle === 'move' ? shifted(drag.start, dx, dy) : resizedTurned(drag.start, drag.handle, dx, dy, turn, MIN_DRAW_PX, ratioOf(drag.id));
  }

  /** The shape an area's page gives it, which resizing keeps. */
  function ratioOf(id: number): number | undefined {
    const a = areas.find((x) => x.id === id);
    return a && shapeOf(a);
  }

  /** Ends only the drag this pointer started, and saves the box where the pointer was let go. */
  function release(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointer) return;
    follow(e);
    const d = drag;
    drag = null;
    if (!host) return;
    const a = areas.find((x) => x.id === d.id);
    const same = d.rect.x === d.start.x && d.rect.y === d.start.y && d.rect.w === d.start.w && d.rect.h === d.start.h;
    if (a && !same) onchange(a, extentOf(d.rect, host), d.handle !== 'move');
  }

  /**
   * Arrow keys move the frame 10 pixels, or 50 with Shift. With Alt (Option on a Mac) they move
   * the right and bottom edges instead, resizing a fit-to-page frame.
   */
  function nudge(e: KeyboardEvent, a: PrintArea) {
    const step = e.shiftKey ? 50 : 10;
    const by: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    if ((e.key === '[' || e.key === ']') && !busy && !drag && !sketch && !twist) {
      e.preventDefault();
      onselect(a.id);
      onturn(a, halfTurn(a.bearing + (e.key === '[' ? -TURN_STEP : TURN_STEP)));
      return;
    }
    const d = by[e.key];
    const r = rects.get(a.id);
    if (!d || !r || !host || busy || drag || sketch || host.moving()) return;
    e.preventDefault();
    onselect(a.id);
    if (e.altKey) {
      const ratio = shapeOf(a);
      onchange(a, extentOf(resizedTurned(r, 'se', d[0] || d[1] * ratio, d[1] || d[0] / ratio, a.bearing, MIN_DRAW_PX, ratio), host), true);
    } else {
      onchange(a, extentOf(shifted(r, d[0], d[1]), host), false);
    }
  }

  /** Which way the pointer is from `middle`, in degrees clockwise. */
  const direction = (p: Pt, middle: Pt) => (Math.atan2(p.y - middle.y, p.x - middle.x) * 180) / Math.PI;

  function grabTurn(e: PointerEvent, a: PrintArea) {
    const r = rects.get(a.id);
    if (!canStart(e) || !r) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    const middle = { x: r.x + r.w / 2, y: r.y + r.h / 2 };
    twist = { pointer: e.pointerId, id: a.id, middle, from: direction(point(e), middle), start: a.bearing, bearing: a.bearing };
  }

  /** Follows the turn in whole degrees; Shift holds it to steps. */
  function followTurn(e: PointerEvent) {
    if (!twist || e.pointerId !== twist.pointer) return;
    const by = direction(point(e), twist.middle) - twist.from;
    if (by === 0) return;
    const to = twist.start + by;
    twist.bearing = halfTurn(e.shiftKey ? Math.round(to / TURN_STEP) * TURN_STEP : Math.round(to));
  }

  function releaseTurn(e: PointerEvent) {
    if (!twist || e.pointerId !== twist.pointer) return;
    followTurn(e);
    const t = twist;
    twist = null;
    const a = areas.find((x) => x.id === t.id);
    if (a && t.bearing !== t.start) onturn(a, t.bearing);
  }

  /** The frame a click would place: the page's shape across two fifths of the view. */
  function ghost(p: Pt): Rect | null {
    if (!layer) return null;
    const ratio = shapeOf(next);
    const view = layer.getBoundingClientRect();
    const w = 0.4 * Math.min(view.width, view.height * ratio) || 200;
    return { x: p.x - w / 2, y: p.y - w / ratio / 2, w, h: w / ratio };
  }

  /** A short drag places the frame under the pointer; a longer one sizes it, upright or wide as dragged. */
  function placed(s: Sketch): Rect | null {
    const [w, h] = [Math.abs(s.to.x - s.from.x), Math.abs(s.to.y - s.from.y)];
    if (w < MIN_DRAW_PX && h < MIN_DRAW_PX) return ghost(s.to);
    return shapedBox(s.from, s.to, shapeOf({ ...next, landscape: w >= h }));
  }

  const preview = $derived.by(() => {
    void tick;
    if (sketch) return placed(sketch);
    return hover ? ghost(hover) : null;
  });

  function startSketch(e: PointerEvent) {
    if (!canStart(e)) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    const p = point(e);
    sketch = { pointer: e.pointerId, from: p, to: p };
  }

  function growSketch(e: PointerEvent) {
    if (sketch && e.pointerId === sketch.pointer) sketch.to = point(e);
    else if (!sketch) hover = point(e);
  }

  function endSketch(e: PointerEvent) {
    if (!sketch || e.pointerId !== sketch.pointer) return;
    growSketch(e);
    const s = sketch;
    sketch = null;
    const r = host && placed(s);
    if (!host || !r) return;
    ondraw(extentOf(r, host));
  }

  function onkey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    if (sketch || drag || twist) cancel();
    else if (drawing) oncanceldraw();
  }

  const HANDLES: Handle[] = ['nw', 'ne', 'sw', 'se', 'n', 's', 'e', 'w'];
  const EDGES = [['top', 'n'], ['right', 'e'], ['bottom', 's'], ['left', 'w']] as const;

  /** The wheel over a frame zooms the map under it, as it does everywhere else. */
  function wheel(e: WheelEvent) {
    const canvas = document.elementsFromPoint?.(e.clientX, e.clientY).find((el) => el.classList.contains('maplibregl-canvas'));
    if (!canvas) return;
    e.preventDefault();
    canvas.dispatchEvent(new WheelEvent('wheel', e));
  }
  const TURN_STEP = 5;
  const style = (r: Rect, turn = 0) =>
    `left:${r.x}px;top:${r.y}px;width:${r.w}px;height:${r.h}px${turn ? `;transform:rotate(${turn}deg)` : ''}`;
</script>

<svelte:window onkeydown={onkey} />

<div class="overlay" bind:this={layer}>
  {#if !level}
    <div class="note" role="status">
      <p>Areas show only while the map faces north and is flat.</p>
      <button class="btn" onclick={() => host?.makeLevel()}>Turn north-up</button>
    </div>
  {:else}
    {#each areas as a, i (a.id)}
      {@const r = drag?.id === a.id ? drag.rect : rects.get(a.id)}
      {#if r}
        <div
          class="frame"
          class:chosen={a.id === selectedId}
          class:left-out={!a.included}
          style={style(r, twist?.id === a.id ? twist.bearing : a.bearing)}
        >
          <!-- The chosen area works as a crop box does: drag inside to move it, its
               edges and corners to resize it. -->
          {#if a.id === selectedId}
            <div class="inside" role="presentation" onpointerdown={(e) => grab(e, a, 'move')} onpointermove={follow} onpointerup={release} onpointercancel={lose}
              onlostpointercapture={lose} onwheel={wheel}></div>
          {/if}
          {#each EDGES as [edge, side] (edge)}
            {@const sizes = a.id === selectedId}
            <div class="edge {edge}" class:sizes role="presentation" onpointerdown={(e) => grab(e, a, sizes ? side : 'move')} onpointermove={follow} onpointerup={release} onpointercancel={lose}
              onlostpointercapture={lose} onwheel={wheel}></div>
          {/each}
          <button
            class="tag"
            aria-pressed={a.id === selectedId}
            aria-label={`Area ${i + 1}, ${a.name}${a.included ? '' : ', left out'}. Arrow keys move it; Alt with arrow keys resizes it; [ and ] turn it.`}
            onpointerdown={(e) => grab(e, a, 'move')}
            onpointermove={follow}
            onpointerup={release}
            onpointercancel={lose}
              onlostpointercapture={lose}
            onkeydown={(e) => nudge(e, a)}
            onclick={() => onselect(a.id)}
          >
            {i + 1}. {a.name}
          </button>
          {#if a.id === selectedId}
            <div
              class="turn"
              role="presentation"
              aria-hidden="true"
              use:tooltip={'Drag to turn; hold Shift for 5° steps'}
              onpointerdown={(e) => grabTurn(e, a)}
              onpointermove={followTurn}
              onpointerup={releaseTurn}
              onpointercancel={lose}
              onlostpointercapture={lose}
            ></div>
          {/if}
          {#if a.id === selectedId}
            {#each HANDLES as h (h)}
              <div
                class="handle {h}"
                role="presentation"
                aria-hidden="true"
                onpointerdown={(e) => grab(e, a, h)}
                onpointermove={follow}
                onpointerup={release}
                onpointercancel={lose}
              onlostpointercapture={lose}
              ></div>
            {/each}
          {/if}
        </div>
      {/if}
    {/each}
    {#if drawing}
      <div
        class="sketch-layer"
        role="presentation"
        onpointerdown={startSketch}
        onpointermove={growSketch}
        onpointerup={endSketch}
        onpointercancel={lose}
        onlostpointercapture={lose}
        onpointerleave={() => (hover = null)}
      >
        {#if preview}
          <div class="frame chosen sketch" style={style(preview)}></div>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .overlay {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    z-index: 2;
  }
  .frame {
    position: absolute;
    box-sizing: border-box;
    border: 3px solid var(--color-area-line);
    box-shadow:
      0 0 0 2px var(--color-area-casing),
      inset 0 0 0 2px var(--color-area-casing);
  }
  .frame.chosen {
    border-color: var(--color-area-chosen);
    border-width: 4px;
  }
  .frame.left-out {
    border-style: dashed;
  }
  .edge {
    position: absolute;
    pointer-events: auto;
    cursor: move;
  }
  .inside {
    position: absolute;
    inset: 0;
    pointer-events: auto;
    cursor: move;
  }
  .edge.top.sizes,
  .edge.bottom.sizes {
    cursor: ns-resize;
  }
  .edge.left.sizes,
  .edge.right.sizes {
    cursor: ew-resize;
  }
  .edge.top,
  .edge.bottom {
    left: 0;
    right: 0;
    height: 10px;
  }
  .edge.top {
    top: -6px;
  }
  .edge.bottom {
    bottom: -6px;
  }
  .edge.left,
  .edge.right {
    top: 0;
    bottom: 0;
    width: 10px;
  }
  .edge.left {
    left: -6px;
  }
  .edge.right {
    right: -6px;
  }
  .tag {
    position: absolute;
    left: -2px;
    bottom: 100%;
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 0 var(--space-1);
    border: 1px solid var(--color-area-casing);
    border-radius: var(--radius-control) var(--radius-control) 0 0;
    background: var(--color-area-line);
    color: var(--color-on-area);
    font: inherit;
    font-size: var(--text-sm);
    pointer-events: auto;
    cursor: move;
  }
  .chosen > .tag {
    background: var(--color-area-chosen);
  }
  .tag:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
  }
  .turn {
    position: absolute;
    left: 50%;
    top: -30px;
    width: 14px;
    height: 14px;
    margin-left: -7px;
    border: 2px solid var(--color-area-chosen);
    border-radius: 50%;
    background: var(--color-area-line);
    box-shadow: 0 0 0 2px var(--color-area-casing);
    pointer-events: auto;
    cursor: var(--cursor-rotate);
  }
  .handle {
    position: absolute;
    width: 12px;
    height: 12px;
    border: 2px solid var(--color-area-chosen);
    background: var(--color-area-line);
    box-shadow: 0 0 0 2px var(--color-area-casing);
    pointer-events: auto;
  }
  .handle.n,
  .handle.s {
    left: calc(50% - 6px);
    cursor: ns-resize;
  }
  .handle.n {
    top: -8px;
  }
  .handle.s {
    bottom: -8px;
  }
  .handle.e,
  .handle.w {
    top: calc(50% - 6px);
    cursor: ew-resize;
  }
  .handle.e {
    right: -8px;
  }
  .handle.w {
    left: -8px;
  }
  .handle.nw {
    left: -8px;
    top: -8px;
    cursor: nwse-resize;
  }
  .handle.se {
    right: -8px;
    bottom: -8px;
    cursor: nwse-resize;
  }
  .handle.ne {
    right: -8px;
    top: -8px;
    cursor: nesw-resize;
  }
  .handle.sw {
    left: -8px;
    bottom: -8px;
    cursor: nesw-resize;
  }
  .sketch-layer {
    position: absolute;
    inset: 0;
    pointer-events: auto;
    cursor: crosshair;
  }
  .sketch {
    border-style: dashed;
  }
  .note {
    position: absolute;
    left: var(--space-card-pad);
    bottom: var(--space-card-pad);
    display: flex;
    gap: var(--space-2);
    align-items: center;
    padding: var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    pointer-events: auto;
  }
  .note p {
    margin: 0;
  }
  .btn {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    cursor: pointer;
  }
</style>
