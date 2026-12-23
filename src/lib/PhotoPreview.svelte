<script lang="ts">
  import { api } from './api';

  // `rev` changes when a changed file is re-imported under the same id, so the preview is
  // requested again; an answer for an earlier id or revision is dropped.
  let { id, rev, label }: { id: number; rev: string | null; label: string } = $props();

  let url = $state<string | null>(null);
  let failure = $state<string | null>(null);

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
</script>

<div class="preview" aria-busy={!url && !failure}>
  {#if url}
    <img src={url} alt={`Preview of ${label}`} />
  {:else if failure}
    <p>{failure}</p>
  {/if}
</div>

<style>
  .preview {
    display: grid;
    place-items: center;
    height: 180px;
    /* The panel above the list scrolls; without this the preview is squeezed to a line. */
    flex-shrink: 0;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    overflow: hidden;
  }
  img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  p {
    margin: 0;
    padding: var(--space-2);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    text-align: center;
  }
</style>
