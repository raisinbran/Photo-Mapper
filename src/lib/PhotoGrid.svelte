<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { SvelteSet } from 'svelte/reactivity';
  import { api, type Point } from './api';
  import { inBackground } from './background';
  import Icon from './Icon.svelte';
  import { gridIndex, pick, selectAll, noSelection, type Selection } from './photoSelect';
  import RowThumb from './RowThumb.svelte';
  import { tooltip } from './tooltip';
  import { ThumbCache } from './thumbCache';

  type Props = {
    items: Point[];
    flagged: SvelteSet<number>;
    selection: Selection;
    onchange: (s: Selection) => void;
    /** Enter or a double click on a photo: look at it large. */
    onactivate: (id: number) => void;
  };
  let { items, flagged, selection, onchange, onactivate }: Props = $props();

  const GAP = 8;
  const CAPTION = 20;
  const OVERSCAN = 2;

  // Tiles in sight and just outside it, one read at a time, taking turns with the other background
  // pictures so a place stays free for the preview of a photo the person picks. A large window
  // builds a couple of hundred tiles at once, and a read pushed out of the queue would leave its
  // tile blank, so many may wait.
  const thumbs = new ThumbCache((id) => inBackground(() => api.thumbnail(id)), 600, 1, 500);
  onDestroy(() => thumbs.clear());

  let viewport: HTMLDivElement;
  let scrollTop = $state(0);
  let width = $state(0);
  let height = $state(0);

  // Only the rows in sight are in the DOM. Every tile is the same size.
  const smallest = $derived(width < 480 ? 100 : 132);
  const columns = $derived(Math.max(1, Math.floor((width + GAP) / (smallest + GAP))));
  const tileW = $derived(Math.max(0, (width - GAP * (columns - 1)) / columns));
  const imageH = $derived(Math.round(tileW * 0.75));
  const rowH = $derived(imageH + CAPTION + GAP);
  const rows = $derived(Math.ceil(items.length / columns));
  const firstRow = $derived(Math.max(0, Math.floor(scrollTop / rowH) - OVERSCAN));
  const lastRow = $derived(Math.min(rows, Math.ceil((scrollTop + height) / rowH) + OVERSCAN));
  const first = $derived(firstRow * columns);
  const last = $derived(Math.min(items.length, lastRow * columns));

  const order = $derived(items.map((p) => p.id));
  const focusIndex = $derived(selection.focus === null ? -1 : order.indexOf(selection.focus));
  const active = $derived(focusIndex >= first && focusIndex < last ? `photo-${selection.focus}` : undefined);

  function reveal(i: number) {
    if (i < 0 || !viewport || rowH <= GAP) return;
    const top = Math.floor(i / columns) * rowH;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + rowH > viewport.scrollTop + viewport.clientHeight) viewport.scrollTop = top + rowH - viewport.clientHeight;
    scrollTop = viewport.scrollTop;
  }

  function onkeydown(e: KeyboardEvent) {
    const next = gridIndex(e.key, focusIndex, items.length, columns, Math.max(1, Math.floor(height / rowH)));
    if (next !== null) {
      e.preventDefault();
      reveal(next);
      onchange(pick(selection, order, order[next], { toggle: false, range: e.shiftKey }));
    } else if (e.key === 'a' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      onchange(selectAll(order));
    } else if (e.key === ' ' && focusIndex >= 0) {
      e.preventDefault();
      onchange(pick(selection, order, order[focusIndex], { toggle: true, range: false }));
    } else if (e.key === 'Enter' && focusIndex >= 0) {
      e.preventDefault();
      onactivate(order[focusIndex]);
    } else if (e.key === 'Escape' && selection.ids.size > 0) {
      e.preventDefault();
      onchange(noSelection);
    }
  }

  function click(e: MouseEvent, id: number, toggle = false) {
    // The second click of a double click is not a second choice.
    if (e.detail > 1) return;
    const mod = toggle || e.ctrlKey || e.metaKey;
    // A plain click on the only selected photo puts it down again.
    if (!mod && !e.shiftKey && selection.ids.size === 1 && selection.ids.has(id)) {
      onchange({ ids: new Set(), anchor: id, focus: id });
      return;
    }
    onchange(pick(selection, order, id, { toggle: mod, range: e.shiftKey }));
  }

  function open(id: number) {
    onchange(pick(selection, order, id, { toggle: false, range: false }));
    onactivate(id);
  }

  /** A click between the pictures deselects, as in other photo apps. */
  function background(e: MouseEvent) {
    const t = e.target as Element;
    if (selection.ids.size > 0 && !t.closest('[role="option"]')) onchange(noSelection);
  }
