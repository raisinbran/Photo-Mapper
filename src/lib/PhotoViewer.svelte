<script module lang="ts">
  /** Holding an arrow key passes photos by; only one stayed on this long is read in full. */
  export const SETTLE_MS = 200;
  /** Large reads run one at a time, so they never take both of the places thumbnails use. */
  let reading: Promise<unknown> = Promise.resolve();
</script>

<script lang="ts">
  import { api, type Point } from './api';
  import { cubicOut } from 'svelte/easing';
  import { tooltip } from './tooltip';

  type Props = {
    photo: Point;
    /** Moves to the photo before (-1) or after (1) this one in the list. */
    onstep: (delta: number) => void;
    onshow: (id: number) => void;
    onclose: () => void;
  };
  let { photo, onstep, onshow, onclose }: Props = $props();

  let url = $state<string | null>(null);
  let problem = $state<string | null>(null);
  let root: HTMLDivElement;

  $effect(() => root.focus());

  // Opening and closing take a short ease, unless the person asked for less motion.
  function pop(node: HTMLElement) {
    // No motion under test either: the test DOM cancels a running one with an error.
    const still = import.meta.env.MODE === 'test' || window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    return {
      duration: still ? 0 : 180,
      easing: cubicOut,
      tick: (t: number) => {
        node.style.opacity = String(t);
        node.style.transform = `scale(${0.96 + 0.04 * t})`;
      },
    };
  }

  // A press anywhere else closes the view, except on what marks itself as working with it: the
  // list, whose photos then replace this one, and the button that opens it, which toggles.
  $effect(() => {
    const away = (e: PointerEvent) => {
      const at = e.target as Element | null;
      if (!at || root.contains(at) || at.closest('[data-keep-viewer]')) return;
      onclose();
    };
    document.addEventListener('pointerdown', away, true);
    return () => document.removeEventListener('pointerdown', away, true);
  });

  // Zoom and pan of the picture; each photo starts whole.
  const MAX_ZOOM = 8;
  let zoom = $state(1);
  let panX = $state(0);
  let panY = $state(0);
  let drag: { x: number; y: number; px: number; py: number } | null = null;
  $effect(() => {
    void photo.id;
    zoom = 1;
    panX = 0;
    panY = 0;
  });
  function zoomBy(factor: number) {
    zoom = Math.min(MAX_ZOOM, Math.max(1, zoom * factor));
    if (zoom === 1) {
      panX = 0;
      panY = 0;
    }
  }
  /** Not passive, so the wheel zooms the picture and does not also scroll the page. */
  function wheel(node: HTMLElement) {
    const on = (e: WheelEvent) => {
      e.preventDefault();
      zoomBy(Math.exp(-e.deltaY / 300));
    };
    node.addEventListener('wheel', on, { passive: false });
    return { destroy: () => node.removeEventListener('wheel', on) };
  }
  function ondown(e: PointerEvent) {
    if (zoom === 1) return;
    drag = { x: e.clientX, y: e.clientY, px: panX, py: panY };
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
  }
  function onmove(e: PointerEvent) {
    if (!drag) return;
    panX = drag.px + e.clientX - drag.x;
    panY = drag.py + e.clientY - drag.y;
  }
  const onup = () => (drag = null);

  // The small preview shows at once; the larger picture replaces it when it has been read.
  $effect(() => {
    const id = photo.id;
    void photo.rev;
    let stale = false;
    let sharp = false;
    const made: string[] = [];
    url = null;
    problem = null;
    const put = (bytes: ArrayBuffer) => {
      const next = URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' }));
      made.push(next);
      url = next;
    };
    api.thumbnail(id).then(
      (b) => !stale && !sharp && put(b),
      () => {},
    );
    const timer = setTimeout(() => {
      reading = reading.then(() => {
        if (stale) return;
        return api.photoView(id).then(
          (b) => {
            if (stale) return;
            sharp = true;
            put(b);
          },
          (e) => {
            if (!stale) problem = `Only the small preview is available: ${e}`;
          },
        );
      });
    }, SETTLE_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
      for (const u of made) URL.revokeObjectURL(u);
    };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose();
    else if (e.key === '+' || e.key === '=') zoomBy(1.5);
    else if (e.key === '-') zoomBy(1 / 1.5);
    else if (e.key === '0') zoomBy(1 / zoom);
    else if (e.key === 'ArrowLeft') onstep(-1);
    else if (e.key === 'ArrowRight') onstep(1);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="viewer" transition:pop role="dialog" aria-label={photo.label} tabindex="-1" bind:this={root} {onkeydown}>
  <header>
    <strong>{photo.label}</strong>
    <button disabled={photo.lat === null || photo.lon === null} onclick={() => onshow(photo.id)}>Show on map</button>
    <!-- Greyed with aria-disabled, not disabled: the button stays focusable, so its reason can be reached by keyboard. -->
    <span class="tip" use:tooltip={zoom === 1 ? 'Unavailable: the whole photo is already showing.' : 'Zoom out (−)'}>
      <button class="icon" aria-label="Zoom out" aria-disabled={zoom === 1} onclick={() => zoomBy(1 / 1.5)}>−</button>
    </span>
    <span class="tip" use:tooltip={zoom === MAX_ZOOM ? 'Unavailable: already at the largest zoom.' : 'Zoom in (+)'}>
      <button class="icon" aria-label="Zoom in" aria-disabled={zoom === MAX_ZOOM} onclick={() => zoomBy(1.5)}>+</button>
    </span>
    <button class="icon" aria-label="Previous photo" use:tooltip={'Previous (←)'} onclick={() => onstep(-1)}>‹</button>
    <button class="icon" aria-label="Next photo" use:tooltip={'Next (→)'} onclick={() => onstep(1)}>›</button>
    <button class="icon" aria-label="Close" use:tooltip={'Close (Esc)'} onclick={onclose}>×</button>
  </header>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="stage" class:zoomed={zoom > 1} use:wheel onpointerdown={ondown} onpointermove={onmove} onpointerup={onup} onpointercancel={onup}>
    {#if url}<img src={url} alt={`Photo ${photo.label}`} style:transform="translate({panX}px, {panY}px) scale({zoom})" draggable="false" />{/if}
  </div>
  {#if problem}<p role="status">{problem}</p>{/if}
</div>

<style>
  .viewer {
    position: absolute;
    inset: var(--space-card-gap);
    z-index: 6;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-card-pad);
    border-radius: var(--radius);
    background: var(--color-card);
  }
  .viewer:focus-visible {
    outline: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  strong {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-control);
    white-space: nowrap;
    cursor: pointer;
  }
  .tip {
    display: flex;
  }
  .icon {
    width: var(--control-height);
    padding: 0;
  }
  button:disabled,
  button[aria-disabled='true'] {
    opacity: 0.6;
    cursor: default;
  }
  .stage {
    flex: 1;
    min-height: 0;
    display: grid;
    /* One track the size of the box: WebKit ignores a percentage max-height in an automatic row. */
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
  }
  .stage {
    overflow: hidden;
    touch-action: none;
  }
  .stage.zoomed {
    cursor: grab;
  }
  img {
    width: 100%;
    height: 100%;
    min-height: 0;
    object-fit: contain;
  }
  p {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
</style>
