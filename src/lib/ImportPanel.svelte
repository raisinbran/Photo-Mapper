<script lang="ts">
  import type { ImportProgress, ImportReport } from './api';
  import { libraryLine, reasonText, summaryLines } from './importText';
  import ProgressBar from './ProgressBar.svelte';

  let {
    running,
    progress,
    cancelling,
    report,
    oncancel,
    ondismiss,
  }: {
    running: boolean;
    progress: ImportProgress | null;
    cancelling: boolean;
    report: ImportReport | null;
    oncancel: () => void;
    ondismiss: () => void;
  } = $props();

  const hidden = $derived(report ? Math.max(0, report.duplicates + report.failed - report.problems.length) : 0);
</script>

{#if running}
  <div class="panel" role="status">
    {#if progress}
      <div class="row">
        <span class="grow">Importing {progress.done} of {progress.total} files</span>
        <button class="btn" onclick={oncancel} disabled={cancelling}>
          {cancelling ? 'Cancelling' : 'Cancel'}
        </button>
      </div>
      <div><ProgressBar label="Import progress" text="" fraction={progress.total > 0 ? progress.done / progress.total : null} /></div>
    {:else}
      <span>Choose photos in the window that opened.</span>
    {/if}
  </div>
{:else if report}
  <div class="panel" role="status">
    <div class="row">
      <div class="grow">
        {#each summaryLines(report) as line}
          <p>{line}</p>
        {/each}
        <p class="muted">{libraryLine(report.counts)}</p>
      </div>
      <button class="btn" onclick={ondismiss}>Dismiss</button>
    </div>
    {#if report.problems.length > 0}
      <details>
        <summary>Files not imported ({report.duplicates + report.failed})</summary>
        <ul>
          {#each report.problems as p}
            <li><span class="name">{p.name}</span> <span class="muted">{reasonText(p.reason)}</span></li>
          {/each}
        </ul>
        {#if hidden > 0}
          <p class="muted">and {hidden} more.</p>
        {/if}
      </details>
    {/if}
  </div>
{/if}

<style>
  .panel {
    position: absolute;
    left: calc(var(--space-card-pad) + var(--map-controls-inset));
    right: calc(var(--space-card-pad) + var(--map-controls-inset));
    top: var(--space-card-pad);
    max-width: 560px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    z-index: 2;
  }
  .row {
    display: flex;
    align-items: flex-start;
    gap: var(--space-3);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  p {
    margin: 0;
  }
  .muted {
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
  .btn {
    flex: none;
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    cursor: pointer;
  }
  details ul {
    max-height: 160px;
    overflow: auto;
    margin: var(--space-2) 0 0;
    padding-left: var(--space-3);
  }
  .name {
    overflow-wrap: anywhere;
  }
</style>