</script>

<!-- The listbox keys cover what a click on the background does (Escape). -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class="viewport"
  bind:this={viewport}
  bind:clientWidth={width}
  bind:clientHeight={height}
  onscroll={() => (scrollTop = viewport.scrollTop)}
  role="listbox"
  tabindex="0"
  aria-label="All photos"
  aria-multiselectable="true"
  aria-activedescendant={active}
  {onkeydown}
  onclick={background}
>
  <div class="spacer" style:height="{rows * rowH}px">
    {#each items.slice(first, last) as a, k (a.id)}
      {@const i = first + k}
      {@const on = selection.ids.has(a.id)}
      <!-- Keyboard use goes through the listbox's keys and aria-activedescendant. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
      <div
        id="photo-{a.id}"
        class="tile"
        class:on
        class:focus={selection.focus === a.id}
        style:top="{Math.floor(i / columns) * rowH}px"
        style:left="{(i % columns) * (tileW + GAP)}px"
        style:width="{tileW}px"
        role="option"
        aria-selected={on}
        aria-posinset={i + 1}
        aria-setsize={items.length}
        onclick={(e) => click(e, a.id)}
        ondblclick={() => open(a.id)}
      >
        <div class="picture" style:height="{imageH}px">
          <RowThumb cache={thumbs} id={a.id} rev={a.rev} fill />
          <!-- Adds to the selection without a modifier key; the keyboard way is Space. -->
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <span
            class="check"
            use:tooltip={on ? 'Deselect' : 'Select'}
            ondblclick={(e) => e.stopPropagation()}
            onclick={(e) => {
              e.stopPropagation();
              click(e, a.id, true);
            }}>{on ? '✓' : ''}</span
          >
          {#if flagged.has(a.id)}
            <span class="badge flag"><Icon name="flag" /><span class="sr">Flagged</span></span>
          {/if}
          {#if a.missing}
            <span class="badge state">Original missing</span>
          {:else if a.lat === null || a.lon === null}
            <span class="badge state">No location</span>
          {/if}
        </div>
        <div class="name">{a.label}</div>
      </div>
    {/each}
  </div>
</div>

<style>
  .viewport {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    border-radius: var(--radius-control);
  }
  .spacer {
    position: relative;
  }
  .tile {
    position: absolute;
    cursor: pointer;
  }
  .picture {
    position: relative;
    overflow: hidden;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
  }
  .picture :global(.thumb) {
    background: none;
  }
  .on .picture::after {
    content: '';
    position: absolute;
    inset: 0;
    border: 3px solid var(--color-accent);
    border-radius: var(--radius-control);
    pointer-events: none;
  }
  .viewport:focus-visible .focus .picture {
    outline: 2px solid var(--color-focus);
    outline-offset: -5px;
  }
  .check {
    position: absolute;
    z-index: 1;
    top: var(--space-2);
    left: var(--space-2);
    display: grid;
    place-content: center;
    width: 20px;
    height: 20px;
    border: 2px solid var(--color-paper);
    border-radius: 50%;
    box-shadow: var(--shadow-overlay);
    opacity: 0;
    font-size: var(--text-xs);
  }
  .tile:hover .check {
    opacity: 1;
  }
  .on .check {
    opacity: 1;
    border-color: var(--color-accent);
    background: var(--color-accent);
    color: var(--color-on-accent);
  }
  .badge {
    position: absolute;
    display: inline-flex;
    padding: 0 var(--space-1);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    font-size: var(--text-xs);
  }
  .flag {
    top: var(--space-2);
    right: var(--space-2);
    padding: var(--space-1);
  }
  .state {
    left: var(--space-1);
    bottom: var(--space-1);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .name {
    height: 20px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-xs);
    line-height: 20px;
  }
</style>
