<script lang="ts">
  import { onMount } from 'svelte';
  import { CAPTION_MAX, CORNERS, LOGO_SIZES, NOTES_MAX, SLOTS, type ItemSettings, type LogoSide } from './pageItems';
  import { api, type CaptionCorner, type LogoSize, type PageItems, type Slot } from './api';
  import Counted from './Counted.svelte';

  let { items = $bindable(), disabled = false }: { items: ItemSettings; disabled?: boolean } = $props();

  /** The kept logos as data addresses, or null, in their slots. */
  let logos = $state<(string | null)[]>([null, null, null]);
  let choosing = $state(false);
  let problem = $state('');
  const free = $derived(logos.findIndex((l) => !l));
  onMount(async () => {
    try {
      const kept = (await api.printLogos()) ?? [];
      logos = logos.map((_, i) => kept[i] ?? null);
    } catch (e) {
      problem = `${e}`;
    }
  });

  async function choose(slot: number) {
    choosing = true;
    problem = '';
    try {
      const chosen = await api.choosePrintLogo(slot);
      if (chosen) {
        logos[slot] = chosen;
        items.logoVersion += 1;
        // A first logo takes the bottom right; a second goes to the other corner.
        if (!items.logos[slot]) items.logos[slot] = items.logos.includes('right') ? 'left' : 'right';
      }
    } catch (e) {
      problem = `${e}`;
    }
    choosing = false;
  }

  async function remove(slot: number) {
    problem = '';
    try {
      await api.removePrintLogo(slot);
      logos[slot] = null;
      items.logos[slot] = '';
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
  <label class="opt"><input type="checkbox" bind:checked={items.pictures} /> Photo pictures by the dots</label>
  <div class="row">
    <label class="opt"><input type="checkbox" bind:checked={items.count} /> Photo count</label>
    {#if items.count}{@render place('count', 'photo count')}{/if}
  </div>
  <div class="row">
    <label class="opt"><input type="checkbox" bind:checked={items.dateRange} /> Dates the photos were taken</label>
    {#if items.dateRange}{@render place('dateRange', 'photo dates')}{/if}
  </div>
  <div class="row">
    <label class="opt"><input type="checkbox" bind:checked={items.printDate} /> Print date</label>
    {#if items.printDate}{@render place('printed', 'print date')}{/if}
  </div>
  <label class="field">
    <span>Last revised</span>
    <input type="date" bind:value={items.revised} />
  </label>
  {#if items.revised}
    <div class="row"><span>Its place</span>{@render place('revised', 'last revised date')}</div>
  {/if}
  <div class="field" role="group" aria-label="Logos">
    <span>Logos</span>
    {#each logos as logo, slot (slot)}
      {#if logo}
        <div class="logo">
          <img src={logo} alt={`Logo ${slot + 1}`} />
          <select
            aria-label={`Position of logo ${slot + 1}`}
            value={items.logos[slot]}
            onchange={(e) => (items.logos[slot] = e.currentTarget.value as LogoSide)}
          >
            <option value="">Off</option>
            <option value="left">Bottom left</option>
            <option value="right">Bottom right</option>
          </select>
          <div class="buttons">
            <button type="button" class="btn" onclick={() => choose(slot)} disabled={disabled || choosing}>Change…</button>
            <button type="button" class="btn" onclick={() => remove(slot)} disabled={disabled || choosing}>Remove</button>
          </div>
        </div>
      {/if}
    {/each}
    {#if free >= 0}
      <div class="buttons">
        <button type="button" class="btn" onclick={() => choose(free)} disabled={disabled || choosing}>Add a logo…</button>
      </div>
    {/if}
    {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  </div>
  {#if logos.some(Boolean)}
    <label class="field">
      <span>Logo size</span>
      <select value={items.logoSize} onchange={(e) => (items.logoSize = e.currentTarget.value as LogoSize)}>
        {#each LOGO_SIZES as s (s.value)}
          <option value={s.value}>{s.label}</option>
        {/each}
      </select>
    </label>
  {/if}
  <Counted label="Caption under the map" rows={2} max={CAPTION_MAX} placeholder="Optional" bind:value={items.caption} />
  <Counted label="Notes on the map" rows={3} max={NOTES_MAX} placeholder="Optional" bind:value={items.notes} />
  {#if items.notes.trim()}
    <label class="field">
      <span>Notes position</span>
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
  input[type='date'],
  select {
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
  .logo {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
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
</style>
