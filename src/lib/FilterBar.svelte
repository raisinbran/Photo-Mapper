<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import type { PhotoGroup } from './api';
  import type { Bounds } from './geo';
  import { isActive, noFilters, type Filters } from './filters';
  import { tooltip } from './tooltip';

  type Props = {
    filters: Filters;
    cameras: string[];
    matched: number;
    total: number;
    /** Projects and tags, offered only when there are some. */
    groups?: PhotoGroup[];
    /** The map's view as it is now, or why it can't be used; absent when there is no map. */
    takearea?: () => Bounds | string;
    /** Moves the map to show the area that is set. */
    onshowarea?: (area: Bounds) => void;
    /** Controls that share the search row, at its end. */
    trailing?: Snippet;
    /** Leaves the match count to the page, which shows its own. */
    countShown?: boolean;
  };
  let { filters = $bindable(), cameras, matched, total, groups = [], takearea, onshowarea, trailing, countShown = false }: Props = $props();

  let areaNote = $state<string | null>(null);
  let areaBox = $state<HTMLElement>();

  async function focusArea(text: string) {
    await tick();
    [...(areaBox?.querySelectorAll('button') ?? [])].find((b) => b.textContent?.trim() === text)?.focus();
  }
  function useView() {
    if (!takearea) return;
    const r = takearea();
    if (typeof r === 'string') {
      areaNote = r;
      return;
    }
    areaNote = null;
    filters = { ...filters, area: r };
    void focusArea('Remove area');
  }
  function removeArea() {
    filters = { ...filters, area: null };
    void focusArea('Use map view as area');
  }
  let searchBox = $state<HTMLInputElement>();
  /** Clear takes itself away, so focus moves to the first filter instead of falling to the page. */
  async function clearAll() {
    filters = { ...noFilters };
    await tick();
    searchBox?.focus();
  }

  /** Every filter but the name search sits behind this, so the list stays in reach in a small window (issue 185). */
  const uid = $props.id();
  const moreId = `${uid}-more`;
  let open = $state(hiddenOn(filters) > 0);
  const hiddenCount = $derived(hiddenOn(filters));
  function hiddenOn(f: Filters) {
    // "Only these" ignores From and To (see applyFilters), so kept dates are not counted then.
    const dates = f.undated !== 'only';
    return [f.camera !== '', f.project !== null, dates && f.from !== '', dates && f.to !== '', f.undated !== 'hide', f.area !== null, f.tags.length > 0].filter(Boolean).length;
  }

  const notes = $derived(
    [
      filters.undated === 'only'
        ? 'From and To are ignored.'
        : filters.undated === 'hide' && (filters.from !== '' || filters.to !== '')
          ? 'Photos without a date are hidden.'
          : null,
      filters.tags.length > 1 ? 'Photos need every chosen tag.' : null,
      filters.area ? 'Photos without a location are hidden.' : null,
    ].filter((n) => n !== null),
  );
  const projects = $derived(groups.filter((g) => g.kind === 'project'));
  const tags = $derived(groups.filter((g) => g.kind === 'tag'));
  const projectValue = $derived(filters.project === null ? '' : String(filters.project));

  function pickProject(v: string) {
    filters = { ...filters, project: v === '' ? null : v === 'none' ? 'none' : Number(v) };
  }
  function toggleTag(id: number) {
    const on = filters.tags.includes(id);
    filters = { ...filters, tags: on ? filters.tags.filter((t) => t !== id) : [...filters.tags, id] };
  }
</script>

