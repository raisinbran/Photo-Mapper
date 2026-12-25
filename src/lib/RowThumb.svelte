<script lang="ts">
  import { loadPreview, type ThumbCache } from './thumbCache';

  // The small picture beside a list row. A row that is only scrolled past asks for nothing.
  let {
    cache,
    id,
    rev,
    fill = false,
    size,
  }: { cache: ThumbCache; id: number; rev: string | null; fill?: boolean; size?: number } = $props();

  const DELAY_MS = 80;
  /** A read that fails may be a passing fault, so a row that stays in sight asks once more. */
  const RETRY_MS = 2000;
  let url = $state<string | null>(null);

  $effect(() => {
    const wanted = id;
    const at = rev;
    let stale = false;
    url = cache.peek(wanted, at) ?? null;
    if (url) return;
    const ask = async (again: boolean) => {
      const r = await loadPreview(cache, wanted, at, () => stale);
      if (stale) return;
      if (r.kind === 'ok') url = r.url;
      else if (again) timer = setTimeout(() => ask(false), RETRY_MS);
    };
    let timer = setTimeout(() => ask(true), DELAY_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });
</script>

<span class="thumb" class:fill style:width={size ? `${size}px` : null} style:height={size ? `${size}px` : null}>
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
  .fill {
    display: block;
    width: 100%;
    height: 100%;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
