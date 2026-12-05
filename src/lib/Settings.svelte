<script lang="ts">
  import { getVersion as maplibreVersion } from 'maplibre-gl';
  import type { AppInfo } from './api';
  import type { ThemeSetting } from './theme';

  type BenchResult = { frames: number; p50Ms: number; p95Ms: number; maxMs: number };
  type Props = {
    theme: ThemeSetting;
    info: AppInfo | null;
    pointCount: number;
    readyMs: number | null;
    onrunbench: () => Promise<BenchResult>;
  };
  let { theme = $bindable(), info, pointCount, readyMs, onrunbench }: Props = $props();

  let bench = $state<BenchResult | null>(null);
  let running = $state(false);

  function probeWebGl() {
    const gl = document.createElement('canvas').getContext('webgl2');
    if (!gl) return { webgl2: false, renderer: 'not available' };
    const ext = gl.getExtension('WEBGL_debug_renderer_info');
    const renderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    return { webgl2: true, renderer: String(renderer) };
  }
  const gl = probeWebGl();

  async function run() {
    running = true;
    try {
      bench = await onrunbench();
    } finally {
      running = false;
    }
  }

  const ms = (v: number) => `${v.toFixed(1)} ms`;
</script>

<div class="screen">
  <h1 tabindex="-1">Settings</h1>

  <section class="card" aria-labelledby="appearance">
    <h2 id="appearance">Appearance</h2>
    <label class="field">
      <span>Theme</span>
      <select bind:value={theme}>
        <option value="system">System</option>
        <option value="light">Light</option>
        <option value="dark">Dark</option>
      </select>
    </label>
  </section>

  <section class="card" aria-labelledby="library">
    <h2 id="library">Library</h2>
    <dl>
      <dt>Contents</dt>
      <dd>{pointCount} synthetic fixture points. Photo import is not available yet.</dd>
      <dt>Profile</dt>
      <dd>{info?.isolatedProfile ? 'Isolated temporary profile' : 'App data folder'}</dd>
      <dt>Schema</dt>
      <dd>Version {info?.schemaVersion ?? '-'} (SQLite {info?.sqliteVersion ?? '-'})</dd>
    </dl>
  </section>

  <section class="card" aria-labelledby="diagnostics">
    <h2 id="diagnostics">Diagnostics</h2>
    <dl>
      <dt>Version</dt>
      <dd>{info?.appVersion ?? '-'}, MapLibre {maplibreVersion()}</dd>
      <dt>WebGL2</dt>
      <dd>{gl.webgl2 ? 'Available' : 'Not available'} ({gl.renderer})</dd>
      <dt>Web view</dt>
      <dd class="mono">{navigator.userAgent}</dd>
      <dt>Map usable after</dt>
      <dd>{readyMs === null ? 'Not ready' : `${Math.round(readyMs)} ms from page start`}</dd>
      <dt>Pan and zoom test</dt>
      <dd>
        {#if bench}
          {bench.frames} frames: median {ms(bench.p50Ms)}, 95th percentile {ms(bench.p95Ms)},
          slowest {ms(bench.maxMs)}
        {:else}
          Not run
        {/if}
      </dd>
    </dl>
    <button class="button" onclick={run} disabled={running || readyMs === null}>
      {running ? 'Running…' : 'Run 5-second test'}
    </button>
  </section>
</div>

<style>
  .screen {
    max-width: 880px;
    padding: var(--space-5) var(--space-6);
    display: flex;
    flex-direction: column;
    gap: var(--space-card-gap);
    overflow-y: auto;
    height: 100%;
  }
  h1 {
    font-size: var(--text-xl);
    font-weight: 600;
    margin: 0 0 var(--space-3);
  }
  h2 {
    font-size: var(--text-md);
    font-weight: 600;
    margin: 0;
  }
  .card {
    background: var(--color-card);
    border-radius: var(--radius);
    padding: var(--space-card-pad);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-3);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-weight: 600;
  }
  select,
  .button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    font-weight: 400;
  }
  .button:hover:not(:disabled) {
    background: var(--color-surface-hover);
  }
  .button:disabled {
    opacity: 0.6;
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
  dd {
    margin: 0;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    word-break: break-all;
  }
</style>
