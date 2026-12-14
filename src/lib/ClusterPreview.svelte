<script lang="ts">
  import type { ThumbCache } from './thumbCache';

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
  };
  let { cache, items, count, x, y, below }: Props = $props();

  /** One entry per item: an address, `null` while loading, `false` when no preview exists. */
  let urls = $state<(string | null | false)[]>([]);
  const more = $derived(Math.max(0, count - items.length));

  $effect(() => {
    const list = items;
    const first = list.map((it) => cache.peek(it.id, it.rev) ?? null);
    urls = first;
    let stale = false;
    list.forEach((it, i) => {
      if (first[i]) return;
      cache
        .load(it.id, it.rev)
        .then((u) => {
          if (!stale) urls[i] = u;
        })
        .catch(() => {
          if (!stale) urls[i] = false;
        });
    });
    return () => {
      stale = true;
    };
  });
</script>

<!-- Decorative help only, like the single-photo card: it takes no focus or pointer events, and the
     list and the click path give the same information. -->
<div class="card" class:below style:left="{x}px" style:top="{y}px" aria-hidden="true">
  <div class="row">
    {#each items as it, i (it.id)}
      {#if urls[i]}
        <img src={urls[i] as string} alt="" />
      {:else if urls[i] === false}
        <div class="tile">No preview</div>
      {:else}
        <div class="tile wait"></div>
      {/if}
    {/each}
  </div>
  <p>{count} photos{more > 0 ? `, ${more} more not shown` : ''}</p>
</div>

<style>
  .card {
    position: absolute;
    transform: translate(-50%, calc(-100% - 18px));
    padding: var(--space-1);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card);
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
    width: 4rem;
    height: 4rem;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    object-fit: contain;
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
