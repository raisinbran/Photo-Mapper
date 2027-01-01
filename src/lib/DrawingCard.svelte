<script lang="ts">
  import { tooltip } from './tooltip';
  import { untrack } from 'svelte';
  import type { Control, CrsConfirmation, DrawingInfo, KnownPlacement, PhotoGroup, Registration, UnitChoice } from './api';
  import KnownCrsPicker, { type CrsApi } from './KnownCrsPicker.svelte';
  import {
    controlsSnapshot,
    createLatestRun,
    isPlaced,
    fitSummary,
    needsConfirmation,
    parseControl,
    scaleNote,
    shownPlacement,
    unitName,
    warningText,
    type ControlText,
    type LocalFit,
  } from './drawings';

  type Props = {
    drawing: DrawingInfo;
    /** Every project, with the drawings in each. */
    projects: PhotoGroup[];
    onproject: (projectId: number, member: boolean) => void | Promise<void>;
    /** The drawing could not be loaded for the map. */
    broken: boolean;
    /** Why it could not be loaded, when known. */
    reason: string;
    onvisible: (on: boolean) => void;
    onopacity: (value: number) => void;
    onlayer: (name: string, on: boolean) => void;
    onpreview: (controls: Control[]) => Promise<Registration>;
    onunit: (unit: UnitChoice, revision: string) => Promise<void>;
    onregister: (controls: Control[], revision: string) => Promise<Registration>;
    crs: CrsApi;
    /** Another placement write on this drawing is running (kept above this screen). */
    locked: boolean;
    onclear: () => void | Promise<void>;
    /** Frames the map on this drawing; only offered while it is drawn. */
    onzoom: () => void;
    zoomable: boolean;
    onremove: () => void;
  };
  let { drawing, projects, onproject, broken, reason, onvisible, onopacity, onlayer, onpreview, onunit, onregister, crs, locked, onclear, onzoom, zoomable, onremove }: Props =
    $props();

  const blank = (): ControlText => ({ x: '', y: '', lon: '', lat: '' });
  const fromControl = (c: Control): ControlText => ({
    x: String(c.drawing[0]),
    y: String(c.drawing[1]),
    lon: String(c.lon),
    lat: String(c.lat),
  });
  const initialRows = (): ControlText[] => {
    const rows = drawing.controls.map(fromControl);
    while (rows.length < 3) rows.push(blank());
    return rows;
  };

  let rows = $state<ControlText[]>(untrack(initialRows));
  /** The last check or save, tied to the exact control text it came from. */
  let local = $state<LocalFit | null>(null);
  // Only the newest request may apply its answer.
  const latest = createLatestRun((w) => (working = w));
  let problem = $state<string | null>(null);
  let working = $state(false);
  let confirmRemove = $state(false);
  const mutating = $derived(locked);
  // Open while unplaced; saving must not collapse it, or the result vanishes.
  let placementOpen = $state(untrack(() => !isPlaced(drawing)));

  const placed = $derived(isPlaced(drawing));
  const view = $derived(shownPlacement(local, rows, drawing.registration, drawing.revision));
  const shownFit = $derived(view.fit);
  const reconfirm = $derived(needsConfirmation(drawing));
  const summary = $derived(shownFit ? fitSummary(shownFit) : null);
  const scaleWarning = $derived(shownFit ? scaleNote(drawing.units, shownFit.scale) : null);

  /** Rows with any text must parse; fully blank rows are ignored. */
  function readRows(): Control[] | null {
    const out: Control[] = [];
    for (const [i, r] of rows.entries()) {
      if (!r.x.trim() && !r.y.trim() && !r.lon.trim() && !r.lat.trim()) continue;
      const parsed = parseControl(r);
      if (!parsed.ok) {
        problem = `Control ${i + 1}: ${parsed.reason}`;
        return null;
      }
      out.push(parsed.control);
    }
    return out;
  }

  async function run(save: boolean) {
    problem = null;
    const controls = readRows();
    if (!controls) return;
    const snapshot = controlsSnapshot(rows);
    const revision = drawing.revision;
    const seq = latest.begin();
    try {
      const result = await (save ? onregister(controls, revision) : onpreview(controls));
      if (!latest.isCurrent(seq)) return;
      if (drawing.revision !== revision) {
        // The file was reloaded while this ran: the answer belongs to a drawing that is gone.
        local = null;
        problem = 'The drawing file changed while the fit ran. Check the control points again.';
        return;
      }
      local = { snapshot, revision, fit: result, saved: save };
    } catch (e) {
      if (!latest.isCurrent(seq)) return;
      local = null;
      problem = typeof e === 'string' ? e : 'The controls could not be fitted.';
    } finally {
      latest.end(seq);
    }
  }

  async function clearPlacement() {
    try {
      // Refused while another placement write runs; the entries are reset only once it is done.
      await onclear();
      latest.invalidate();
      local = null;
      problem = null;
      rows = [blank(), blank(), blank()];
    } catch (e) {
      problem = typeof e === 'string' ? e : 'The drawing could not be taken off the map.';
    }
  }

  let pending = $state<{ unit: UnitChoice; revision: string } | null>(null);

  async function saveUnit(unit: UnitChoice, revision: string) {
    pending = null;
    problem = null;
    try {
      await onunit(unit, revision);
    } catch {
      problem = 'Could not change the drawing unit. Try again.';
    }
  }

  const metres = (v: number) => (v < 10 ? v.toFixed(2) : v.toFixed(1)) + ' m';
