<script lang="ts">
  import { loadPreview, type ThumbCache } from './thumbCache';

  type Item = { id: number; rev: string | null; label: string };
  type Props = {
    cache: ThumbCache;
    /** Photos pictured, at most a few. */
    items: Item[];
    /** All photos in the cluster. */
    count: number;
    x: number;
    y: number;
    below: boolean;
    /** How far the marker is from the card's middle, when the card was kept inside the map. */
    aim?: number;
  };
  let { cache, items, count, x, y, below, aim = 0 }: Props = $props();

  /** One entry per item: an address, `null` while loading, `false` when no preview exists. */
  let urls = $state<(string | null | false)[]>([]);
  /** Reads that were pushed out by newer ones twice and never ran. */
  let late = $state<boolean[]>([]);
  const more = $derived(Math.max(0, count - items.length));

  // While this card shows, automatic picture loading steps aside so its reads are not displaced.
  $effect(() => cache.acquireForeground());

  $effect(() => {
    const list = items;
    const first = list.map((it) => cache.peek(it.id, it.rev) ?? null);
    urls = first;
    late = first.map(() => false);
    let stale = false;
    // One read at a time: the shared cache keeps a single waiting read, so asking for all three
    // at once would make them cancel each other. A dismissed card schedules nothing more.
    (async () => {
      for (let i = 0; i < list.length; i++) {
        if (stale) return;
        if (first[i]) continue;
        const r = await loadPreview(cache, list[i].id, list[i].rev, () => stale);
        if (stale) return;
        if (r.kind === 'ok') urls[i] = r.url;
        else if (r.kind === 'missing') urls[i] = false;
        else late[i] = true;
      }
    })();
    return () => {
      stale = true;
    };
  });
</script>

<!-- Decorative help only, like the single-photo card: it takes no focus or pointer events, and the
     list and the click path give the same information. -->
<div
  class="card"
  class:below
  data-side={below ? 'below' : 'above'}
  style:left="{x}px"
  style:top="{y}px"
  style:--arrow-pos="calc(50% + {aim}px)"
  aria-hidden="true"
>
  <div class="row">
    {#each items as it, i (it.id)}
      <div class="slot">
        {#if urls[i]}
          <img src={urls[i] as string} alt="" />
        {:else if urls[i] === false}
          <div class="tile">No preview</div>
        {:else if late[i]}
          <div class="tile">Not loaded</div>
        {:else}
          <div class="tile wait"></div>
        {/if}
        {#if more > 0 && i === items.length - 1}
          <span class="more">+{more.toLocaleString('en-US')}</span>
        {/if}
      </div>
    {/each}
  </div>
  <p>{count.toLocaleString('en-US')} photos</p>
  <span class="pm-arrow"></span>
</div>

<style>
  .card {
    position: absolute;
    transform: translate(-50%, calc(-100% - 18px));
    padding: var(--space-1);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card);
    filter: var(--shadow-bubble);
    color: var(--color-text);
    pointer-events: none;
    z-index: 2;
  }
  .card.below {
    transform: translate(-50%, 18px);
  }
  .row {
    display: flex;
    gap: var(--space-1);
  }
  img,
  .tile {
    display: block;
    width: calc(5.5rem * var(--photo-scale, 1));
    height: calc(5.5rem * var(--photo-scale, 1));
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    object-fit: cover;
  }
  .slot {
    position: relative;
  }
  .more {
    position: absolute;
    right: var(--space-1);
    bottom: var(--space-1);
    padding: 0 var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .tile {
    display: grid;
    place-items: center;
    font-size: var(--text-xs);
    text-align: center;
  }
  p {
    margin: var(--space-1) 0 0;
    font-size: var(--text-xs);
    text-align: center;
  }
</style>
