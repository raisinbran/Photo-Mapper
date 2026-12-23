<script lang="ts">
  import type { ConflictPolicy, ExportPreview, ExportReport, ImportProgress } from './api';
  import {
    effectivePolicy,
    policyNotes,
    willCopy,
    formatBytes,
    resultRows,
    runningView,
    summarizePreview,
    type ExportSnapshot,
  } from './exportJob';
  import { exportLines, leftoverNotice, tempLeftNotice } from './exportText';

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
  const policy = $derived(summary ? effectivePolicy(choice, summary) : choice);
  const notes = $derived(summary ? policyNotes(summary, policy) : []);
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
      {willCopy(summary, policy)} {willCopy(summary, policy) === 1 ? 'file' : 'files'} will be copied.
      {#if summary.identical + summary.different + summary.blocked + summary.sharedNames === 0}
        Nothing in the folder has a matching name.
      {/if}
    </p>
    {#if summary.different > 0}
      <p>{summary.different} {summary.different === 1 ? 'file in the folder has' : 'files in the folder have'} the same name but different contents:</p>
      <ul class="conflicts">
        {#each differing as c (c.id)}
          <li><span class="name">{c.name}</span> <span class="muted">{formatBytes(c.existingBytes)} there, {formatBytes(c.newBytes)} new</span></li>
        {/each}
      </ul>
    {/if}
    {#if summary.hasConflicts}
      <label class="opt"><input type="radio" bind:group={choice} value="skip" /> Keep what is in the folder and skip those photos.</label>
      <label class="opt"><input type="radio" bind:group={choice} value="rename" /> Keep both (save the new ones as “name (2)”).</label>
      {#if summary.canReplace}
        <label class="opt"><input type="radio" bind:group={choice} value="replace" /> Replace the {summary.different === 1 ? 'file' : 'files'} with different contents. This cannot be undone from here.</label>
      {/if}
      {#each notes as note}
        <p class="muted">{note}</p>
      {/each}
      {#if policy === 'replace'}
        <p class="muted">
          Only the files listed above are replaced, and only if each still has exactly the contents it has now. Each new
          copy is checked against the original before it takes the old file’s place.
        </p>
      {/if}
    {/if}
    <div class="row">
      <button class="btn primary" onclick={() => summary && onstart(policy)}>
        {policy === 'replace' ? `Replace ${summary.different} and export` : 'Export'}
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
    {@const left = tempLeftNotice(report)}
    {#if left}
      <div role="alert">
        <p>{left.text}</p>
        <ul>
          {#each left.names as name (name)}
            <li><span class="name">{name}</span></li>
          {/each}
        </ul>
      </div>
    {/if}
    {#if leftoverNotice(report)}
      {@const notice = leftoverNotice(report)}
      {#if notice}
        <details open>
          <summary>Possible leftover files ({notice.names.length})</summary>
          <p class="muted">{notice.text}</p>
          <ul>
            {#each notice.names as name (name)}
              <li><span class="name">{name}</span></li>
            {/each}
          </ul>
        </details>
      {/if}
    {/if}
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
    accent-color: var(--color-accent-strong);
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
