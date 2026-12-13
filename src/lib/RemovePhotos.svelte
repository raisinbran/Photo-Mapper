<script lang="ts">
  import { tick } from 'svelte';

  /** The most photos one removal may take; the library refuses more. */
  const MAX_BATCH = 10_000;

  type Props = {
    /** Ids of the photos listed now, in list order. */
    listed: readonly number[];
    selectedId: number | null;
    /** True while an import, export, relink, backup, restore or removal runs. */
    blocked: boolean;
    /** Removes the photos, reloads and reports the outcome itself; never rejects. */
    onremove: (ids: number[]) => Promise<void>;
  };
  let { listed, selectedId, blocked, onremove }: Props = $props();

  const photos = (n: number) => (n === 1 ? '1 photo' : `${n} photos`);

  let asking = $state(false);
  // Chosen by the person and never switched for them, as in the projects and tags bar.
  let which = $state<'selected' | 'listed'>('selected');
  let busy = $state(false);
  let note = $state<string | null>(null);
  let root: HTMLElement | undefined;

  const selectedListed = $derived(selectedId !== null && listed.includes(selectedId) ? selectedId : null);
  const ids = $derived(which === 'selected' ? (selectedListed === null ? [] : [selectedListed]) : [...listed]);
  const tooMany = $derived(ids.length > MAX_BATCH);

  // The photos removed must be the ones the person saw counted: if the list or the selection
  // changes while the question is open, the question closes and nothing is removed.
  const seen = $derived(`${selectedId}|${listed.join(',')}`);
  let askedFor = '';
  $effect(() => {
    if (asking && !busy && seen !== askedFor) {
      void close(false);
      note = 'The list changed, so nothing was removed.';
    }
  });

  /**
   * Closes the question. Cancel and Escape move focus back to the button that opened it. When it
   * closes by itself (the removal finished, or the list changed), focus moves only if it was lost
   * with the question, and only to that button while it is still there and enabled; a person
   * who moved elsewhere in the meantime keeps their place.
   */
  async function close(byPerson: boolean) {
    asking = false;
    await tick();
    const now = document.activeElement;
    if (!byPerson && now && now !== document.body) return;
    const opener = root?.querySelector<HTMLButtonElement>('[data-open]');
    if (opener && !opener.disabled) opener.focus();
  }

  function open() {
    if (blocked || busy) return;
    note = null;
    which = 'selected';
    askedFor = seen;
    asking = true;
    void tick().then(() => root?.querySelector<HTMLElement>('[aria-label="Which photos to remove"]')?.focus());
  }

  async function remove() {
    if (blocked || busy || ids.length === 0 || tooMany) return;
    const chosen = [...ids];
    busy = true;
    try {
      await onremove(chosen);
    } finally {
      busy = false;
      void close(false);
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !busy) void close(true);
  }
</script>

<div class="remove" bind:this={root}>
  {#if asking}
    <div class="confirm" role="group" aria-labelledby="remove-question">
      <select
        aria-label="Which photos to remove"
        value={which}
        disabled={busy}
        {onkeydown}
        onchange={(e) => (which = e.currentTarget.value === 'listed' ? 'listed' : 'selected')}
      >
        <option value="selected">Selected photo</option>
        <option value="listed">Listed photos ({listed.length})</option>
      </select>
      <p id="remove-question">
        {#if ids.length === 0}
          Select a photo in the list, or choose the listed photos.
        {:else if tooMany}
          That is {ids.length} photos. Filter the list to {MAX_BATCH.toLocaleString('en-US')} or fewer.
        {:else}
          Remove {photos(ids.length)} from the library?
        {/if}
      </p>
      <p class="hint">
        The files on your disk are not changed or deleted. Their flags and project and tag links are
        removed. You can import the files again later as new photos.
      </p>
      <div class="row">
        <button class="danger" data-confirm disabled={busy || blocked || ids.length === 0 || tooMany} {onkeydown} onclick={remove}>
          {busy ? 'Removing…' : 'Remove'}
        </button>
        <button data-cancel disabled={busy} {onkeydown} onclick={() => close(true)}>Cancel</button>
      </div>
    </div>
  {:else}
    <button data-open disabled={blocked || busy || listed.length === 0} onclick={open}>Remove from library…</button>
  {/if}
  {#if note}
    <p class="hint" role="status">{note}</p>
  {/if}
</div>

<style>
  .remove,
  .confirm {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  p {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text);
    overflow-wrap: anywhere;
  }
  .hint {
    color: var(--color-text-muted);
  }
  select,
  button {
    align-self: flex-start;
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
    max-width: 100%;
    min-width: 0;
    cursor: pointer;
  }
  button.danger {
    border-color: var(--color-danger);
    color: var(--color-danger);
  }
  select:disabled,
  button:disabled {
    cursor: default;
    opacity: 0.6;
  }
</style>
