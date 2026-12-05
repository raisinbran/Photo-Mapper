<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { api, type Anchor, type AppInfo, type CatalogCounts, type ImportProgress, type ImportReport } from './lib/api';
  import { createFlagger } from './lib/flags';
  import { inBounds, type Bounds } from './lib/geo';
  import Icon from './lib/Icon.svelte';
  import ImportPanel from './lib/ImportPanel.svelte';
  import MapView from './lib/MapView.svelte';
  import PointList from './lib/PointList.svelte';
  import Settings from './lib/Settings.svelte';
  import { applyTheme, loadThemeSetting } from './lib/theme';
  import { tooltip } from './lib/tooltip';

  type Scope = 'all' | 'view';

  let screen = $state<'map' | 'settings'>('map');
  let theme = $state(loadThemeSetting());
  let info = $state<AppInfo | null>(null);
  let anchors = $state.raw<Anchor[]>([]);
  const flagged = new SvelteSet<number>();
  const flagPending = new SvelteSet<number>();
  const toggleFlagOf = createFlagger(flagged, flagPending, api.setFlag);
  let selectedId = $state<number | null>(null);
  let bounds = $state<Bounds | null>(null);
  let scope = $state<Scope>(localStorage.getItem('pm.scope') === 'view' ? 'view' : 'all');
  let readyMs = $state<number | null>(null);
  let error = $state<string | null>(null);
  let mapView = $state<MapView>();
  type BenchResult = { frames: number; p50Ms: number; p95Ms: number; maxMs: number };
  let bench = $state<BenchResult | null>(null);
  let benchRunning = $state(false);
  let counts = $state<CatalogCounts | null>(null);
  let importing = $state(false);
  let cancelling = $state(false);
  let importProgress = $state<ImportProgress | null>(null);
  let importReport = $state<ImportReport | null>(null);

  const visible = $derived(
    scope === 'view' && bounds ? anchors.filter((a) => inBounds(a, bounds!)) : anchors,
  );
  const selected = $derived(anchors.find((a) => a.id === selectedId) ?? null);

  $effect(() => applyTheme(theme));
  $effect(() => localStorage.setItem('pm.scope', scope));

  onMount(async () => {
    try {
      info = await api.appInfo();
      const list = await api.listAnchors();
      for (const a of list) if (a.flagged) flagged.add(a.id);
      anchors = list;
    } catch (e) {
      error = `The library could not be opened: ${e}`;
      return;
    }
    try {
      counts = await api.checkFiles();
    } catch (e) {
      error = `Photo files could not be checked: ${e}`;
    }
  });

  async function importPhotos() {
    if (importing) return;
    importing = true;
    cancelling = false;
    importProgress = null;
    importReport = null;
    try {
      const report = await api.importPhotos((p) => (importProgress = p));
      if (report) {
        importReport = report;
        counts = report.counts;
      }
    } catch (e) {
      error = `Photos could not be imported: ${e}`;
    } finally {
      importing = false;
    }
  }

  async function cancelImport() {
    cancelling = true;
    await api.cancelImport();
  }

  async function toggleFlag(id: number) {
    try {
      await toggleFlagOf(id);
    } catch (e) {
      error = `The flag could not be saved: ${e}`;
    }
  }

  /** The result lives here, not in Settings, because the test shows the map and so unmounts Settings. */
  async function runBench(returnTo: 'map' | 'settings'): Promise<BenchResult | null> {
    if (benchRunning || !mapView) return null;
    benchRunning = true;
    try {
      screen = 'map';
      await tick();
      bench = await mapView.runBench();
      return bench;
    } finally {
      benchRunning = false;
      screen = returnTo;
    }
  }

  async function onready(ms: number, rendered: number) {
    readyMs = ms;
    if (!info?.bench) return;
    // Bench runs: let the first idle settle, then report to the native side's stdout.
    await new Promise((r) => setTimeout(r, 1000));
    const result = await runBench('map');
    if (!result) return;
    const webgl2 = document.createElement('canvas').getContext('webgl2') !== null;
    await api.reportMetrics({ readyMs: ms, webgl2, rendered, ...result, sentMs: performance.now() });
  }
</script>

