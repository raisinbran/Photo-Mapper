<script lang="ts">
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
    /** The map's current view, or null with no map; "Use map view" copies it into the filter. */
    view?: Bounds | null;
    /** Moves the map to show the area that is set. */
    onshowarea?: (area: Bounds) => void;
  };
  let { filters = $bindable(), cameras, matched, total, groups = [], view = null, onshowarea }: Props = $props();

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
    File name contains
    <input type="search" bind:value={filters.search} placeholder="Any" />
  </label>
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
  <label>
    From
    <input
      type="date"
      bind:value={filters.from}
      max={filters.to || undefined}
      disabled={filters.undated === 'only'}
    />
  </label>
  <label>
    To
    <input
      type="date"
      bind:value={filters.to}
      min={filters.from || undefined}
      disabled={filters.undated === 'only'}
    />
  </label>
  <label>
    No date
    <select bind:value={filters.undated}>
      <option value="hide">Hide when dated</option>
      <option value="include">Include</option>
      <option value="only">Only these</option>
    </select>
  </label>
  <div class="area" role="group" aria-label="Map area">
    {#if filters.area}
      <span class="area-state">Map area set</span>
      {#if onshowarea}
        <button onclick={() => filters.area && onshowarea(filters.area)}>Show area</button>
      {/if}
      <button onclick={() => (filters = { ...filters, area: null })}>Remove area</button>
    {:else}
      <button
        disabled={view === null}
        use:tooltip={view === null
          ? 'There is no map to take an area from.'
          : 'Keep only photos inside the map as it is shown now. Moving the map later does not change it.'}
        onclick={() => view && (filters = { ...filters, area: { ...view } })}>Use map view as area</button
      >
    {/if}
  </div>
  {#if tags.length > 0}
    <div class="tags" role="group" aria-label="Tags (a photo needs every one chosen)">
      {#each tags as t (t.id)}
        <button class="tag" use:tooltip={t.name} aria-pressed={filters.tags.includes(t.id)} onclick={() => toggleTag(t.id)}>
          {t.name}
        </button>
      {/each}
    </div>
  {/if}
  <button disabled={!isActive(filters)} onclick={() => (filters = { ...noFilters })}>Clear</button>
</div>
<p class="hint" role="status">
  {#if isActive(filters)}
    {matched} of {total} match. Dates are the camera's own calendar date, no time zone applied.
    {#if filters.undated === 'only'}
      Showing only photos without a date; From and To are not used.
    {:else}
      Photos without a date are hidden while a date is set, unless "No date" says otherwise.
    {/if}
    {#if filters.tags.length > 1}
      A photo needs every chosen tag.
    {/if}
    {#if filters.area}
      Photos without a location are left out while a map area is set.
    {/if}
  {:else}
    Dates are the camera's own calendar date, no time zone applied.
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
  }
  button {
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
    opacity: 0.6;
  }
  /* Many tags scroll inside about two rows, so the photo list and Clear stay in reach. */
  .search {
    flex: 1 1 100%;
  }
  .area {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
  }
  .area-state {
    font-size: var(--text-sm);
    color: var(--color-text);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    max-height: calc(2 * var(--control-height) + var(--space-1));
    overflow-y: auto;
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
    color: var(--color-accent);
  }
  .hint {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
</style>
