<script lang="ts">
  import type { InterruptedExport } from './api';
  import { interruptedNotice } from './exportText';

  type Props = {
    /** Found at this start; null when the last export ended normally. */
    found: InterruptedExport | null;
  };
  let { found }: Props = $props();

  let dismissed = $state(false);
  let open = $state(false);
  let notice = $derived(found ? interruptedNotice(found) : null);
</script>

{#if notice && !dismissed}
  <div class="interrupted" class:problem={notice.names.length > 0} role={notice.names.length ? 'alert' : 'status'}>
    <p>{open ? notice.text : notice.summary}</p>
    {#if open && notice.names.length}
      <ul>
        {#each notice.names as name (name)}
          <li>{name}</li>
        {/each}
      </ul>
    {/if}
    <div class="actions">
      <button aria-expanded={open} onclick={() => (open = !open)}>{open ? 'Hide details' : 'Show details'}</button>
      <button onclick={() => (dismissed = true)}>Dismiss</button>
    </div>
  </div>
{/if}

<style>
  .interrupted {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    flex: none;
    gap: var(--space-1);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    overflow-wrap: anywhere;
  }
  .problem p,
  .problem ul {
    color: var(--color-danger);
  }
  p,
  ul {
    margin: 0;
  }
  ul {
    padding-left: var(--space-3);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    max-width: 100%;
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
</style>
