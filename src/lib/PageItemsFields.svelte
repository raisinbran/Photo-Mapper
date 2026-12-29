<script lang="ts">
  import DateField from './DateField.svelte';
  import { dateFormats } from './dates.svelte';
  import { onMount } from 'svelte';
  import { CAPTION_MAX, CORNERS, SLOTS, type ItemSettings } from './pageItems';
  import { api, type CaptionCorner, type PageItems, type Slot } from './api';

  let { items = $bindable(), disabled = false }: { items: ItemSettings; disabled?: boolean } = $props();

  /** The kept logo as a data address, or null. */
  let logo = $state<string | null>(null);
  let choosing = $state(false);
  let problem = $state('');
  onMount(async () => {
    try {
      logo = (await api.printLogo()) ?? null;
    } catch (e) {
      problem = `${e}`;
    }
  });

  async function choose() {
    choosing = true;
    problem = '';
    try {
      const chosen = await api.choosePrintLogo();
      if (chosen) {
        logo = chosen;
        items.logoVersion += 1;
        if (!items.logo) items.logo = 'right';
      }
    } catch (e) {
      problem = `${e}`;
    }
    choosing = false;
  }

  async function remove() {
    problem = '';
    try {
      await api.removePrintLogo();
      logo = null;
      items.logo = '';
    } catch (e) {
      problem = `${e}`;
    }
  }
</script>

{#snippet place(key: keyof PageItems['places'], name: string)}
  <select
    class="place"
    aria-label={`Place of the ${name}`}
    value={items.places[key]}
    onchange={(e) => (items.places[key] = e.currentTarget.value as Slot)}
  >
    {#each SLOTS as s (s.value)}
      <option value={s.value}>{s.label}</option>
    {/each}
  </select>
{/snippet}

<!-- Shut until asked for, so the panel's settings fit a small window. -->
<details>
<summary>On the page</summary>
<fieldset {disabled} aria-label="On the page">
  <label class="opt"><input type="checkbox" role="switch" bind:checked={items.pictures} /> Photo pictures by the dots</label>
  <div class="row">
    <label class="opt"><input type="checkbox" role="switch" bind:checked={items.count} /> Photo count</label>
    {#if items.count}{@render place('count', 'photo count')}{/if}
  </div>
  <div class="row">
    <label class="opt"><input type="checkbox" role="switch" bind:checked={items.dateRange} /> Dates the photos were taken</label>
    {#if items.dateRange}{@render place('dateRange', 'photo dates')}{/if}
  </div>
  <div class="row">
    <label class="opt"><input type="checkbox" role="switch" bind:checked={items.printDate} /> Print date</label>
    {#if items.printDate}{@render place('printed', 'print date')}{/if}
  </div>
  <div class="field">
    <span aria-hidden="true">Last revised</span>
    <DateField label="Last revised" format={dateFormats.publish} bind:value={items.revised} />
  </div>
  {#if items.revised}
    <div class="row"><span>Its place</span>{@render place('revised', 'last revised date')}</div>
  {/if}
  <div class="field">
    <span>Logo</span>
    {#if logo}
      <img src={logo} alt="Your logo" />
    {/if}
    <div class="buttons">
      <button type="button" class="btn" onclick={choose} disabled={disabled || choosing}>{logo ? 'Change…' : 'Choose file…'}</button>
      {#if logo}
        <button type="button" class="btn" onclick={remove} disabled={disabled || choosing}>Remove</button>
      {/if}
    </div>
    {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  </div>
  {#if logo}
    <label class="field">
      <span>Logo position</span>
      <select value={items.logo} onchange={(e) => (items.logo = e.currentTarget.value as ItemSettings['logo'])}>
        <option value="">Off</option>
        <option value="left">Bottom left</option>
        <option value="right">Bottom right</option>
      </select>
    </label>
  {/if}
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
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-height: var(--control-height);
  }
  select.place {
    flex: none;
    width: auto;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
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
  select {
    height: var(--control-height);
  }
  img {
    align-self: flex-start;
    max-width: 100%;
    max-height: 3rem;
    background: var(--color-paper);
    border-radius: var(--radius-control);
  }
  .buttons {
    display: flex;
    gap: var(--space-2);
  }
  .btn {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    cursor: pointer;
  }
  .btn:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .error {
    margin: 0;
    color: var(--color-danger);
  }
  textarea {
    padding: var(--space-1) var(--space-2);
    resize: vertical;
  }
</style>
