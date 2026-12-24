<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { api } from './api';
  import { inBackground } from './background';
  import RowThumb from './RowThumb.svelte';
  import { ThumbCache } from './thumbCache';

  type Props = {
    items: { id: number; rev: string | null; label: string }[];
    x: number;
    y: number;
    /** Open under the marker instead of over it, when there is no room above. */
    below: boolean;
    /** How far the marker is from the card's middle, when the card was kept inside the map. */
    aim?: number;
    selectedId: number | null;
    onpick: (id: number) => void;
    onclose: () => void;
  };
  let { items, x, y, below, aim = 0, selectedId, onpick, onclose }: Props = $props();
  // Its own cache, so the list and the hover cards don't push out each other's reads.
  const thumbs = new ThumbCache((id) => inBackground(() => api.thumbnail(id)), 200, 2, 40);
  onDestroy(() => thumbs.clear());

  // A spot can hold any number of photos, more than the cache keeps waiting, so only the rows in
  // or near sight ask for a picture.
  const near = new SvelteSet<number>();
  let watcher: IntersectionObserver | null = null;
  const rows = new Map<Element, number>();

  function watch(row: HTMLElement, id: number) {
    if (typeof IntersectionObserver === 'undefined') {
      near.add(id);
      return;
    }
    watcher ??= new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          const seen = rows.get(e.target);
          if (seen === undefined) continue;
          if (e.isIntersecting) near.add(seen);
          else near.delete(seen);
        }
      },
      { root: row.closest('ul'), rootMargin: '100px 0px' },
    );
    rows.set(row, id);
    watcher.observe(row);
    return {
      destroy() {
        watcher?.unobserve(row);
        rows.delete(row);
        near.delete(id);
      },
    };
  }
  onDestroy(() => watcher?.disconnect());
  let root: HTMLDivElement;

  onMount(() => {
    (root.querySelector('button') as HTMLButtonElement | null)?.focus();
  });

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onclose();
      return;
    }
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (step === 0) return;
    e.preventDefault();
    const buttons = [...root.querySelectorAll('button')];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    buttons[Math.min(buttons.length - 1, Math.max(0, at + step))]?.focus();
  }
</script>

<!-- Modeless on purpose: the map stays usable, and Escape, a pick or any map action closes it. -->
<div
  class="stack"
  bind:this={root}
  style:left="{x}px"
  style:top="{y}px"
  class:below
  data-side={below ? 'below' : 'above'}
  style:--arrow-pos="calc(50% + {aim}px)"
  role="dialog"
  aria-label="{items.length} photos at this spot"
  tabindex="-1"
  onkeydown={key}
>
  <p class="count">{items.length} photos at this spot</p>
  <ul>
    {#each items as item (item.id)}
      <li use:watch={item.id}>
        <button aria-pressed={item.id === selectedId} onclick={() => onpick(item.id)}>
          {#if near.has(item.id)}
            <RowThumb cache={thumbs} id={item.id} rev={item.rev} />
          {:else}
            <span class="thumb"></span>
          {/if}
          <span class="name">{item.label}</span>
        </button>
      </li>
    {/each}
  </ul>
  <span class="pm-arrow"></span>
</div>

<style>
  .stack {
    position: absolute;
    transform: translate(-50%, calc(-100% - 14px));
    max-width: min(22rem, 90%);
    display: flex;
    flex-direction: column;
    max-height: 20rem;
    padding: var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card);
    filter: var(--shadow-bubble);
    color: var(--color-text);
    z-index: 2;
  }
  .stack.below {
    transform: translate(-50%, 14px);
  }
  .count {
    margin: 0 0 var(--space-1);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  /* The list scrolls, not the bubble, which would cut off its pointer. */
  ul {
    min-height: 0;
    overflow-y: auto;
    list-style: none;
    margin: 0;
    padding: 0;
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    min-height: var(--control-height);
    padding: var(--space-1) var(--space-2);
    border: none;
    border-radius: var(--radius-control);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  button .thumb,
  button :global(.thumb) {
    flex: none;
    width: calc(3.5rem * var(--photo-scale, 1));
    height: calc(3.5rem * var(--photo-scale, 1));
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  button[aria-pressed='true'] {
    background: var(--color-card-inset);
    font-weight: 600;
  }
</style>
