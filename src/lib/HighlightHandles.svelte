<script lang="ts">
  /**
   * Handles laid over the preview, one on each highlighted photo's frame. Drag one to put the
   * photo where you want it, or move it with the arrow keys; double click or Backspace puts it back to
   * being placed by itself. The preview is made again afterwards.
   */
  import { onMount } from 'svelte';
  import type { HighlightFrame } from './api';

  type Props = {
    /** The preview's picture; its parent is the box the handles sit in. */
    img: HTMLImageElement | null;
    frames: HighlightFrame[];
    mapBox: [number, number, number, number];
    widthPt: number;
    heightPt: number;
    names?: Map<number, string>;
    onmove: (id: number, at: [number, number]) => void;
    onreset: (id: number) => void;
  };
  let { img, frames, mapBox, widthPt, heightPt, names, onmove, onreset }: Props = $props();

  let page = $state({ left: 0, top: 0, scale: 1 });
  function measure() {
    const host = img?.parentElement;
    if (!img || !host || widthPt <= 0 || heightPt <= 0) return;
    const r = img.getBoundingClientRect();
    const h = host.getBoundingClientRect();
    // The picture is fitted inside its element without stretching.
    const scale = Math.min(r.width / widthPt, r.height / heightPt);
    page = {
      left: r.left - h.left + host.scrollLeft + (r.width - widthPt * scale) / 2,
      top: r.top - h.top + host.scrollTop + (r.height - heightPt * scale) / 2,
      scale,
    };
  }
  onMount(() => {
    measure();
    const watch = new ResizeObserver(measure);
    if (img) watch.observe(img);
    const host = img?.parentElement;
    if (host) watch.observe(host);
    host?.addEventListener('scroll', measure);
    return () => {
      watch.disconnect();
      host?.removeEventListener('scroll', measure);
    };
  });
  $effect(() => {
    void [img, widthPt, heightPt, frames];
    measure();
  });

  let drag = $state<{ id: number; dx: number; dy: number } | null>(null);
  let start = { x: 0, y: 0 };

  /** Reports the frame's centre, moved by `dx` and `dy` screen pixels, as shares of the map window. */
  function drop(f: HighlightFrame, dx: number, dy: number) {
    const cx = f.rect[0] + f.rect[2] / 2 + dx / page.scale;
    const cy = f.rect[1] + f.rect[3] / 2 - dy / page.scale;
    onmove(f.id, [(cx - mapBox[0]) / mapBox[2], 1 - (cy - mapBox[1]) / mapBox[3]]);
  }
  function down(e: PointerEvent, f: HighlightFrame) {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    start = { x: e.clientX, y: e.clientY };
    drag = { id: f.id, dx: 0, dy: 0 };
  }
  function move(e: PointerEvent) {
    if (drag) drag = { ...drag, dx: e.clientX - start.x, dy: e.clientY - start.y };
  }
  function up(f: HighlightFrame) {
    if (drag && (Math.abs(drag.dx) > 2 || Math.abs(drag.dy) > 2)) drop(f, drag.dx, drag.dy);
    drag = null;
  }
  function key(e: KeyboardEvent, f: HighlightFrame) {
    const step = e.shiftKey ? 24 : 6;
    const by: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    if (by[e.key]) {
      e.preventDefault();
      drop(f, by[e.key][0] * page.scale, by[e.key][1] * page.scale);
    } else if (e.key === 'Backspace' || e.key === 'Delete') {
      e.preventDefault();
      onreset(f.id);
    }
  }
</script>

{#each frames as f (f.id)}
  {@const moving = drag?.id === f.id ? drag : null}
  <div
    class="handle"
    class:hand={f.byHand}
    role="button"
    tabindex="0"
    aria-label="Move the highlight for {names?.get(f.id) ?? `photo ${f.id}`}. Arrow keys move it, Backspace puts it back."
    style:left="{page.left + f.rect[0] * page.scale + (moving?.dx ?? 0)}px"
    style:top="{page.top + (heightPt - f.rect[1] - f.rect[3]) * page.scale + (moving?.dy ?? 0)}px"
    style:width="{f.rect[2] * page.scale}px"
    style:height="{f.rect[3] * page.scale}px"
    onpointerdown={(e) => down(e, f)}
    onpointermove={move}
    onpointerup={() => up(f)}
    onpointercancel={() => (drag = null)}
    ondblclick={() => onreset(f.id)}
    onkeydown={(e) => key(e, f)}
  ></div>
{/each}

<style>
  .handle {
    position: absolute;
    box-sizing: border-box;
    border: 2px dashed var(--color-accent);
    border-radius: var(--radius-control);
    cursor: grab;
    touch-action: none;
  }
  .handle:active {
    cursor: grabbing;
  }
  .handle.hand {
    border-style: solid;
  }
  .handle:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
  }
</style>
