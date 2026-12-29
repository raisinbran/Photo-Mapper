<script lang="ts">
  import { getVersion as maplibreVersion } from 'maplibre-gl';
  import type { AppInfo } from './api';
  import { versionLine } from './about';
  import type { PictureTimingOutcome, Timings } from './pictureBench';
  import { readyText } from './readyText';

  type BenchResult = { frames: number; p50Ms: number; p95Ms: number; maxMs: number };
  export type BugReportProps = {
    info: AppInfo | null;
    readyMs: number | null;
    /** When the map shown now was made, in ms from page start. */
    readyStartMs?: number | null;
    bench: BenchResult | null;
    benchRunning: boolean;
    onrunbench: () => void;
    pictureTiming: PictureTimingOutcome | null;
    ontimepictures: () => void;
  };
  let { info, readyMs, readyStartMs = null, bench, benchRunning, onrunbench, pictureTiming, ontimepictures }: BugReportProps = $props();

  function probeWebGl() {
    const gl = document.createElement('canvas').getContext('webgl2');
    if (!gl) return { webgl2: false, renderer: 'not available' };
    const ext = gl.getExtension('WEBGL_debug_renderer_info');
    const renderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    return { webgl2: true, renderer: String(renderer) };
  }
  const gl = probeWebGl();
  const ms = (v: number) => `${v.toFixed(1)} ms`;

  // Closed until asked for; open again when a speed test brings the person back here.
  // svelte-ignore state_referenced_locally
  let open = $state(benchRunning || bench !== null || pictureTiming !== null);
  let body = $state<HTMLElement>();
  let copied = $state<string | null>(null);
  async function copy() {
    // What is on screen, one line per row: nothing about the library or its photos is in it.
    const rows = [...body!.querySelectorAll('dt')].map(
      (dt) => `${dt.textContent!.trim()}: ${dt.nextElementSibling!.textContent!.replace(/\s+/g, ' ').trim()}`,
    );
    try {
      await navigator.clipboard.writeText([versionLine(info?.appVersion), ...rows].join('\n'));
      copied = 'Copied.';
    } catch {
      copied = 'Could not copy. Select the text instead.';
    }
  }
</script>

{#snippet timed(label: string, t: Timings)}
  {#if t.stops > 0}
    {label}: median {ms(t.p50Ms)}, 95th percentile {ms(t.p95Ms)}, slowest {ms(t.maxMs)}, over
    {t.stops} stops.
  {:else}
    {label}: no stops.
  {/if}
{/snippet}

<details bind:open>
  <summary>Details for bug reports</summary>
  <div class="body" bind:this={body}>
    <dl>
      <dt>Version</dt>
      <dd>{info?.appVersion ?? '-'}, MapLibre {maplibreVersion()}</dd>
      <dt>Schema</dt>
      <dd>Version {info?.schemaVersion ?? '-'} (SQLite {info?.sqliteVersion ?? '-'})</dd>
      <dt>WebGL2</dt>
      <dd>{gl.webgl2 ? 'Available' : 'Not available'} ({gl.renderer})</dd>
      <dt>Web view</dt>
      <dd class="mono">{navigator.userAgent}</dd>
      <dt>Map usable after</dt>
      <dd>{readyText(readyMs, readyStartMs)}</dd>
      <dt>Pan and zoom test</dt>
      <dd>
        {#if bench}
          {bench.frames} frames: median {ms(bench.p50Ms)}, 95th percentile {ms(bench.p95Ms)},
          slowest {ms(bench.maxMs)}
        {:else}
          Not run
        {/if}
      </dd>
      <dt>Map pictures test</dt>
      <dd>
        {#if !pictureTiming}
          Not run
        {:else if !pictureTiming.ok}
          Stopped with no result. {pictureTiming.reason}
        {:else}
          {@render timed('No new preview requests', pictureTiming.fromMemory)}
          {@render timed('Previews requested during the stop', pictureTiming.loaded)}
          Over {pictureTiming.stops} stops (up to {pictureTiming.mostPictures} pictures):
          {pictureTiming.timedOut} not ready within 3 seconds, {pictureTiming.noPictures} with no
          photo to picture, {pictureTiming.allMissing} where no chosen photo had a preview{#if pictureTiming.withMissing > 0},
            {pictureTiming.withMissing} timed without a picture that has no preview{/if}. Moving (every
          round): {pictureTiming.frames} frames, median {ms(pictureTiming.frameP50Ms)}, 95th percentile
          {ms(pictureTiming.frameP95Ms)}.
        {/if}
      </dd>
    </dl>
    <div class="actions">
      <button type="button" class="button" onclick={copy}>Copy details</button>
      <button type="button" class="button" onclick={onrunbench} disabled={benchRunning || readyMs === null}>
        {benchRunning ? 'Running…' : 'Run 5-second test'}
      </button>
      <button type="button" class="button" onclick={ontimepictures} disabled={benchRunning || readyMs === null}>
        Time pictures here
      </button>
    </div>
    {#if copied}<p role="status">{copied}</p>{/if}
  </div>
</details>

<style>
  summary {
    cursor: pointer;
    font-weight: 600;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    margin-top: var(--space-3);
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--space-2) var(--space-4);
    margin: 0;
  }
  dt {
    color: var(--color-text-muted);
  }
  dd,
  p {
    margin: 0;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  .button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
  }
  .button:hover:not(:disabled) {
    background: var(--color-surface-hover);
  }
  .button:disabled {
    opacity: 0.6;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    word-break: break-all;
  }
</style>
