<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { scale } from 'svelte/transition';
  import type { SvelteSet } from 'svelte/reactivity';
  import { api, type Point } from './api';
  import { inBackground } from './background';
  import Icon from './Icon.svelte';
  import { tooltip } from './tooltip';
  import { activeDescendant, nextIndex } from './listnav';
  import RowThumb from './RowThumb.svelte';
  import { ThumbCache } from './thumbCache';

  type Props = {
    items: Point[];
    flagged: SvelteSet<number>;
    selectedId: number | null;
    onselect: (id: number) => void;
    onactivate: (id: number) => void;
    label: string;
    /** Whether the items are photos with a picture to show. */
    pictures?: boolean;
    /** Photos switched off the page; given with `ontoggle` while publishing. */
    off?: SvelteSet<number>;
    ontoggle?: (id: number) => void;
    /** Photos starred as highlights for the page; given with `onhighlight` while publishing. */
    highlighted?: Set<number>;
    onhighlight?: (id: number) => void;
    /** Why the stars are greyed, or empty while they work. */
    highlightOff?: string;
    /** The pictures' side in pixels; rows grow with them. */
    pictureSize?: number;
  };
  let { items, flagged, selectedId, onselect, onactivate, label, pictures = false, off, ontoggle, pictureSize = 36, highlighted, onhighlight, highlightOff = '' }: Props = $props();

  // Rows in sight and just outside it, one read at a time, taking turns with the map's pictures.
  const thumbs = new ThumbCache((id) => inBackground(() => api.thumbnail(id)), 200, 1, 40);
  onDestroy(() => thumbs.clear());
  /** Only a photo with a location can be on a page. */
  const switchable = (a: Point) => ontoggle !== undefined && a.lat !== null && a.lon !== null;

  // Only the visible rows are in the DOM; all rows have one height, set by the picture size.
  const ROW = $derived(pictureSize + 8);
  const OVERSCAN = 6;
  let viewport: HTMLDivElement;
  let scrollTop = $state(0);
  let height = $state(0);

  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
  const last = $derived(Math.min(items.length, Math.ceil((scrollTop + height) / ROW) + OVERSCAN));
  const selectedIndex = $derived(items.findIndex((a) => a.id === selectedId));

  const activeIndex = $derived(activeDescendant(selectedIndex, first, last));

  function reveal(i: number) {
    if (i < 0 || !viewport) return;
    const top = i * ROW;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + ROW > viewport.scrollTop + viewport.clientHeight)
      viewport.scrollTop = top + ROW - viewport.clientHeight;
    scrollTop = viewport.scrollTop;
  }

  // A selection made elsewhere (map click, scope change) scrolls its row into view.
  $effect(() => reveal(selectedIndex));

  function onkeydown(e: KeyboardEvent) {
    const page = Math.max(1, Math.floor(height / ROW) - 1);
    const next = nextIndex(e.key, selectedIndex, items.length, page);
    if (next !== null) {
      e.preventDefault();
      reveal(next);
      onselect(items[next].id);
    } else if (e.key === ' ' && selectedIndex >= 0 && switchable(items[selectedIndex])) {
      e.preventDefault();
      ontoggle?.(items[selectedIndex].id);
    } else if (e.key === 'Enter' && selectedIndex >= 0) {
      // Only an item in the current list can be activated; a selection outside this scope is not.
      e.preventDefault();
      reveal(selectedIndex);
      onactivate(items[selectedIndex].id);
    }
  }

  // Rows shrink away, grow back and slide up when the list's photos change (owner, 2026-12-29),
  // and never merely because it scrolls.
  const MOTION_MS = 250;
  let moving = $state(false);
  let settle: ReturnType<typeof setTimeout> | undefined;
  let listed: string | undefined;
  const canMove = () =>
    typeof Element.prototype.animate === 'function' && !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  $effect.pre(() => {
    const ids = items.map((a) => a.id).join();
    untrack(() => {
      if (listed !== undefined && ids !== listed && canMove()) {
        moving = true;
        clearTimeout(settle);
        settle = setTimeout(() => (moving = false), MOTION_MS + 50);
      }
      listed = ids;
    });
  });
  onDestroy(() => clearTimeout(settle));
  const motion = () => ({ start: 0.8, duration: moving ? MOTION_MS : 0 });

  const where = (a: Point) =>
    a.lat === null || a.lon === null ? 'No location' : `${a.lat.toFixed(4)}, ${a.lon.toFixed(4)}`;
