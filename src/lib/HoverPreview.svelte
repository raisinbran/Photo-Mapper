<script lang="ts">
  import { untrack } from 'svelte';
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
    /** How far the marker is from the card's middle, when the card was kept inside the map. */
    aim?: number;
    /** The picture is on screen as of the frame starting at `at` (for the hover timer). */
    onshown?: (id: number, cached: boolean, at: number) => void;
    /** The card shows no picture, so there is nothing to time. */
    onnone?: (id: number) => void;
  };
  let { cache, id, rev, label, shared, x, y, below, aim = 0, onshown, onnone }: Props = $props();

  let url = $state<string | null>(null);
  let failed = $state(false);
  let late = $state(false);
  /** The picture was already in memory when the card first asked for it. */
  let fromCache = false;
  /** The photo the card was last opened for; a rerun for the same photo keeps `fromCache`. */
  let openedFor: string | null = null;

  // While this card shows, automatic picture loading steps aside so its reads are not displaced.
  $effect(() => cache.acquireForeground());

  $effect(() => {
    const wanted = id;
    const r = rev;
    const peeked = shared > 1 ? null : (cache.peek(wanted, r) ?? null);
    url = peeked;
    if (openedFor !== `${wanted}:${r}`) {
      openedFor = `${wanted}:${r}`;
      fromCache = peeked !== null;
    }
    failed = false;
    late = false;
    if (shared > 1) untrack(() => onnone?.(wanted));
    if (shared > 1 || peeked) return;
    let stale = false;
    loadPreview(cache, wanted, r, () => stale).then((res) => {
      if (stale) return;
      if (res.kind === 'ok') url = res.url;
      else if (res.kind === 'missing') failed = true;
      else late = true;
      if (res.kind !== 'ok') onnone?.(wanted);
    });
    return () => {
      stale = true;
    };
  });

  /** Reports the first frame after the picture has loaded and decoded. A picture that fails to
   *  decode is reported as no picture, so it never counts as a timed sample. */
  function loadedPicture(img: HTMLImageElement) {
    // A card already removed can still get its picture's load event; its props are gone by then.
    if (!onshown || !img.isConnected) return;
    const shownId = id;
    const cached = fromCache;
    const src = img.src;
    const current = () => img.isConnected && img.src === src;
    const decoded = typeof img.decode === 'function' ? img.decode() : Promise.resolve();
    decoded.then(
      () =>
        requestAnimationFrame((at) => {
          if (current()) onshown(shownId, cached, at);
        }),
      () => {
        if (current()) onnone?.(shownId);
      },
    );
  }

  /** The picture could not be shown: fall back to "No preview" and report no picture. */
  function brokenPicture(img: HTMLImageElement) {
    if (!url || img.src !== url) return;
    url = null;
    failed = true;
    onnone?.(id);
  }
</script>

<!-- Decorative help only: it never takes focus or pointer events, and the list and the click
     path give the same information, so it carries no role. -->
<div
  class="hover"
  class:below
  data-side={below ? 'below' : 'above'}
  style:left="{x}px"
  style:top="{y}px"
  style:--arrow-pos="calc(50% + {aim}px)"
  aria-hidden="true"
>
  {#if shared > 1}
    <p>{shared} photos at this spot</p>
  {:else}
    {#if url}
      <img
        src={url}
        alt=""
        onload={(e) => loadedPicture(e.currentTarget as HTMLImageElement)}
        onerror={(e) => brokenPicture(e.currentTarget as HTMLImageElement)}
      />
    {:else if failed}
      <p>No preview</p>
    {:else if late}
      <p>Not loaded</p>
    {:else}
      <div class="wait"></div>
    {/if}
    <p class="name">{label}</p>
  {/if}
  <span class="pm-arrow"></span>
</div>

<style>
  .hover {
    position: absolute;
    transform: translate(-50%, calc(-100% - 14px));
    width: calc(13rem * var(--photo-scale, 1));
    padding: var(--space-1);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card);
    filter: var(--shadow-bubble);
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
    height: calc(9rem * var(--photo-scale, 1));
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