<div class="filters" role="group" aria-label="Photo filters">
  <label class="search">
    <span class="name">File name contains</span>
    <input type="search" bind:value={filters.search} bind:this={searchBox} placeholder="Search file names" />
  </label>
  <button class="more" aria-expanded={open} aria-controls={moreId} onclick={() => (open = !open)}>
    {hiddenCount > 0 ? `More filters (${hiddenCount} on)` : 'More filters'}
  </button>
  {#if isActive(filters)}
    <button onclick={clearAll}>Clear</button>
  {/if}
  {#if trailing}
    <div class="trailing">{@render trailing()}</div>
  {/if}
  {#if open}
    <div class="more-filters" id={moreId}>
      <label>
        Camera
        <select bind:value={filters.camera}>
          <option value="">Any</option>
          {#each cameras as c (c)}
            <option value={c}>{c}</option>
          {/each}
        </select>
      </label>
      {#if projects.length > 0}
        <label>
          Project
          <select value={projectValue} onchange={(e) => pickProject(e.currentTarget.value)}>
            <option value="">Any</option>
            <option value="none">In no project</option>
            {#each projects as p (p.id)}
              <option value={String(p.id)}>{p.name}</option>
            {/each}
          </select>
        </label>
      {/if}
      <div class="dates">
        <label>
          From
          <input
            type="date"
            class:unset={!filters.from}
            bind:value={filters.from}
            max={filters.to || undefined}
            disabled={filters.undated === 'only'}
          />
        </label>
        <label>
          To
          <input
            type="date"
            class:unset={!filters.to}
            bind:value={filters.to}
            min={filters.from || undefined}
            disabled={filters.undated === 'only'}
          />
        </label>
      </div>
      <label class="undated">
        No date
        <select bind:value={filters.undated}>
          <option value="hide">Hide when dated</option>
          <option value="include">Include</option>
          <option value="only">Only these</option>
        </select>
      </label>
      <div class="area" role="group" aria-label="Map area" bind:this={areaBox}>
        {#if filters.area}
          <span class="area-state">Map area set</span>
          {#if onshowarea}
            <button onclick={() => filters.area && onshowarea(filters.area)}>Show area</button>
          {/if}
          <button onclick={removeArea}>Remove area</button>
        {:else}
          <button
            disabled={!takearea}
            use:tooltip={!takearea
              ? 'No map to use yet.'
              : 'Show only photos inside the current map view.'}
            onclick={useView}>Use map view as area</button
          >
        {/if}
      </div>
      {#if areaNote && !filters.area}
        <p class="area-note" role="alert">{areaNote}</p>
      {/if}
      {#if tags.length > 0}
        <div class="tags" role="group" aria-label="Tags (a photo needs every one chosen)">
          {#each tags as t (t.id)}
            <button class="tag" use:tooltip={t.name} aria-pressed={filters.tags.includes(t.id)} onclick={() => toggleTag(t.id)}>
              {t.name}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>
<p class="hint" class:empty={!isActive(filters) || (countShown && notes.length === 0)} role="status">
  {#if isActive(filters)}
    {#if !countShown}{matched} of {total} match.{/if}
    {notes.join(' ')}
  {/if}
</p>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--space-2);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    min-width: 0;
  }
  select,
  input,
  button {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
    max-width: 100%;
    /* A select or date box may shrink below its widest option instead of widening the list panel. */
    min-width: 0;
  }
  button {
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .search {
    /* Small enough to share its row with More filters in the narrowest column. */
    flex: 1 1 5rem;
    max-width: 28rem;
  }
  .trailing {
    display: flex;
    min-width: 0;
    margin-left: auto;
  }
  /* The box's placeholder says it on screen; this keeps the label for screen readers. */
  .name {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  /* Takes no room while there is nothing to say, and stays in the page so changes are announced. */
  .hint.empty {
    position: absolute;
  }
  .more[aria-expanded='true'] {
    border-color: var(--color-accent);
  }
  /* The opened filters are a card of their own, set off from the search row and what follows, and
     laid out two to a row so they stay short (owner, 2026-12-29). */
  .more-filters {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(6.5rem, 100%), 1fr));
    align-items: end;
    gap: var(--space-2);
    flex: 1 1 100%;
    min-width: 0;
    /* Open filters scroll rather than push the list off the column. */
    max-height: 30vh;
    overflow-y: auto;
    margin-block: var(--space-1);
    padding: var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius);
  }
  .more-filters select {
    width: 100%;
  }
  .undated {
    flex-direction: row;
    align-items: center;
    gap: var(--space-2);
  }
  .undated select {
    flex: 1;
  }
  /* A choice and a button too wide for half the card take a row; the label stands beside its box. */
  .undated,
  .area,
  .more-filters > :global(.area-note),
  .more-filters > .tags {
    grid-column: 1 / -1;
  }
  /* From and To share one row, and take a row each where the panel is too narrow to show a whole
     date in both (seen cut to "mm/dd/y" at 1000 px). */
  .dates {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    grid-column: 1 / -1;
    min-width: 0;
  }
  .dates label {
    flex: 1 1 7rem;
  }
  .dates input {
    width: 100%;
  }
  /* macOS shows today as an empty box's hint, and after a screen switch draws it in the full text
     colour, so it looked like a set date. Keep the hint faint until the box is being filled in. */
  .dates input.unset:not(:focus-within)::-webkit-datetime-edit-year-field,
  .dates input.unset:not(:focus-within)::-webkit-datetime-edit-month-field,
  .dates input.unset:not(:focus-within)::-webkit-datetime-edit-day-field {
    color: color-mix(in srgb, var(--color-text) 45%, transparent);
  }
  /* Many tags scroll inside about two rows, so the photo list stays in reach. */
  .area {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
    max-width: 100%;
  }
  .area-note {
    flex: 1 1 100%;
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-danger);
  }
  .area-state {
    font-size: var(--text-sm);
    color: var(--color-text);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    max-height: calc(2 * var(--control-height) + var(--space-1) + 2 * var(--focus-room));
    overflow-y: auto;
    margin: calc(-1 * var(--focus-room));
    padding: var(--focus-room);
    min-width: 0;
    max-width: 100%;
  }
  .tag {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .tag[aria-pressed='true'] {
    border-color: var(--color-accent);
    color: var(--color-accent-text);
  }
  .hint {
    margin: var(--space-1) 0 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
</style>
