<script lang="ts">
  import type { ConflictPolicy, ExportPreview, ExportReport, ImportProgress } from './api';
  import {
    effectivePolicy,
    formatBytes,
    resultRows,
    runningView,
    summarizePreview,
    type ExportSnapshot,
  } from './exportJob';
  import { exportLines } from './exportText';

  let {
    snapshot,
    stage,
    progress,
    cancelling,
    report,
    preview,
    onchoose,
    onstart,
    oncancel,
    ondismiss,
  }: {
    snapshot: ExportSnapshot;
    stage: 'confirm' | 'running' | 'review' | 'done';
    progress: ImportProgress | null;
    cancelling: boolean;
    report: ExportReport | null;
    preview: ExportPreview | null;
    onchoose: () => void;
    onstart: (policy: ConflictPolicy) => void;
    oncancel: () => void;
    ondismiss: () => void;
  } = $props();

  let choice = $state<ConflictPolicy>('skip');
  const summary = $derived(preview ? summarizePreview(preview) : null);
  const differing = $derived(preview?.conflicts.filter((c) => c.kind === 'different') ?? []);
  const view = $derived(runningView(progress));
</script>

<div class="panel" role="status">
  {#if stage === 'confirm'}
    <p>
      Copy the original files of {snapshot.items.length} {snapshot.items.length === 1 ? 'photo' : 'photos'} to a folder you choose. Originals are
      copied unchanged, so they keep their GPS location and camera details. Nothing already in that folder is
      replaced.
    </p>
    {#if snapshot.missing > 0}
      <p class="muted">
        {snapshot.missing} listed {snapshot.missing === 1 ? 'photo has' : 'photos have'} a missing original and will
        not be exported.
      </p>
    {/if}
    <div class="row">
      <button class="btn primary" disabled={snapshot.items.length === 0} onclick={onchoose}>Choose folder…</button>
      <button class="btn" onclick={ondismiss}>Cancel</button>
    </div>
  {:else if stage === 'review' && summary}
    <p>
      {summary.fresh} new {summary.fresh === 1 ? 'file' : 'files'} will be copied.
      {#if summary.identical + summary.different + summary.blocked + summary.sharedNames === 0}
        Nothing in the folder has a matching name.
      {/if}
    </p>
    {#if summary.identical > 0}
      <p class="muted">{summary.identical} already in the folder with identical contents; these are never rewritten.</p>
    {/if}
    {#if summary.blocked > 0}
      <p class="muted">{summary.blocked} match a folder or a link; these are never replaced.</p>
    {/if}
    {#if summary.sharedNames > 0}
      <p class="muted">{summary.sharedNames} share a name with another photo in this export and are saved as “name (2)”.</p>
    {/if}
    {#if summary.different > 0}
      <p>{summary.different} {summary.different === 1 ? 'file in the folder has' : 'files in the folder have'} the same name but different contents:</p>
      <ul class="conflicts">
        {#each differing as c (c.id)}
          <li><span class="name">{c.name}</span> <span class="muted">{formatBytes(c.existingBytes)} there, {formatBytes(c.newBytes)} new</span></li>
        {/each}
      </ul>
      <label class="opt"><input type="radio" bind:group={choice} value="skip" /> Keep the files in the folder and skip these photos.</label>
      <label class="opt"><input type="radio" bind:group={choice} value="rename" /> Keep both (save the new ones as “name (2)”).</label>
      <label class="opt"><input type="radio" bind:group={choice} value="replace" /> Replace the {summary.different === 1 ? 'file' : 'files'} in the folder. This cannot be undone from here.</label>
      {#if choice === 'replace'}
        <p class="muted">
          Only the files listed above are replaced, and only if each is still exactly as shown now. Each new copy is
          checked against the original before it takes the old file’s place.
        </p>
      {/if}
    {/if}
    <div class="row">
      <button class="btn primary" onclick={() => summary && onstart(effectivePolicy(choice, summary))}>
        {choice === 'replace' && summary.canReplace ? `Replace ${summary.different} and export` : 'Export'}
      </button>
      <button class="btn" onclick={ondismiss}>Cancel</button>
    </div>
  {:else if stage === 'running'}
    {#if view.stage === 'copying' && progress}
      <div class="row">
        <span class="grow">Exporting {progress.done} of {progress.total} files</span>
        <button class="btn" onclick={oncancel} disabled={cancelling || !view.canCancel}>{cancelling ? 'Cancelling' : 'Cancel'}</button>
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
    <details>
      <summary>Each photo ({report.results.length})</summary>
      <ul>
        {#each resultRows(report, snapshot) as row (row.id)}
          <li><span class="name">{row.label}</span> <span class="muted">{row.text}</span></li>
        {/each}
      </ul>
    </details>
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
  .muted {
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
  .conflicts {
    max-height: 160px;
    overflow: auto;
    margin: 0;
    padding-left: var(--space-3);
  }
  details ul {
    max-height: 200px;
    overflow: auto;
    margin: var(--space-2) 0 0;
    padding-left: var(--space-3);
  }
  .name {
    overflow-wrap: anywhere;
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
    color: var(--color-on-accent);
  }
</style>
