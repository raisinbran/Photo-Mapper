<script lang="ts">
  import { tick } from 'svelte';

  type Props = {
    /** The outcome of the last removal, or null before any. */
    note: { text: string; error: boolean } | null;
    /** Set while the list could not be reloaded after a removal that went through. */
    problem: string | null;
    /** Reloads the list and updates `problem` itself; never rejects. */
    onretry: () => Promise<void>;
  };
  let { note, problem, onretry }: Props = $props();

  let retrying = $state(false);
  let root = $state<HTMLElement>();

  /**
   * Reloads the list again. When it works, the button goes away with the problem; if focus was
   * on it, focus moves to the outcome line so a keyboard user is not dropped at the top of the
   * page. A person who moved elsewhere in the meantime keeps their place.
   */
  async function retry() {
    if (retrying) return;
    retrying = true;
    try {
      await onretry();
    } finally {
      retrying = false;
    }
    await tick();
    const now = document.activeElement;
    if (now && now !== document.body) return;
    root?.querySelector<HTMLElement>('[data-outcome]')?.focus();
  }
</script>

{#if note || problem}
  <div class="remove-note" bind:this={root}>
    {#if note}
      <p
        class="hint"
        class:problem={note.error}
        role={note.error ? 'alert' : 'status'}
        tabindex="-1"
        data-outcome
      >
        {note.text}
      </p>
    {/if}
    {#if problem}
      <p class="hint problem" role="alert">{problem}</p>
      <button data-retry disabled={retrying} onclick={retry}>
        {retrying ? 'Reloading the list…' : 'Reload the list'}
      </button>
    {/if}
  </div>
{/if}

<style>
  .remove-note {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-1);
  }
  .problem {
    color: var(--color-danger);
  }
</style>
