<script lang="ts">
  import type { Extent, PrintArea } from './api';
  import {
    boxBetween,
    extentOf,
    MIN_DRAW_PX,
    rectOf,
    resized,
    shifted,
    type AreaHost,
    type Handle,
    type Pt,
    type Rect,
  } from './printAreas';

  let {
    host,
    areas,
    selectedId,
    drawing,
    busy,
    onselect,
    onchange,
    ondraw,
    oncanceldraw,
  }: {
    host: AreaHost | null;
    /** The chosen set's areas in sheet order. */
    areas: PrintArea[];
    selectedId: number | null;
    /** Whether a drag on the map draws a new area instead of moving the map. */
    drawing: boolean;
    /** While a change is being saved, frames can't be moved. */
    busy: boolean;
    onselect: (id: number) => void;
    onchange: (area: PrintArea, extent: Extent) => void;
    ondraw: (extent: Extent) => void;
    oncanceldraw: () => void;
  } = $props();

  // Bumped on every view change so the frames follow the map.
  let tick = $state(0);
  let level = $state(true);
  $effect(() => {
    if (!host) return;
    const h = host;
    const update = () => {
      tick++;
      level = h.level();
    };
    update();
    return h.onview(update);
  });

  type Drag = { id: number; handle: Handle | 'move'; from: Pt; start: Rect; rect: Rect };
  let drag = $state<Drag | null>(null);
  let sketch = $state<{ from: Pt; rect: Rect } | null>(null);
  let layer = $state<HTMLDivElement>();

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
    if (busy || !start) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    drag = { id: a.id, handle, from: point(e), start, rect: start };
  }

  function follow(e: PointerEvent) {
    if (!drag) return;
    const p = point(e);
    const dx = p.x - drag.from.x;
    const dy = p.y - drag.from.y;
    drag.rect = drag.handle === 'move' ? shifted(drag.start, dx, dy) : resized(drag.start, drag.handle, dx, dy);
  }

  function release() {
    const d = drag;
    drag = null;
    if (!d || !host) return;
    const a = areas.find((x) => x.id === d.id);
    const same = d.rect.x === d.start.x && d.rect.y === d.start.y && d.rect.w === d.start.w && d.rect.h === d.start.h;
    if (a && !same) onchange(a, extentOf(d.rect, host));
  }

  /** Arrow keys move the chosen frame 10 pixels, or 50 with Shift. */
  function nudge(e: KeyboardEvent, a: PrintArea) {
    const step = e.shiftKey ? 50 : 10;
    const by: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    const d = by[e.key];
    const r = rects.get(a.id);
    if (!d || !r || !host || busy) return;
    e.preventDefault();
    onselect(a.id);
    onchange(a, extentOf(shifted(r, d[0], d[1]), host));
  }

  function startSketch(e: PointerEvent) {
    if (e.button !== 0 || busy) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    const p = point(e);
    sketch = { from: p, rect: { ...p, w: 0, h: 0 } };
  }

  function growSketch(e: PointerEvent) {
    if (sketch) sketch.rect = boxBetween(sketch.from, point(e));
  }

  function endSketch() {
    const s = sketch;
    sketch = null;
    if (!s || !host) return;
    if (s.rect.w < MIN_DRAW_PX || s.rect.h < MIN_DRAW_PX) return;
    ondraw(extentOf(s.rect, host));
  }

  function onkey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    if (sketch) sketch = null;
    else if (drag) drag = null;
    else if (drawing) oncanceldraw();
  }

  const HANDLES: Handle[] = ['nw', 'ne', 'sw', 'se'];
  const style = (r: Rect) => `left:${r.x}px;top:${r.y}px;width:${r.w}px;height:${r.h}px`;
</script>

<svelte:window onkeydown={onkey} />

<div class="overlay" bind:this={layer}>
  {#if !level}
    <div class="note" role="status">
      <p>Print areas show only while the map faces north and is flat.</p>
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
          style={style(r)}
        >
          {#each ['top', 'right', 'bottom', 'left'] as edge (edge)}
            <div class="edge {edge}" role="presentation" onpointerdown={(e) => grab(e, a, 'move')} onpointermove={follow} onpointerup={release} onpointercancel={() => (drag = null)}></div>
          {/each}
          <button
            class="tag"
            aria-pressed={a.id === selectedId}
            aria-label={`Print area ${i + 1}, ${a.name}${a.included ? '' : ', left out'}. Arrow keys move it.`}
            onpointerdown={(e) => grab(e, a, 'move')}
            onpointermove={follow}
            onpointerup={release}
            onpointercancel={() => (drag = null)}
            onkeydown={(e) => nudge(e, a)}
            onclick={() => onselect(a.id)}
          >
            {i + 1}. {a.name}
          </button>
          {#if a.id === selectedId && a.scale === null}
            {#each HANDLES as h (h)}
              <div
                class="handle {h}"
                role="presentation"
                aria-hidden="true"
                onpointerdown={(e) => grab(e, a, h)}
                onpointermove={follow}
                onpointerup={release}
                onpointercancel={() => (drag = null)}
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
        onpointercancel={() => (sketch = null)}
      >
        {#if sketch}
          <div class="frame chosen sketch" style={style(sketch.rect)}></div>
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
    border: 2px solid var(--color-text-muted);
  }
  .frame.chosen {
    border-color: var(--color-accent);
    border-width: 3px;
  }
  .frame.left-out {
    border-style: dashed;
    opacity: 0.7;
  }
  .edge {
    position: absolute;
    pointer-events: auto;
    cursor: move;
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
    border: none;
    border-radius: var(--radius-control) var(--radius-control) 0 0;
    background: var(--color-text-muted);
    color: var(--color-surface);
    font: inherit;
    font-size: var(--text-sm);
    pointer-events: auto;
    cursor: move;
  }
  .chosen > .tag {
    background: var(--color-accent);
    color: var(--color-on-accent);
  }
  .tag:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
  }
  .handle {
    position: absolute;
    width: 12px;
    height: 12px;
    border: 2px solid var(--color-accent);
    background: var(--color-surface-raised);
    pointer-events: auto;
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
