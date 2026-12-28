<script module lang="ts">
  /** Holding an arrow key passes photos by; only one stayed on this long is read in full. */
  export const SETTLE_MS = 200;
  /** Large reads run one at a time, so they never take both of the places thumbnails use. */
  let reading: Promise<unknown> = Promise.resolve();
</script>

<script lang="ts">
  import { api, type Point } from './api';
  import { tooltip } from './tooltip';

  type Props = {
    photo: Point;
    /** Moves to the photo before (-1) or after (1) this one in the list. */
    onstep: (delta: number) => void;
    onshow: (id: number) => void;
    onclose: () => void;
  };
  let { photo, onstep, onshow, onclose }: Props = $props();

  let url = $state<string | null>(null);
  let problem = $state<string | null>(null);
  let root: HTMLDivElement;

  $effect(() => root.focus());

  // The small preview shows at once; the larger picture replaces it when it has been read.
  $effect(() => {
    const id = photo.id;
    void photo.rev;
    let stale = false;
    let sharp = false;
    const made: string[] = [];
    url = null;
    problem = null;
    const put = (bytes: ArrayBuffer) => {
      const next = URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' }));
      made.push(next);
      url = next;
    };
    api.thumbnail(id).then(
      (b) => !stale && !sharp && put(b),
      () => {},
    );
    const timer = setTimeout(() => {
      reading = reading.then(() => {
        if (stale) return;
        return api.photoView(id).then(
          (b) => {
            if (stale) return;
            sharp = true;
            put(b);
          },
          (e) => {
            if (!stale) problem = `Only the small preview is available: ${e}`;
          },
        );
      });
    }, SETTLE_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
      for (const u of made) URL.revokeObjectURL(u);
    };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose();
    else if (e.key === 'ArrowLeft') onstep(-1);
    else if (e.key === 'ArrowRight') onstep(1);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="viewer" role="dialog" aria-label={photo.label} tabindex="-1" bind:this={root} {onkeydown}>
  <header>
    <strong>{photo.label}</strong>
    <button disabled={photo.lat === null || photo.lon === null} onclick={() => onshow(photo.id)}>Show on map</button>
    <button class="icon" aria-label="Previous photo" use:tooltip={'Previous (←)'} onclick={() => onstep(-1)}>‹</button>
    <button class="icon" aria-label="Next photo" use:tooltip={'Next (→)'} onclick={() => onstep(1)}>›</button>
    <button class="icon" aria-label="Close" use:tooltip={'Close (Esc)'} onclick={onclose}>×</button>
  </header>
  <div class="stage">
    {#if url}<img src={url} alt={`Photo ${photo.label}`} />{/if}
  </div>
  {#if problem}<p role="status">{problem}</p>{/if}
</div>

<style>
  .viewer {
    position: absolute;
    inset: var(--space-card-gap);
    z-index: 6;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-card-pad);
    border-radius: var(--radius);
    background: var(--color-card);
  }
  .viewer:focus-visible {
    outline: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  strong {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-control);
    white-space: nowrap;
    cursor: pointer;
  }
  .icon {
    width: var(--control-height);
    padding: 0;
  }
  button:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .stage {
    flex: 1;
    min-height: 0;
    display: grid;
    /* One track the size of the box: WebKit ignores a percentage max-height in an automatic row. */
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
  }
  img {
    width: 100%;
    height: 100%;
    min-height: 0;
    object-fit: contain;
  }
  p {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
</style>
