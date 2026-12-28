<script lang="ts">
  import { api } from './api';

  // `rev` changes when a changed file is re-imported under the same id, so the preview is
  // requested again; an answer for an earlier id or revision is dropped.
  let { id, rev, label }: { id: number; rev: string | null; label: string } = $props();

  let url = $state<string | null>(null);
  let failure = $state<string | null>(null);
  /** Width over height of the picture, so that its frame fits it with nothing left over. */
  let shape = $state(4 / 3);

  $effect(() => {
    const wanted = id;
    void rev;
    let current: string | null = null;
    let stale = false;
    url = null;
    failure = null;
    api
      .thumbnail(wanted)
      .then((bytes) => {
        if (stale) return;
        current = URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' }));
        url = current;
      })
      .catch((e) => {
        if (!stale) failure = `No preview: ${e}`;
      });
    return () => {
      stale = true;
      if (current) URL.revokeObjectURL(current);
    };
  });

  function measure(img: HTMLImageElement) {
    if (img.naturalWidth > 0 && img.naturalHeight > 0) shape = img.naturalWidth / img.naturalHeight;
  }
</script>

<div class="preview" aria-busy={!url && !failure} style:--shape={shape}>
  {#if url}
    <img src={url} alt={`Preview of ${label}`} onload={(e) => measure(e.currentTarget as HTMLImageElement)} />
  {:else if failure}
    <p>{failure}</p>
  {/if}
</div>

<style>
  /* As wide as the column allows without growing taller than --preview-height. The default is
     smaller in a short window, so a list below keeps some rows. */
  .preview {
    display: grid;
    place-items: center;
    width: min(100%, calc(var(--preview-height, clamp(96px, 20vh, 180px)) * var(--shape)));
    aspect-ratio: var(--shape);
    flex-shrink: 0;
    margin: 0 auto;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    overflow: hidden;
  }
  img {
    width: 100%;
    height: 100%;
    min-height: 0;
    object-fit: cover;
  }
  p {
    margin: 0;
    padding: var(--space-2);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    text-align: center;
  }
</style>
