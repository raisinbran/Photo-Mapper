<script lang="ts">
  import { isActive, noFilters, type Filters } from './filters';

  type Props = { filters: Filters; cameras: string[]; matched: number; total: number };
  let { filters = $bindable(), cameras, matched, total }: Props = $props();
</script>

<div class="filters" role="group" aria-label="Photo filters">
  <label>
    Camera
    <select bind:value={filters.camera}>
      <option value="">Any</option>
      {#each cameras as c (c)}
        <option value={c}>{c}</option>
      {/each}
    </select>
  </label>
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
  .hint {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
</style>
