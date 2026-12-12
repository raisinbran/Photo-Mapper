<script lang="ts">
  import { untrack } from 'svelte';
  import type { Control, CrsConfirmation, CrsDef, CrsSuggestions, DrawingInfo, KnownPlacement } from './api';
  import {
    confirmationText,
    datumChoices,
    fitText,
    crsHintText,
    filterCrs,
    MAX_REGION_DEG,
    parseControl,
    parseRegion,
    settleSuggestion,
    offeredSystems,
    regionKey,
    type Suggestion,
    unitsKnown,
    unitName,
    type ControlText,
    type RegionText,
  } from './drawings';

  export type CrsApi = {
    list: () => Promise<CrsDef[]>;
    suggest: (region: [number, number, number, number]) => Promise<CrsDef[]>;
    place: (code: string, confirmation: CrsConfirmation, revision: string) => Promise<KnownPlacement>;
    /** Systems that put this drawing near the library's located photos. */
    fromPhotos: () => Promise<CrsSuggestions>;
  };
  /** `locked` is true while any other placement change on this drawing is running. */
  type Props = { drawing: DrawingInfo; crs: CrsApi; locked: boolean };
  let { drawing, crs, locked }: Props = $props();

  const blankRow = (): ControlText => ({ x: '', y: '', lon: '', lat: '' });
  let how = $state<'region' | 'controls'>('region');
  let region = $state<RegionText>({ west: '', south: '', east: '', north: '' });
  let rows = $state<ControlText[]>([blankRow(), blankRow()]);
  let query = $state('');
  let chosen = $state('');
  let catalog = $state<CrsDef[]>([]);
  let suggestion = $state<Suggestion | null>(null);
  let problem = $state<string | null>(null);
  let working = $state(false);
  let loadFailed = $state(false);
  let fromPhotos = $state<CrsSuggestions | null>(null);
  let looking = $state(false);
  // Only the newest request may apply its answer.
  let seq = 0;

  const usable = $derived(unitsKnown(drawing.units));
  const key = $derived(regionKey(region));
  const pool = $derived(offeredSystems(catalog, suggestion, how, key));
  const narrowed = $derived(pool !== catalog);
  const matches = $derived(filterCrs(pool, query));
  const picked = $derived(catalog.find((c) => c.code === chosen) ?? null);
  const current = $derived(drawing.knownCrs);
  const hint = $derived(crsHintText(drawing.crsHint));

  $effect(() => {
    untrack(() => {
      crs.list().then(
        (l) => (catalog = l),
        () => (loadFailed = true),
      );
    });
  });

  // A refusal describes the previous input, so any change to the input clears it.
  $effect(() => {
    chosen;
    how;
    key;
    JSON.stringify(rows);
    untrack(() => (problem = null));
  });

  async function suggest() {
    problem = null;
    const r = parseRegion(region);
    if (!r.ok) {
      problem = r.reason;
      return;
    }
    const asked = { key, how };
    const mine = ++seq;
    try {
      const list = await crs.suggest(r.region);
      // A late answer for another region, or after leaving region mode, changes nothing.
      const settled = mine === seq ? settleSuggestion(asked, { key, how }, list, chosen) : null;
      if (!settled) return;
      suggestion = settled.suggestion;
      chosen = settled.chosen;
    } catch (e) {
      if (mine === seq && asked.key === key && asked.how === how) {
        problem = typeof e === 'string' ? e : 'Could not look up systems for that region.';
      }
    }
  }

  // The photo lookup has its own sequence: a region lookup or a placement must not strand it, and
  // it must not strand them.
  let photoSeq = 0;

  // A reloaded drawing has new numbers, so suggestions made for the old ones are dropped, and a
  // lookup still in flight for them is ignored.
  $effect(() => {
    drawing.revision;
    untrack(() => {
      photoSeq++;
      fromPhotos = null;
      looking = false;
    });
  });

  async function lookFromPhotos() {
    if (looking) return;
    problem = null;
    const mine = ++photoSeq;
    looking = true;
    try {
      const got = await crs.fromPhotos();
      if (mine === photoSeq) fromPhotos = got;
    } catch (e) {
      if (mine === photoSeq) problem = typeof e === 'string' ? e : 'Could not look up systems from your photos.';
    } finally {
      if (mine === photoSeq) looking = false;
    }
  }

  function confirmation(): CrsConfirmation | null {
    if (how === 'region') {
      const r = parseRegion(region);
      if (!r.ok) {
        problem = r.reason;
        return null;
      }
      return { kind: 'region', region: r.region };
    }
    const controls: Control[] = [];
    for (const [i, r] of rows.entries()) {
      if (!r.x.trim() && !r.y.trim() && !r.lon.trim() && !r.lat.trim()) continue;
      const parsed = parseControl(r);
      if (!parsed.ok) {
        problem = `Place ${i + 1}: ${parsed.reason}`;
        return null;
      }
      controls.push(parsed.control);
    }
    if (controls.length === 0) {
      problem = 'Give at least one place you know: where it is in the drawing and on the map.';
      return null;
    }
    return { kind: 'controls', controls };
  }

  async function place() {
    problem = null;
    if (!picked) {
      problem = 'Choose a coordinate system first.';
      return;
    }
    const c = confirmation();
    if (!c) return;
    const revision = drawing.revision;
    const mine = ++seq;
    working = true;
    try {
      await crs.place(picked.code, c, revision);
    } catch (e) {
      if (mine === seq) problem = typeof e === 'string' ? e : 'The drawing could not be placed with that system.';
    } finally {
      if (mine === seq) working = false;
    }
  }
