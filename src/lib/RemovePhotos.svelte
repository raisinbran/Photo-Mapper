<script lang="ts">
  import { tick } from 'svelte';

  /** The most photos one removal may take; the library refuses more. */
  const MAX_BATCH = 10_000;

  type Props = {
    /** Ids of the selected photos. */
    ids: readonly number[];
    /** True while an import, export, relink, backup, restore or removal runs. */
    blocked: boolean;
    /** Removes the photos, reloads and reports the outcome itself; never rejects. */
    onremove: (ids: number[]) => Promise<void>;
  };
  let { ids, blocked, onremove }: Props = $props();

  const photos = (n: number) => (n === 1 ? '1 photo' : `${n} photos`);

  let asking = $state(false);
  let busy = $state(false);
  let note = $state<string | null>(null);
  let root: HTMLElement | undefined;

  const tooMany = $derived(ids.length > MAX_BATCH);

  // The photos removed must be the ones the person saw counted: if the selection changes while the
  // question is open, the question closes and nothing is removed.
  const seen = $derived(ids.join(','));
  let askedFor = '';
  $effect(() => {
    if (asking && !busy && seen !== askedFor) {
      void close(false);
      note = 'The selection changed, so nothing was removed.';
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
    askedFor = seen;
    asking = true;
    void tick().then(() => root?.querySelector<HTMLElement>('[data-cancel]')?.focus());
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

  /**
   * The question and its note lie over the page, so using anything else puts them away. A button
   * pressed with the keyboard sends a click but no pointerdown, so both are heard.
   */
  function away(e: Event) {
    if (busy || root?.contains(e.target as Node)) return;
    asking = false;
    note = null;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !busy) {
      e.stopPropagation();
      void close(true);
    }
  }
</script>

<svelte:window onpointerdown={away} onclickcapture={away} />

<div class="remove" bind:this={root}>
  <button data-open aria-expanded={asking} disabled={blocked || busy || ids.length === 0} onclick={open}>Remove…</button>
  {#if asking}
    <div class="confirm" role="group" aria-labelledby="remove-question">
      <p id="remove-question">
        {#if tooMany}
          That is {ids.length} photos. Select {MAX_BATCH.toLocaleString('en-US')} or fewer.
        {:else}
          Remove {photos(ids.length)} from the library?
        {/if}
      </p>
      <p class="hint">
        Your files stay on your disk. Flags, projects and tags for these photos are lost.
      </p>
      <div class="row">
        <button class="danger" data-confirm disabled={busy || blocked || ids.length === 0 || tooMany} {onkeydown} onclick={remove}>
          {busy ? 'Removing…' : 'Remove'}
        </button>
        <button data-cancel disabled={busy} {onkeydown} onclick={() => close(true)}>Cancel</button>
      </div>
    </div>
  {/if}
  {#if note}
    <p class="hint note" role="status">{note}</p>
  {/if}
</div>

<style>
  .remove {
    position: relative;
  }
  /* Over the page, not in it, so the photos never move under the pointer. */
  .confirm,
  .note {
    position: absolute;
    top: calc(100% + var(--space-1));
    right: 0;
    z-index: 3;
    width: 260px;
    padding: var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
  }
  .confirm {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .row {
    display: flex;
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
  button {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
    white-space: nowrap;
    cursor: pointer;
  }
  button.danger {
    border-color: var(--color-danger);
    color: var(--color-danger);
  }
  button:disabled {
    cursor: default;
    opacity: 0.6;
  }
</style>
