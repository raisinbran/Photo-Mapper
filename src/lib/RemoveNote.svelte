<script lang="ts">
  import { tick } from 'svelte';

  type Props = {
    /** The outcome of the last removal, or null before any. */
    note: { text: string; error: boolean } | null;
    /** Set while the list could not be reloaded after a removal that went through. */
    problem: string | null;
    /** Reloads the list and updates `problem` itself; never rejects. */
    onretry: () => Promise<void>;
    /** Given where the outcome line takes room from other things. */
    ondismiss?: () => void;
  };
  let { note, problem, onretry, ondismiss }: Props = $props();

  let retrying = $state(false);
  let root = $state<HTMLElement>();

  /**
   * A removal can empty the list, taking the Remove button and the list with it. Once the panel has
   * had its turn to put focus back, focus that was lost moves to the outcome line, so a keyboard
   * user hears the result and keeps a place on the page.
   */
  $effect(() => {
    if (!note) return;
    const timer = setTimeout(() => {
      const now = document.activeElement;
      if (now && now !== document.body) return;
      root?.querySelector<HTMLElement>('[data-outcome]')?.focus();
    }, 0);
    return () => clearTimeout(timer);
  });

  /**
   * Reloads the list again. If focus was lost while the button was disabled, it goes back to the
   * button when the reload failed, or to the outcome line when the button went away with the
   * problem, so a keyboard user is not dropped at the top of the page. A person who moved
   * elsewhere in the meantime keeps their place.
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
    const button = root?.querySelector<HTMLButtonElement>('[data-retry]');
    if (button && !button.disabled) button.focus();
    else root?.querySelector<HTMLElement>('[data-outcome]')?.focus();
  }
</script>

{#if note || problem}
  <div class="remove-note" bind:this={root}>
    {#if note}
      <p
        class="hint"
        class:problem={note.error}
        role={note.error ? 'alert' : 'status'}
        aria-label={note.text}
        tabindex="-1"
        data-outcome
      >
        {note.text}
      </p>
    {/if}
    {#if note && !problem && ondismiss}
      <button type="button" class="dismiss" onclick={ondismiss}>Dismiss</button>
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
  p {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    overflow-wrap: anywhere;
  }
  .problem {
    color: var(--color-danger);
  }
  button {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
    max-width: 100%;
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .dismiss {
    align-self: flex-start;
    padding: 0;
    border: none;
    background: none;
    color: var(--color-accent-text);
    font-size: var(--text-sm);
    cursor: pointer;
  }
</style>
