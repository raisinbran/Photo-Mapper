<script lang="ts">
  import type { ExportReport, ImportProgress } from './api';
  import { exportLines } from './exportText';

  let {
    count,
    stage,
    progress,
    cancelling,
    report,
    onstart,
    oncancel,
    ondismiss,
  }: {
    count: number;
    stage: 'confirm' | 'running' | 'done';
    progress: ImportProgress | null;
    cancelling: boolean;
    report: ExportReport | null;
    onstart: (rename: boolean) => void;
    oncancel: () => void;
    ondismiss: () => void;
  } = $props();

  let rename = $state(false);
</script>

<div class="panel" role="status">
  {#if stage === 'confirm'}
    <p>
      Copy the original files of {count} {count === 1 ? 'photo' : 'photos'} to a folder you choose. Originals are
      copied unchanged, so they keep their GPS location and camera details. Nothing already in that folder is
      replaced.
    </p>
    <label class="opt">
      <input type="checkbox" bind:checked={rename} />
      If a file with the same name exists, keep both (save as “name (2)”). Otherwise it is skipped.
    </label>
    <div class="row">
      <button class="btn primary" onclick={() => onstart(rename)}>Choose folder…</button>
      <button class="btn" onclick={ondismiss}>Cancel</button>
    </div>
  {:else if stage === 'running'}
    {#if progress}
      <div class="row">
        <span class="grow">Exporting {progress.done} of {progress.total} files</span>
        <button class="btn" onclick={oncancel} disabled={cancelling}>{cancelling ? 'Cancelling' : 'Cancel'}</button>
      </div>
      <progress max={progress.total} value={progress.done} aria-label="Export progress"></progress>
    {:else}
      <span>Choose a folder in the window that opened.</span>
    {/if}
  {:else if report}
    <div class="row">
      <div class="grow">
        {#each exportLines(report) as line}
          <p>{line}</p>
        {/each}
      </div>
      <button class="btn" onclick={ondismiss}>Dismiss</button>
    </div>
  {/if}
</div>

<style>
  .panel {
    position: absolute;
    left: var(--space-card-pad);
    right: var(--space-card-pad);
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
    z-index: 3;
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
  .opt {
    display: flex;
    gap: var(--space-2);
    font-size: var(--text-sm);
  }
  progress {
    width: 100%;
    accent-color: var(--color-accent);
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
  .btn.primary {
    background: var(--color-accent);
    color: var(--color-on-accent, #fff);
  }
</style>