</script>

<div class="picker">
  <h3>A known coordinate system</h3>
  {#if current}
    <p>
      Placed with <strong>{current.name}</strong> ({current.code}). {confirmationText(current)}
    </p>
    {#if current.datumNote}
      <p class="warn" role="note">Datum shift not applied. {current.datumNote}</p>
    {/if}
  {/if}
  {#if hint}
    <p role="note">
      The file says it uses <strong>{hint}</strong>. That is only what the file says: it is not
      checked or applied until you choose and confirm a system here.
    </p>
  {/if}
  <p class="muted">
    Use this when the drawing says which system it is in. The same numbers are valid in every UTM
    zone, so a wrong zone looks fine until it lands in the wrong place. To guard against that you
    must also say where the drawing is: a small region, or places you know.
  </p>
  {#if !usable}
    <p class="problem" role="status">
      {#if drawing.canOverrideUnits}
        Choose a DXF unit override above to use a coordinate system, or place with control points.
      {:else}
        This drawing's unit is unknown, so a coordinate system cannot be applied. Place it with
        control points instead.
      {/if}
    </p>
  {:else}
    <p class="muted">The drawing's numbers are read as {unitName(drawing.units)}{drawing.canOverrideUnits ? ' (DXF unit override)' : ''}.</p>
  {/if}

  <div class="suggest">
    <div class="line">
      <button class="button" onclick={lookFromPhotos} disabled={looking || working || locked}>
        Suggest from my photos
      </button>
      <span class="muted">
        Tries each system on this drawing's numbers and keeps those that land near a photo with a
        location. It is a guess to check, not proof.
      </span>
    </div>
    {#if fromPhotos}
      {#if fromPhotos.note}
        <p class="muted" role="status">{fromPhotos.note}</p>
      {/if}
      {#each fromPhotos.items as s (s.code + s.readAs)}
        <div class="candidate" role="group" aria-label={s.plain}>
          <strong>{s.plain}</strong>
          <span class="muted">{fitText(s)}.{s.unitsGuessed ? ` If the numbers are in ${s.readAs === 'meters' ? 'metres' : 'US survey feet'}.` : ''}</span>
          <span class="muted">{s.why}</span>
          <div class="line" role="radiogroup" aria-label={`Datum for ${s.plain}`}>
            <span class="muted">Which one is written on your survey:</span>
            {#each datumChoices(s) as c (c.code)}
              <label class="check">
                <input type="radio" name={`datum-${drawing.id}-${s.code}`} value={c.code} bind:group={chosen} disabled={working || locked} />
                {c.label}
              </label>
            {/each}
          </div>
          {#if s.also.length > 0}
            <span class="muted">
              Same grid, same numbers here. Real surveys in different datums differ by a small amount
              (it depends on the realization and epoch, and can be a metre or more) that this app cannot correct.
            </span>
          {/if}
        </div>
      {/each}
    {/if}
  </div>

  <fieldset disabled={working || locked || !usable}>
    <legend>Confirm it with</legend>
    <label class="check">
      <input type="radio" name={`how-${drawing.id}`} value="region" bind:group={how} /> A region
    </label>
    <label class="check">
      <input type="radio" name={`how-${drawing.id}`} value="controls" bind:group={how} /> Places I know
    </label>

    {#if how === 'region'}
      <p class="muted">
        A box the drawing lies in, in decimal degrees (west and south are negative), at most
        {MAX_REGION_DEG} degrees on each side. Only the middle of the drawing is checked against
        it, and a box on the edge of a zone can fit two zones, so make it small and near the
        drawing.
      </p>
      <div class="grid4" role="group" aria-label="Region">
        <span class="head">West</span><span class="head">South</span>
        <span class="head">East</span><span class="head">North</span>
        <input aria-label="Region west" inputmode="decimal" bind:value={region.west} />
        <input aria-label="Region south" inputmode="decimal" bind:value={region.south} />
        <input aria-label="Region east" inputmode="decimal" bind:value={region.east} />
        <input aria-label="Region north" inputmode="decimal" bind:value={region.north} />
      </div>
      <div class="line">
        <button class="button" onclick={suggest}>Suggest systems for this region</button>
        {#if narrowed}
          <span class="muted">{pool.length} match this region. You still choose.</span>
          <button class="button" onclick={() => (suggestion = null)}>Show all systems</button>
        {/if}
      </div>
    {:else}
      <p class="muted">
        Places that are in the drawing and that you can find on a map, such as a corner of a
        building. One is enough to catch a wrong zone; every one must land within 50 m.
      </p>
      <div class="grid4" role="group" aria-label="Places I know">
        <span class="head">Drawing X</span><span class="head">Drawing Y</span>
        <span class="head">Longitude</span><span class="head">Latitude</span>
        {#each rows as r, i}
          <input aria-label={`Place ${i + 1} drawing X`} inputmode="decimal" bind:value={r.x} />
          <input aria-label={`Place ${i + 1} drawing Y`} inputmode="decimal" bind:value={r.y} />
          <input aria-label={`Place ${i + 1} longitude`} inputmode="decimal" bind:value={r.lon} />
          <input aria-label={`Place ${i + 1} latitude`} inputmode="decimal" bind:value={r.lat} />
        {/each}
      </div>
      <div class="line">
        <button class="button" onclick={() => rows.push(blankRow())} disabled={rows.length >= 8}>
          Add a place
        </button>
      </div>
    {/if}

    <label class="field">
      Coordinate system
      <input
        aria-label="Search coordinate systems"
        placeholder="Search, such as UTM 18N or 26918"
        bind:value={query}
      />
    </label>
    {#if loadFailed}
      <p class="problem" role="alert">The list of coordinate systems could not be loaded.</p>
    {/if}
    <select aria-label="Coordinate system" size="6" bind:value={chosen}>
      {#each matches.slice(0, 200) as c (c.code)}
        <option value={c.code}>{c.code} · {c.name}</option>
      {/each}
    </select>
    {#if matches.length === 0 && !loadFailed}
      <p class="muted">Nothing matches. This list is short on purpose; other systems are not available yet.</p>
    {/if}
    {#if picked?.datumNote}
      <p class="warn" role="note">Datum shift not applied. {picked.datumNote}</p>
    {/if}
    <div class="line">
      <button class="button primary" onclick={place}>Place with this system</button>
    </div>
  </fieldset>

  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  h3 {
    font-size: var(--text-md);
    font-weight: 600;
    margin: 0;
  }
  fieldset {
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    min-width: 0;
  }
  p {
    margin: 0;
  }
  .muted {
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    max-width: 70ch;
  }
  .warn {
    color: var(--color-warning);
  }
  .problem {
    color: var(--color-danger);
  }
  .suggest,
  .candidate {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .candidate {
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    padding: var(--space-2) var(--space-3);
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    margin-right: var(--space-4);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .grid4 {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-2);
  }
  .head {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }
  input:not([type]),
  select {
    min-width: 0;
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
  }
  input:not([type]) {
    height: var(--control-height);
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
  .button:hover:not(:disabled) {
    background: var(--color-surface-hover);
  }
  .button.primary,
  .button.primary:hover:not(:disabled) {
    background: var(--color-accent);
    color: var(--color-on-accent);
  }
  .button.primary:hover:not(:disabled) {
    filter: brightness(1.1);
  }
  .button:disabled {
    opacity: 0.6;
  }
</style>
