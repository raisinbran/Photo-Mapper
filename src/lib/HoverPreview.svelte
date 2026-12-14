<script lang="ts">
  import { loadPreview, type ThumbCache } from './thumbCache';

  type Props = {
    cache: ThumbCache;
    id: number;
    rev: string | null;
    label: string;
    /** How many photos share this spot; more than one shows the count instead of a picture. */
    shared: number;
    x: number;
    y: number;
    below: boolean;
  };
  let { cache, id, rev, label, shared, x, y, below }: Props = $props();

  let url = $state<string | null>(null);
  let failed = $state(false);
  let late = $state(false);

  // While this card shows, automatic picture loading steps aside so its reads are not displaced.
  $effect(() => cache.acquireForeground());

  $effect(() => {
    const wanted = id;
    const r = rev;
    url = shared > 1 ? null : (cache.peek(wanted, r) ?? null);
    failed = false;
    late = false;
    if (shared > 1 || url) return;
    let stale = false;
    loadPreview(cache, wanted, r, () => stale).then((res) => {
      if (stale) return;
      if (res.kind === 'ok') url = res.url;
      else if (res.kind === 'missing') failed = true;
      else late = true;
    });
    return () => {
      stale = true;
    };
  });
</script>

<!-- Decorative help only: it never takes focus or pointer events, and the list and the click
     path give the same information, so it carries no role. -->
<div class="hover" class:below style:left="{x}px" style:top="{y}px" aria-hidden="true">
  {#if shared > 1}
    <p>{shared} photos at this spot</p>
  {:else}
    {#if url}
      <img src={url} alt="" />
    {:else if failed}
      <p>No preview</p>
    {:else if late}
      <p>Not loaded</p>
    {:else}
      <div class="wait"></div>
    {/if}
    <p class="name">{label}</p>
  {/if}
</div>

<style>
  .hover {
    position: absolute;
    transform: translate(-50%, calc(-100% - 14px));
    width: 9rem;
    padding: var(--space-1);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card);
    color: var(--color-text);
    pointer-events: none;
    z-index: 2;
  }
  .hover.below {
    transform: translate(-50%, 14px);
  }
  img,
  .wait {
    display: block;
    width: 100%;
    height: 6rem;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    object-fit: contain;
  }
  p {
    margin: 0;
    font-size: var(--text-xs);
    text-align: center;
  }
  .name {
    margin-top: var(--space-1);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
