<script lang="ts">
  import { loadPreview, type ThumbCache } from './thumbCache';

  // The small picture beside a list row. A row that is only scrolled past asks for nothing.
  let { cache, id, rev }: { cache: ThumbCache; id: number; rev: string | null } = $props();

  const DELAY_MS = 80;
  let url = $state<string | null>(null);

  $effect(() => {
    const wanted = id;
    const at = rev;
    let stale = false;
    url = cache.peek(wanted, at) ?? null;
    if (url) return;
    const timer = setTimeout(async () => {
      const r = await loadPreview(cache, wanted, at, () => stale);
      if (!stale && r.kind === 'ok') url = r.url;
    }, DELAY_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });
</script>

<span class="thumb">
  {#if url}<img src={url} alt="" />{/if}
</span>

<style>
  .thumb {
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    overflow: hidden;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
