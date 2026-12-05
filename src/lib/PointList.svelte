<script lang="ts">
  import type { SvelteSet } from 'svelte/reactivity';
  import type { Anchor } from './api';
  import Icon from './Icon.svelte';

  type Props = {
    items: Anchor[];
    flagged: SvelteSet<number>;
    selectedId: number | null;
    onselect: (id: number) => void;
    onactivate: (id: number) => void;
  };
  let { items, flagged, selectedId, onselect, onactivate }: Props = $props();

  // Only the visible rows are in the DOM; rows have one fixed height (--list-row-height).
  const ROW = 44;
  const OVERSCAN = 6;
  let viewport: HTMLDivElement;
  let scrollTop = $state(0);
  let height = $state(0);

  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
  const last = $derived(Math.min(items.length, Math.ceil((scrollTop + height) / ROW) + OVERSCAN));
  const selectedIndex = $derived(items.findIndex((a) => a.id === selectedId));

  $effect(() => {
    const i = selectedIndex;
    if (i < 0 || !viewport) return;
    const top = i * ROW;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + ROW > viewport.scrollTop + viewport.clientHeight)
      viewport.scrollTop = top + ROW - viewport.clientHeight;
  });

  function onkeydown(e: KeyboardEvent) {
    if (items.length === 0) return;
    const page = Math.max(1, Math.floor(height / ROW) - 1);
    const i = selectedIndex;
    const moves: Record<string, number> = {
      ArrowDown: i + 1,
      ArrowUp: i - 1,
      PageDown: i + page,
      PageUp: i - page,
      Home: 0,
      End: items.length - 1,
    };
    if (e.key in moves) {
      e.preventDefault();
      const next = Math.min(items.length - 1, Math.max(0, i < 0 ? 0 : moves[e.key]));
      onselect(items[next].id);
    } else if (e.key === 'Enter' && selectedId !== null) {
      e.preventDefault();
      onactivate(selectedId);
    }
  }

  const coords = (a: Anchor) => `${a.lat.toFixed(4)}, ${a.lon.toFixed(4)}`;
</script>

<div
  class="viewport"
  bind:this={viewport}
  bind:clientHeight={height}
  onscroll={() => (scrollTop = viewport.scrollTop)}
  role="listbox"
  tabindex="0"
  aria-label="Fixture points"
  aria-activedescendant={selectedIndex >= 0 ? `point-${selectedId}` : undefined}
  {onkeydown}
>
  <div class="spacer" style:height="{items.length * ROW}px">
    {#each items.slice(first, last) as a, k (a.id)}
      <!-- Keyboard use goes through the listbox's arrow keys and aria-activedescendant. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
      <div
        id="point-{a.id}"
        class="row"
        class:selected={a.id === selectedId}
        style:top="{(first + k) * ROW}px"
        role="option"
        aria-selected={a.id === selectedId}
        aria-posinset={first + k + 1}
        aria-setsize={items.length}
        onclick={() => {
          onselect(a.id);
          onactivate(a.id);
        }}
      >
        <span class="label">{a.label}</span>
        <span class="meta">
          {coords(a)}
          {#if flagged.has(a.id)}
            <span class="flag"><Icon name="flag" /> Flagged</span>
          {/if}
        </span>
      </div>
    {/each}
  </div>
</div>

<style>
  .viewport {
    flex: 1;
    min-height: 0;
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
    height: var(--list-row-height);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-control);
    display: flex;
    flex-direction: column;
    justify-content: center;
    cursor: pointer;
    line-height: 1.25;
  }
  .row:hover {
    background: var(--color-surface-hover);
  }
  .row.selected {
    background: var(--color-surface-selected);
  }
  .label {
    font-weight: 600;
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .flag {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    color: var(--color-text);
  }
</style>