<div class="shell">
  <nav class="sidebar" aria-label="Main">
    <div class="brand">Photo Mapper</div>
    <button class="nav" aria-current={screen === 'map' ? 'page' : undefined} onclick={() => (screen = 'map')}>
      <Icon name="map" /> Map
    </button>
    <button
      class="nav"
      disabled={importing}
      use:tooltip={'Add JPEG or PNG photos. Originals stay where they are and are never changed.'}
      onclick={importPhotos}
    >
      <Icon name="import" /> Import
    </button>
    <div class="grow"></div>
    <button
      class="nav"
      aria-current={screen === 'settings' ? 'page' : undefined}
      onclick={() => (screen = 'settings')}
    >
      <Icon name="settings" /> Settings
    </button>
  </nav>

  <main class="workspace">
    <div class="map-screen" class:hidden={screen !== 'map'}>
      <section class="card map-card" aria-label="Map">
        {#if anchors.length > 0}
          <MapView
            bind:this={mapView}
            {anchors}
            {selectedId}
            onselect={(id) => (selectedId = id)}
            onbounds={(b) => (bounds = b)}
            {onready}
          />
        {/if}
        {#if info && anchors.length === 0 && !error}
          <p class="empty map-empty">
            {#if counts && counts.total > 0}
              {counts.total === 1 ? "1 photo" : `${counts.total} photos`} in the library. Showing them on the map comes
              in the next update.
            {:else}
              No photos yet. Use Import to add JPEG or PNG photos.
            {/if}
          </p>
        {/if}
        <ImportPanel
          running={importing}
          progress={importProgress}
          {cancelling}
          report={importReport}
          oncancel={cancelImport}
          ondismiss={() => (importReport = null)}
        />
        {#if error}
          <div class="error" role="alert">{error}</div>
        {/if}
      </section>

      <section class="card list-card" aria-labelledby="list-title">
        <header class="list-head">
          <h1 id="list-title">Fixture points</h1>
          <p class="hint">Synthetic test data, not imported photos.</p>
          <div class="segmented" role="group" aria-label="List scope">
            <button aria-pressed={scope === 'all'} onclick={() => (scope = 'all')}>All</button>
            <button aria-pressed={scope === 'view'} onclick={() => (scope = 'view')}>In current view</button>
          </div>
          <div class="selection" aria-live="polite">
            {#if selected}
              <span class="sel-label">{selected.label}</span>
              <button
                class="flag-btn"
                aria-pressed={flagged.has(selected.id)}
                disabled={flagPending.has(selected.id)}
                use:tooltip={'Saved in the local library'}
                onclick={() => toggleFlag(selected.id)}
              >
                <Icon name="flag" />
                {flagged.has(selected.id) ? 'Flagged' : 'Flag'}
              </button>
            {:else}
              <span class="hint">Select a point. Enter shows it on the map.</span>
            {/if}
          </div>
          <p class="hint count">{visible.length} of {anchors.length} shown</p>
        </header>
        {#if visible.length > 0}
          <PointList
            items={visible}
            {flagged}
            {selectedId}
            onselect={(id) => (selectedId = id)}
            onactivate={(id) => mapView?.flyTo(id)}
          />
        {:else}
          <p class="empty">No fixture points in this view.</p>
        {/if}
      </section>
    </div>

    {#if screen === 'settings'}
      <Settings
        bind:theme
        {info}
        pointCount={anchors.length}
        {readyMs}
        {bench}
        {benchRunning}
        onrunbench={() => runBench('settings')}
      />
    {/if}
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: var(--sidebar-width) 1fr;
    height: 100%;
    background: var(--color-page);
  }
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-2);
    background: var(--color-surface-sidebar);
  }
  .brand {
    font-weight: 600;
    padding: var(--space-1) var(--space-2) var(--space-3);
  }
  .grow {
    flex: 1;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: none;
    border-radius: var(--radius-control);
    background: none;
    color: var(--color-text-muted);
    text-align: left;
    cursor: pointer;
  }
  .nav:hover {
    background: var(--color-surface-hover);
  }
  .nav[aria-current='page'] {
    background: var(--color-surface-selected);
    color: var(--color-text);
    font-weight: 600;
  }
  .nav:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .workspace {
    min-width: 0;
    min-height: 0;
    position: relative;
  }
  .map-screen {
    display: grid;
    grid-template-columns: 1fr var(--list-width);
    gap: var(--space-card-gap);
    padding: var(--space-card-gap);
    height: 100%;
  }
  .map-screen.hidden {
    visibility: hidden;
    position: absolute;
    inset: 0;
  }
  .card {
    background: var(--color-card);
    border-radius: var(--radius);
    min-height: 0;
  }
  .map-card {
    position: relative;
    overflow: hidden;
  }
  .error {
    position: absolute;
    left: 50%;
    bottom: var(--space-card-pad);
    transform: translateX(-50%);
    max-width: 640px;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    color: var(--color-danger);
  }
  .map-empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
  }
  .list-card {
    display: flex;
    flex-direction: column;
    padding: var(--space-card-pad);
    gap: var(--space-2);
  }
  .list-head {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  h1 {
    font-size: var(--text-lg);
    font-weight: 600;
    margin: 0;
  }
  .hint,
  .empty {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .segmented {
    display: flex;
    gap: var(--space-1);
    padding: var(--space-1);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
  }
  .segmented button,
  .flag-btn {
    flex: 1;
    height: calc(var(--control-height) - var(--space-2));
    border: none;
    border-radius: var(--radius-control);
    background: none;
    color: var(--color-text-muted);
    cursor: pointer;
  }
  .segmented button[aria-pressed='true'] {
    background: var(--color-card);
    color: var(--color-text);
    font-weight: 600;
  }
  .selection {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: var(--control-height);
  }
  .sel-label {
    flex: 1;
    font-weight: 600;
  }
  .flag-btn {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    height: var(--control-height);
    padding: 0 var(--space-3);
    background: var(--color-card-inset);
    color: var(--color-text);
  }
  .flag-btn[aria-pressed='true'] {
    background: var(--color-accent);
    color: var(--color-on-accent);
    font-weight: 600;
  }
  .count {
    text-align: right;
  }
</style>