</script>

<div
  class="viewport"
  data-keep-viewer
  class:moving
  bind:this={viewport}
  bind:clientHeight={height}
  onscroll={() => (scrollTop = viewport.scrollTop)}
  role="listbox"
  tabindex="0"
  aria-label={label}
  aria-activedescendant={activeIndex === null ? undefined : `point-${items[activeIndex].id}`}
  {onkeydown}
>
  <div class="spacer" style:height="{items.length * ROW}px">
    {#each items.slice(first, last) as a, k (a.id)}
      <!-- Keyboard use goes through the listbox's arrow keys and aria-activedescendant. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
      <div
        id="point-{a.id}"
        class="row"
        in:scale={motion()}
        out:scale={motion()}
        class:selected={a.id === selectedId}
        style:top="{(first + k) * ROW}px"
        style:height="{ROW}px"
        role="option"
        aria-selected={a.id === selectedId}
        aria-posinset={first + k + 1}
        aria-setsize={items.length}
        aria-checked={switchable(a) ? !off?.has(a.id) : undefined}
        onclick={() => {
          onselect(a.id);
          onactivate(a.id);
        }}
      >
        {#if switchable(a)}
          <!-- The keyboard way is Space on the list; the row's aria-checked says the state. -->
          <input
            type="checkbox"
            tabindex="-1"
            aria-label="Show {a.label} on the page"
            checked={!off?.has(a.id)}
            onclick={(e) => {
              e.stopPropagation();
              ontoggle?.(a.id);
            }}
          />
        {:else if ontoggle}
          <!-- Keeps the pictures of rows without a box in line with the others. -->
          <span class="nobox"></span>
        {/if}
        {#if pictures}
          <RowThumb cache={thumbs} id={a.id} rev={a.rev} size={pictureSize} />
        {/if}
        <span class="text" class:dim={off?.has(a.id) && switchable(a)}>
          <span class="label">{a.label}</span>
          <span class="meta">
            {where(a)}
            {#if a.missing}
              <span class="missing">Original missing</span>
            {/if}
            {#if flagged.has(a.id)}
              <span class="flag"><Icon name="flag" /> Flagged</span>
            {/if}
          </span>
        </span>
        {#if onhighlight}
          <!-- Always there while publishing and greyed when unusable, so nothing moves. -->
          <span class="tip-wrap star" use:tooltip={highlightOff || (highlighted?.has(a.id) ? 'Highlighted. Click to remove.' : 'Highlight this photo on the page.')}>
            <button
              type="button"
              tabindex="-1"
              class:on={highlighted?.has(a.id)}
              aria-pressed={highlighted?.has(a.id) ?? false}
              aria-label="Highlight {a.label}"
              disabled={highlightOff !== '' || !switchable(a)}
              onclick={(e) => {
                e.stopPropagation();
                onhighlight(a.id);
              }}><Icon name="star" /></button
            >
          </span>
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .viewport {
    flex: 1;
    /* At least four rows stay visible however tall the controls above it get. */
    min-height: calc(4 * var(--list-row-height));
    overflow-y: auto;
    border-radius: var(--radius-control);
  }
  .spacer {
    position: relative;
  }
  .row {
    position: absolute;
    left: 0;
    right: 0;
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-control);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    cursor: pointer;
    line-height: 1.25;
  }
  .moving .row {
    transition: top 250ms ease;
  }
  .row input,
  .nobox {
    flex: none;
    width: 13px;
    margin: 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
  }
  .dim {
    opacity: 0.5;
  }
  .star {
    margin-left: auto;
    flex: none;
  }
  .star button {
    background: none;
    border: 0;
    padding: var(--space-1);
    color: var(--color-text-muted);
    cursor: pointer;
    display: inline-flex;
  }
  .star button.on {
    color: var(--color-accent);
  }
  .star button.on :global(svg) {
    fill: currentColor;
  }
  .star button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .row:hover {
    background: var(--color-surface-hover);
  }
  .row.selected {
    background: var(--color-surface-selected);
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    font-weight: 600;
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .missing {
    color: var(--color-text);
  }
  .flag {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    color: var(--color-text);
  }
</style>
