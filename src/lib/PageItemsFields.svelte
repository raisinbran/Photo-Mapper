<script lang="ts">
  import { CAPTION_MAX, CORNERS, type ItemSettings } from './pageItems';
  import type { CaptionCorner } from './api';

  let { items = $bindable(), disabled = false }: { items: ItemSettings; disabled?: boolean } = $props();
</script>

<!-- Shut until asked for, so the panel's settings fit a small window. -->
<details>
<summary>On the page</summary>
<fieldset {disabled} aria-label="On the page">
  <label class="opt"><input type="checkbox" bind:checked={items.count} /> Photo count</label>
  <label class="opt"><input type="checkbox" bind:checked={items.dateRange} /> Dates the photos were taken</label>
  <label class="opt"><input type="checkbox" bind:checked={items.printDate} /> Print date</label>
  <label class="field">
    <span>Last revised</span>
    <input type="date" bind:value={items.revised} />
  </label>
  <label class="field">
    <span>Caption box</span>
    <textarea rows="3" maxlength={CAPTION_MAX} placeholder="Optional" bind:value={items.caption}></textarea>
  </label>
  {#if items.caption.trim()}
    <label class="field">
      <span>Caption position</span>
      <select value={items.corner} onchange={(e) => (items.corner = e.currentTarget.value as CaptionCorner)}>
        {#each CORNERS as c (c.value)}
          <option value={c.value}>{c.label}</option>
        {/each}
      </select>
    </label>
  {/if}
</fieldset>
</details>

<style>
  summary {
    min-height: var(--control-height);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font-size: var(--text-sm);
    font-weight: 600;
    line-height: calc(var(--control-height) - var(--space-2));
    cursor: pointer;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
    margin: var(--space-2) 0 0;
    padding: 0;
    border: none;
    font-size: var(--text-sm);
  }
  .opt {
    display: flex;
    gap: var(--space-1);
    align-items: center;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  input[type='date'],
  select,
  textarea {
    width: 100%;
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
  }
  input[type='date'],
  select {
    height: var(--control-height);
  }
  textarea {
    padding: var(--space-1) var(--space-2);
    resize: vertical;
  }
</style>