</script>

<section class="drawing" aria-label={drawing.relPath}>
  <header>
    <h2>{drawing.relPath}</h2>
    <p class="status">
      {#if placed}
        Placed on the map.
      {:else}
        Not on the map yet. Place it below.
      {/if}
      {#if !drawing.filePresent}
        The file is missing, so it cannot be reloaded.
      {/if}
      {#if drawing.stale}
        The last reload failed. This shows the last good read.
      {/if}
      {#if reconfirm}
        The file or unit changed, so it is off the map. Check the control points and save again.
      {/if}
      {#if broken}
        It could not be loaded onto the map.{reason ? ` ${reason}` : ''}
      {/if}
    </p>
  </header>

  <div class="line">
    <label class="check">
      <input
        type="checkbox"
        role="switch"
        checked={drawing.visible}
        disabled={!placed}
        onchange={(e) => onvisible(e.currentTarget.checked)}
      />
      Show on the map
    </label>
    <label class="check">
      Opacity
      <input
        type="range"
        min="10"
        max="100"
        step="5"
        value={Math.round(drawing.opacity * 100)}
        aria-label="Drawing opacity"
        onchange={(e) => onopacity(Number(e.currentTarget.value) / 100)}
      />
      {Math.round(drawing.opacity * 100)}%
    </label>
    <!-- On a wrapper: WebKit does not reliably send pointer events to a disabled button. -->
    <span
      class="zoom-tip"
      use:tooltip={zoomable ? 'Show this drawing on the map' : 'Place the drawing and show at least one layer first'}
    >
      <button class="button" onclick={onzoom} disabled={!zoomable}>Zoom to drawing</button>
    </span>
  </div>

  <p class="muted">
    {drawing.featureCount} lines, in {unitName(drawing.units)}.
  </p>
  {#if drawing.canOverrideUnits}
    <div class="line">
      <label>
        DXF unit override
        <select value={drawing.units} disabled={locked || working} onchange={(e) => {
          const unit = e.currentTarget.value as UnitChoice;
          e.currentTarget.value = drawing.units;
          if (placed) pending = { unit, revision: drawing.revision };
          else void saveUnit(unit, drawing.revision);
        }}>
          <option value="unitless">No override</option>
          <option value="meters">Metres</option>
          <option value="feet">International feet</option>
          <option value="us_survey_feet">US survey feet</option>
        </select>
      </label>
      {#if pending && pending.revision === drawing.revision && placed}
        {@const choice = pending}
        <span role="status">Changing to {unitName(choice.unit)} removes this placement.</span>
        <button class="button" disabled={locked} onclick={() => saveUnit(choice.unit, choice.revision)}>Change unit</button>
        <button class="button" onclick={() => (pending = null)}>Cancel</button>
      {/if}
    </div>
  {/if}
  {#if drawing.warnings.length > 0}
    <ul class="warnings" aria-label="Left out of this drawing">
      {#each drawing.warnings as w}
        <li>{warningText(w)}</li>
      {/each}
    </ul>
  {/if}

  <details>
    <summary>Projects ({projects.filter((p) => p.drawingIds.includes(drawing.id)).length})</summary>
    {#if projects.length === 0}
      <p class="muted">No projects yet. Make one with + in the Photos page's left column.</p>
    {:else}
      <p class="muted">
        Choosing a project on the map shows this drawing only if it is in that project or in none.
        With no project chosen, every drawing shows.
      </p>
      <ul class="layers">
        {#each projects as p (p.id)}
          <li>
            <label class="check">
              <input type="checkbox" role="switch" checked={p.drawingIds.includes(drawing.id)} disabled={locked} onchange={async (e) => {
                  const box = e.currentTarget;
                  try {
                    await onproject(p.id, box.checked);
                  } catch {
                    // The screen that made the change reports why it failed.
                  } finally {
                    // Whatever happened, the box shows what is saved.
                    box.checked = p.drawingIds.includes(drawing.id);
                  }
                }} />
              {p.name}
            </label>
          </li>
        {/each}
      </ul>
    {/if}
  </details>

  {#if drawing.layers.length > 0}
    <details>
      <summary>Layers ({drawing.layers.length})</summary>
      <ul class="layers">
        {#each drawing.layers as l (l.name)}
          <li>
            <label class="check">
              <input type="checkbox" role="switch" checked={l.visible} onchange={(e) => onlayer(l.name, e.currentTarget.checked)} />
              {l.name}
            </label>
          </li>
        {/each}
      </ul>
    </details>
  {/if}

  <details bind:open={placementOpen}>
    <summary>Placement</summary>
    <KnownCrsPicker {drawing} {crs} locked={mutating} />
    <h3>Control points</h3>
    <p class="muted">
      Enter two points you can find both in the drawing and on the map, and a third to check them. Use
      decimal degrees; west and south are negative. This is not survey-grade.
    </p>
    <div class="grid" role="group" aria-label="Control points">
      <span class="head">Drawing X</span><span class="head">Drawing Y</span>
      <span class="head">Longitude</span><span class="head">Latitude</span><span></span>
      {#each rows as r, i}
        <input aria-label={`Control ${i + 1} drawing X`} inputmode="decimal" bind:value={r.x} disabled={working || mutating} />
        <input aria-label={`Control ${i + 1} drawing Y`} inputmode="decimal" bind:value={r.y} disabled={working || mutating} />
        <input aria-label={`Control ${i + 1} longitude`} inputmode="decimal" bind:value={r.lon} disabled={working || mutating} />
        <input aria-label={`Control ${i + 1} latitude`} inputmode="decimal" bind:value={r.lat} disabled={working || mutating} />
        <button
          class="button"
          aria-label={`Clear control ${i + 1}`}
          onclick={() => (rows[i] = blank())}
          disabled={working || mutating}>Clear</button
        >
      {/each}
    </div>
    <div class="line">
      <button class="button" onclick={() => rows.push(blank())} disabled={working || mutating || rows.length >= 12}>
        Add a control
      </button>
      <button class="button" onclick={() => run(false)} disabled={working || mutating}>Check the fit</button>
      <button class="button primary" onclick={() => run(true)} disabled={working || mutating}>Save placement</button>
      {#if placed}
        <button class="button" onclick={clearPlacement} disabled={working || mutating}>Take off the map</button>
      {/if}
    </div>
    {#if problem}
      <p class="problem" role="alert">{problem}</p>
    {/if}
    {#if view.reloaded}
      <p class="muted" role="status">
        The drawing file changed. Check the fit again before saving.
      </p>
    {/if}
    {#if view.edited}
      <p class="muted" role="status">
        The control points changed. Check the fit again before saving.
      </p>
    {/if}
    {#if shownFit && summary}
      <div role="status">
        <p class="muted"><strong>{view.label}</strong></p>
        <p class:warn={summary.level === 'check'}>{summary.text}</p>
        {#if scaleWarning}
          <p class="warn">{scaleWarning}</p>
        {/if}
        <p class="muted">
          {shownFit.redundant + 2} controls, scale {shownFit.scale.toPrecision(5)} m per unit,
          turned {shownFit.rotationDeg.toFixed(2)}° anticlockwise.
          {#if view.label === 'Preview'}This is a preview until you save it.{/if}
        </p>
        <ul class="residuals">
          {#each shownFit.residualsM as r, i}
            <li>Control {i + 1}: off by {metres(r)}</li>
          {/each}
        </ul>
      </div>
    {/if}
  </details>

  <div class="line">
    {#if confirmRemove}
      <span>Remove this drawing? Your file stays on disk.</span>
      <button class="button" onclick={onremove}>Remove</button>
      <button class="button" onclick={() => (confirmRemove = false)}>Keep it</button>
    {:else}
      <button class="button" onclick={() => (confirmRemove = true)}>Remove from library…</button>
    {/if}
  </div>
</section>

<style>
  .drawing {
    background: var(--color-card);
    border-radius: var(--radius);
    padding: var(--space-card-pad);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  h2 {
    font-size: var(--text-md);
    font-weight: 600;
    margin: 0;
    word-break: break-all;
  }
  .status,
  .muted {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    max-width: 70ch;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }
  .zoom-tip {
    display: inline-flex;
  }
  /* The pointer goes straight to the wrapper, which shows why the button is off. */
  .zoom-tip button:disabled {
    pointer-events: none;
  }
  .check {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .warnings,
  .layers,
  .residuals {
    margin: 0;
    padding-left: var(--space-5);
    font-size: var(--text-sm);
  }
  .warn {
    color: var(--color-warning);
  }
  .problem {
    color: var(--color-danger);
    margin: 0;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr)) auto;
    gap: var(--space-2);
    margin: var(--space-2) 0;
  }
  .head {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }
  .grid input {
    height: var(--control-height);
    min-width: 0;
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font-family: var(--font-mono);
  }
  .button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
  }
  .button.primary {
    filter: brightness(1.1);
  }
  .button:disabled {
    opacity: 0.6;
  }
  h3 {
    font-size: var(--text-md);
    font-weight: 600;
    margin: var(--space-3) 0 0;
  }
  summary {
    cursor: pointer;
    font-weight: 600;
  }
</style>
