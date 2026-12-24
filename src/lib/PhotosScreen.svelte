<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { SvelteSet } from 'svelte/reactivity';
  import type { GroupKind, PhotoGroup, Point } from './api';
  import AddToMenu from './AddToMenu.svelte';
  import FilterBar from './FilterBar.svelte';
  import { applyFilters, indexGroups, isActive, type Filters } from './filters';
  import PhotoCollections, { type Collection } from './PhotoCollections.svelte';
  import PhotoDetails from './PhotoDetails.svelte';
  import PhotoGrid from './PhotoGrid.svelte';
  import { noSelection, prune, selectAll, type Selection } from './photoSelect';
  import RemovePhotos from './RemovePhotos.svelte';
  import { SORTS, sortPoints, type SortKey } from './sort';

  /** The most photos one project or tag change may touch; the library refuses more. */
  const MAX_BATCH = 10_000;

  type Props = {
    points: Point[];
    groups: PhotoGroup[];
    flagged: SvelteSet<number>;
    /** Shared with the map. */
    filters: Filters;
    sort: SortKey;
    cameras: string[];
    /** True for the synthetic fixture points, which can't be managed. */
    fixtures: boolean;
    canImport: boolean;
    canExport: boolean;
    canRemove: boolean;
    onimport: () => void;
    onexport: (items: Point[]) => void;
    onremove: (ids: number[]) => Promise<void>;
    onflag: (ids: number[], on: boolean) => Promise<void>;
    onshow: (id: number) => void;
    onmember: (kind: GroupKind, id: number, photoIds: number[], member: boolean) => Promise<number>;
    oncreate: (kind: GroupKind, name: string) => Promise<unknown>;
    onrename: (kind: GroupKind, id: number, name: string) => Promise<unknown>;
    ondelete: (kind: GroupKind, id: number) => Promise<unknown>;
    /** Notes from a removal, and whether projects and tags could be loaded. */
    notes?: Snippet;
  };
  let {
    points,
    groups,
    flagged,
    filters = $bindable(),
    sort = $bindable(),
    cameras,
    fixtures,
    canImport,
    canExport,
    canRemove,
    onimport,
    onexport,
    onremove,
    onflag,
    onshow,
    onmember,
    oncreate,
    onrename,
    ondelete,
    notes,
  }: Props = $props();

  /** The Mac adds to a selection with Command, not Ctrl. */
  const toggleKey = navigator.userAgent.includes('Mac') ? 'Command' : 'Ctrl';
  let collection = $state<Collection>('all');
  let selection = $state.raw<Selection>(noSelection);
  let busy = $state(false);
  let note = $state<{ text: string; error: boolean } | null>(null);
  let more = $state(false);

  const inCollection: Record<Collection, (p: Point) => boolean> = {
    all: () => true,
    flagged: (p) => flagged.has(p.id),
    unlocated: (p) => p.lat === null || p.lon === null,
    missing: (p) => p.missing,
  };
  const counts = $derived({
    all: points.length,
    flagged: points.filter(inCollection.flagged).length,
    unlocated: points.filter(inCollection.unlocated).length,
    missing: points.filter(inCollection.missing).length,
  });
  const filtered = $derived(applyFilters(points, filters, indexGroups(groups)));
  const items = $derived(sortPoints(filtered.filter(inCollection[collection]), sort));
  const order = $derived(items.map((p) => p.id));
  /** The one project or tag the filters show, so the left column can mark it. */
  const group = $derived(
    typeof filters.project === 'number' && filters.tags.length === 0
      ? (groups.find((g) => g.kind === 'project' && g.id === filters.project) ?? null)
      : filters.project === null && filters.tags.length === 1
        ? (groups.find((g) => g.kind === 'tag' && g.id === filters.tags[0]) ?? null)
        : null,
  );
  $effect(() => {
    selection = prune(selection, order);
  });
  const ids = $derived(order.filter((id) => selection.ids.has(id)));
  const pictured = $derived(
    items.find((p) => p.id === selection.focus && selection.ids.has(p.id)) ?? items.find((p) => selection.ids.has(p.id)) ?? null,
  );
  const allFlagged = $derived(ids.length > 0 && ids.every((id) => flagged.has(id)));

  function change(s: Selection) {
    selection = s;
    note = null;
    more = false;
  }

  /** The narrow window's More menu closes like any menu; a click inside it (as on Remove) keeps it. */
  function closeMore(e: MouseEvent) {
    const t = e.target as Element;
    if (more && !t.closest('.extra, .more')) more = false;
  }

  /** Deleting what is being looked at is not news to the person, so its filter goes first. */
  function remove(kind: GroupKind, id: number) {
    if (kind === 'project' && filters.project === id) filters = { ...filters, project: null };
    if (kind === 'tag' && filters.tags.includes(id)) filters = { ...filters, tags: filters.tags.filter((t) => t !== id) };
    return ondelete(kind, id);
  }

  function showCollection(c: Collection) {
    collection = c;
    filters = { ...filters, project: null, tags: [] };
    change(noSelection);
  }
  function showGroup(g: PhotoGroup) {
    collection = 'all';
    filters = { ...filters, project: g.kind === 'project' ? g.id : null, tags: g.kind === 'tag' ? [g.id] : [] };
    change(noSelection);
  }

  async function member(g: PhotoGroup, on: boolean) {
    if (busy || ids.length === 0) return;
    if (ids.length > MAX_BATCH) {
      note = { text: `Select ${MAX_BATCH.toLocaleString('en-US')} photos or fewer.`, error: true };
      return;
    }
    busy = true;
    try {
      const changed = await onmember(g.kind, g.id, [...ids], on);
      const n = changed === 1 ? '1 photo' : `${changed} photos`;
      note = { text: on ? `Added ${n} to ${g.name}.` : `Removed ${n} from ${g.name}.`, error: false };
    } catch (e) {
      note = { text: `Nothing was changed: ${e}`, error: true };
    } finally {
      busy = false;
    }
  }

  async function flag() {
    if (busy || ids.length === 0) return;
    busy = true;
    try {
      await onflag([...ids], !allFlagged);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window onclickcapture={closeMore} onkeydown={(e) => e.key === 'Escape' && (more = false)} />

<div class="photos">
  <PhotoCollections
    {groups}
    {counts}
    {collection}
    {group}
    oncollection={showCollection}
    ongroup={showGroup}
    {oncreate}
    {onrename}
    ondelete={remove}
  />

  <section class="main" aria-labelledby="photos-title">
    <div class="line">
      <h1 id="photos-title">Photos</h1>
      <span class="muted grow">{items.length === points.length ? points.length.toLocaleString('en-US') : `${items.length.toLocaleString('en-US')} of ${points.length.toLocaleString('en-US')}`}</span>
      <button class="primary" disabled={!canImport} onclick={onimport}>Add photos</button>
    </div>
    {#if fixtures}
      <p class="muted">Sample points can't be managed. Add photos to begin.</p>
    {:else if points.length === 0}
      <p class="muted">No photos yet. Use Add photos to choose JPEG or PNG files.</p>
    {:else}
      <div class="filter-line">
        <FilterBar bind:filters {cameras} matched={filtered.length} total={points.length} {groups} />
        <div class="sort">
          <select aria-label="Sort" bind:value={sort}>
            {#each Object.entries(SORTS) as [key, text] (key)}
              <option value={key}>{text}</option>
            {/each}
          </select>
        </div>
      </div>
      <div class="line bar">
        {#if ids.length === 0}
          <span class="muted grow">{note?.text ?? `Click, ${toggleKey}-click or Shift-click to select.`}</span>
          <button disabled={items.length === 0} onclick={() => change(selectAll(order))}>Select all</button>
        {:else}
          <strong class="grow" aria-live="polite">{ids.length.toLocaleString('en-US')} selected</strong>
          <AddToMenu label="Add to ▾" {groups} disabled={busy} onpick={(g) => member(g, true)} />
          <button class="more" aria-expanded={more} onclick={() => (more = !more)}>More ▾</button>
          <div class="extra" class:open={more}>
            <button
              disabled={busy}
              onclick={() => {
                more = false;
                void flag();
              }}>{allFlagged ? 'Unflag' : 'Flag'}</button
            >
            <button
              aria-label={`Export originals (${ids.length})…`}
              disabled={!canExport}
              onclick={() => {
                more = false;
                onexport(items.filter((p) => selection.ids.has(p.id)));
              }}>Export…</button
            >
            <RemovePhotos {ids} blocked={!canRemove} {onremove} />
          </div>
          <button aria-label="Clear selection" onclick={() => change(noSelection)}>×</button>
        {/if}
      </div>
      {#if note && ids.length > 0}
        <p class="note" class:problem={note.error} role={note.error ? 'alert' : 'status'}>{note.text}</p>
      {/if}
      {#if items.length > 0}
        <PhotoGrid {items} {flagged} {selection} onchange={change} onactivate={onshow} />
      {:else}
        <p class="muted">{isActive(filters) ? 'No photos match the filters.' : 'No photos here.'}</p>
      {/if}
    {/if}
    {@render notes?.()}
  </section>

  <PhotoDetails
    photo={pictured}
    selected={new Set(ids)}
    {groups}
    flagged={allFlagged}
    {busy}
    onflag={flag}
    {onshow}
    onmember={member}
  />
</div>

<style>
  .photos {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr) 280px;
    grid-template-rows: minmax(0, 1fr);
    gap: var(--space-card-gap);
    height: 100%;
    padding: var(--space-card-gap);
  }
  .main {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-height: 0;
    padding: var(--space-card-pad);
    border-radius: var(--radius);
    background: var(--color-card);
  }
  h1 {
    margin: 0;
    font-size: var(--text-xl);
    font-weight: 600;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .muted {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  /* The filters have a line to themselves; the match count and Sort share the next. */
  .filter-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .filter-line > :global(.filters) {
    flex: 1 1 100%;
    min-width: 0;
  }
  .filter-line > :global(.hint) {
    flex: 1;
    min-width: 0;
  }
  .sort {
    display: flex;
    min-width: 0;
    margin-left: auto;
  }
  /* One height whether photos are selected or not, so the grid never jumps. */
  .bar {
    flex: none;
    height: calc(var(--control-height) + var(--space-2));
    padding: 0 var(--space-1) 0 var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
  }
  .extra {
    display: flex;
    gap: var(--space-2);
  }
  .more {
    display: none;
  }
  .main button:not(.primary),
  .sort select {
    height: var(--control-height);
  }
  button.primary,
  .bar > button,
  .extra > button {
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-control);
    white-space: nowrap;
    cursor: pointer;
  }
  button.primary {
    height: var(--control-height);
    background: var(--color-accent);
    color: var(--color-on-accent);
  }
  button:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .sort select {
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background-color: var(--color-card-inset);
    color: var(--color-text);
  }
  .note {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .problem {
    color: var(--color-danger);
  }
  @media (max-width: 1099px) {
    .photos {
      grid-template-columns: 172px minmax(0, 1fr) 228px;
    }
    .main {
      padding: var(--space-3);
    }
    .more {
      display: block;
    }
    .extra {
      display: none;
    }
    .bar {
      position: relative;
    }
    .extra.open {
      display: flex;
      flex-direction: column;
      position: absolute;
      top: 100%;
      right: 0;
      z-index: 3;
      padding: var(--space-2);
      border-radius: var(--radius-control);
      background: var(--color-surface-raised);
      box-shadow: var(--shadow-overlay);
    }
  }
</style>
