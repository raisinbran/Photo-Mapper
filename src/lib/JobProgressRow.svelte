<script lang="ts">
  /**
   * A long job's progress, as Scribe shows its final transcript: a line saying what is being done,
   * if there is more to say than the stage, then the bar with the stage in it, the share done and
   * the time left.
   */
  import { estimateLeftMs, formatPercent, formatTimeLeft, type JobProgress } from './jobProgress';
  import ProgressBar from './ProgressBar.svelte';

  let { name, progress, startedAt, detail = null, paused = false, waiting = 'Getting ready…' }: {
    /** What is being made, for a screen reader. */
    name: string;
    /** Null before the first report. */
    progress: JobProgress | null;
    /** When the work began (`Date.now()`), or null while it waits its turn. */
    startedAt: number | null;
    /** Such as which picture of Google's map is being taken. */
    detail?: string | null;
    /** The work waits for the person, so there is no time left to tell; the wait is not counted. */
    paused?: boolean;
    /** What the bar says before the first report. */
    waiting?: string;
  } = $props();

  let left = $state<number | null>(null);
  let pausedMs = 0;
  $effect(() => {
    if (!paused) return;
    const since = Date.now();
    return () => (pausedMs += Date.now() - since);
  });
  // Once a second rather than at every report, so the time can be read.
  $effect(() => {
    const timer = setInterval(() => {
      left = progress && startedAt !== null ? estimateLeftMs(progress.fraction, Date.now() - startedAt - pausedMs) : null;
    }, 1_000);
    return () => clearInterval(timer);
  });
</script>

<div class="job">
  {#if detail}
    <p class="detail" role="status">{detail}</p>
  {/if}
  <div class="line">
    <ProgressBar label={name} text={progress?.label ?? waiting} fraction={progress?.fraction ?? null} />
    <span class="percent">{progress ? formatPercent(progress.fraction) : '—'}</span>
    <span class="left">{paused ? 'Paused' : !progress ? '' : left === null ? 'Estimating…' : formatTimeLeft(left)}</span>
  </div>
</div>

<style>
  /* The percent and the time have fixed widths and even digits, so a report moves nothing. */
  .job {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: min(440px, 90%);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-card);
    box-shadow: var(--shadow-overlay);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .detail {
    margin: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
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
