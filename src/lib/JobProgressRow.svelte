<script lang="ts">
  /**
   * A long job's progress on one row, as Scribe shows its final transcript: the bar with the stage
   * in it, the share done and the time left.
   */
  import { estimateLeftMs, formatPercent, formatTimeLeft, type JobProgress } from './jobProgress';
  import ProgressBar from './ProgressBar.svelte';

  let { name, progress, startedAt }: {
    /** What is being made, for a screen reader. */
    name: string;
    /** Null before the first report. */
    progress: JobProgress | null;
    /** When the work began (`Date.now()`), or null while it waits its turn. */
    startedAt: number | null;
  } = $props();

  let left = $state<number | null>(null);
  // Once a second rather than at every report, so the time can be read.
  $effect(() => {
    const timer = setInterval(() => {
      left = progress && startedAt !== null ? estimateLeftMs(progress.fraction, Date.now() - startedAt) : null;
    }, 1_000);
    return () => clearInterval(timer);
  });
</script>

<div class="job">
  <ProgressBar label={name} text={progress?.label ?? 'Getting ready…'} fraction={progress?.fraction ?? null} />
  <span class="percent">{progress ? formatPercent(progress.fraction) : '—'}</span>
  <span class="left">{!progress ? '' : left === null ? 'Estimating…' : formatTimeLeft(left)}</span>
</div>

<style>
  /* The percent and the time have fixed widths and even digits, so a report moves nothing. */
  .job {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: min(440px, 90%);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-card);
    box-shadow: var(--shadow-overlay);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .percent {
    flex: none;
    min-width: 6ch;
    font-weight: 600;
    text-align: end;
  }
  .left {
    flex: none;
    min-width: 12ch;
    color: var(--color-text-muted);
  }
</style>
