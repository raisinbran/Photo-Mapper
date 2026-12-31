<script lang="ts">
  import DateField from './DateField.svelte';
  import { dateFormats } from './dates.svelte';
  import { onMount } from 'svelte';
  import { PHOTO_SIZE_MAX, PHOTO_SIZE_MIN, PHOTO_SIZE_STEP } from './photoSize';
  import { resetSpot, styleSpot } from './highlightSpots';
  import { CAPTION_MAX, CORNERS, MAX_HIGHLIGHTS, LOGO_SIZES, NOTES_MAX, SLOTS, type ItemSettings, type LogoSide } from './pageItems';
  import { api, type CaptionCorner, type LogoSize, type PageItems, type Slot } from './api';
  import Counted from './Counted.svelte';
  import { tooltip } from './tooltip';

  let {
    items = $bindable(),
    disabled = false,
    pinSize = 1,
    onpinsize,
    names,
  }: {
    items: ItemSettings;
    /** The photos' names, for the highlights' list. */
    names?: Map<number, string>;
    disabled?: boolean;
    /** The pins' size, shared with the Map page. */
    pinSize?: number;
    onpinsize?: (size: number) => void;
  } = $props();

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

{#snippet place(key: keyof PageItems['places'], name: string, on: boolean, first: string)}
  <span class="tip-wrap place" use:tooltip={on ? '' : first}>
    <select
      aria-label={`Place of the ${name}`}
      disabled={!on}
      value={items.places[key]}
      onchange={(e) => (items.places[key] = e.currentTarget.value as Slot)}
    >
      {#each SLOTS as s (s.value)}
        <option value={s.value}>{s.label}</option>
      {/each}
    </select>
  </span>
{/snippet}

<!-- Always shown (owner, 2026-12-29); the panel scrolls where the window is small. A control that
     does nothing for now is greyed out where it stands, so nothing moves (owner, 2026-12-30). -->
<h3>On the page</h3>
<fieldset {disabled} aria-label="On the page">
  <label class="opt" use:tooltip={items.photoPages ? 'Replaced: numbered markers mark the photos while Photo pages is on.' : ''}>
    <input type="checkbox" role="switch" bind:checked={items.pictures} disabled={items.photoPages} /> Photo pins
  </label>
  <label class="opt" use:tooltip={'Numbered markers on the map, and pages after the maps with each photo under its number.'}>
    <input type="checkbox" role="switch" bind:checked={items.photoPages} /> Photo pages
  </label>
  <div class="field" role="group" aria-label="Highlighted photos">
    <span>Highlighted photos</span>
    <select aria-label="How highlighted photos show" bind:value={items.highlightStyle}>
      <option value="off">Off</option>
      <option value="pins">Large pins</option>
      <option value="cards">Cards along a side</option>
    </select>
    <span class="tip-wrap" use:tooltip={items.highlightStyle === 'cards' ? '' : 'Off: choose Cards along a side first.'}>
      <select aria-label="Side of the map for the cards" bind:value={items.highlightSide} disabled={items.highlightStyle !== 'cards'}>
        <option value="left">Left side</option>
        <option value="right">Right side</option>
        <option value="top">Top side</option>
        <option value="bottom">Bottom side</option>
      </select>
    </span>
    <span class="tip-wrap" use:tooltip={items.highlightStyle === 'off' ? 'Off: choose how highlights show first.' : ''}>
      <label class="opt">
        <input type="checkbox" role="switch" bind:checked={items.keepClear} disabled={items.highlightStyle === 'off'} /> Keep clear of drawing lines
      </label>
    </span>
    <span class="hint">{items.highlights.length} of {MAX_HIGHLIGHTS} chosen. Star photos in the list, then drag a frame on the preview to put it where you like.</span>
    {#each items.highlights as id (id)}
      {@const own = items.highlightSpots.find((s) => s.id === id)}
      <div class="highlight-row">
        <span class="name">{names?.get(id) ?? `Photo ${id}`}</span>
        <select
          aria-label="Style of {names?.get(id) ?? `photo ${id}`}"
          disabled={items.highlightStyle === 'off'}
          value={own?.style ?? ''}
          onchange={(e) => {
            const v = e.currentTarget.value;
            items.highlightSpots = styleSpot(items.highlightSpots, id, v === 'pins' || v === 'cards' ? v : null);
          }}
        >
          <option value="">Same as the rest</option>
          <option value="pins">Large pin</option>
          <option value="cards">Card</option>
        </select>
        <span class="tip-wrap" use:tooltip={own?.at ? '' : 'Placed automatically: drag its frame on the preview to place it yourself.'}>
          <button type="button" class="btn" disabled={!own?.at} onclick={() => (items.highlightSpots = resetSpot(items.highlightSpots, id))}>Reset place</button>
        </span>
      </div>
    {/each}
  </div>
  <!-- Takes effect when let go, so the page is not made again at every step of a drag. -->
  <label class="field">
    <span>Pin size</span>
    <span class="tip-wrap" use:tooltip={items.pictures || items.photoPages ? '' : 'Off: turn on Photo pins first.'}>
      <input
        type="range"
        min={PHOTO_SIZE_MIN}
        max={PHOTO_SIZE_MAX}
        step={PHOTO_SIZE_STEP}
        value={pinSize}
        aria-valuetext="{Math.round(pinSize * 100)}%"
        disabled={!items.pictures && !items.photoPages}
        onchange={(e) => onpinsize?.(Number(e.currentTarget.value))}
      />
    </span>
  </label>
  <div class="placed">
    <label class="opt"><input type="checkbox" role="switch" bind:checked={items.count} /> Photo count</label>
    {@render place('count', 'photo count', items.count, 'Off: turn on Photo count first.')}
  </div>
  <div class="placed">
    <label class="opt"><input type="checkbox" role="switch" bind:checked={items.dateRange} /> Dates the photos were taken</label>
    {@render place('dateRange', 'photo dates', items.dateRange, 'Off: turn on the photo dates first.')}
  </div>
  <div class="placed">
    <label class="opt"><input type="checkbox" role="switch" bind:checked={items.printDate} /> Print date</label>
    {@render place('printed', 'print date', items.printDate, 'Off: turn on Print date first.')}
  </div>
  <div class="field">
    <span aria-hidden="true">Last revised</span>
    <DateField label="Last revised" format={dateFormats.publish} bind:value={items.revised} />
    {@render place('revised', 'last revised date', items.revised !== '', 'Empty: pick a date first.')}
  </div>
  <div class="field" role="group" aria-label="Logos">
    <span>Logos</span>
    <!-- Above the logos, so it stays put as they are added. -->
    <div class="buttons">
      <span class="tip-wrap" use:tooltip={free < 0 ? 'Full: remove a logo first.' : ''}>
        <button type="button" class="btn" onclick={() => choose(free)} disabled={disabled || choosing || free < 0}>Add a logo…</button>
      </span>
    </div>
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
    {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  </div>
  <label class="field">
    <span>Logo size</span>
    <span class="tip-wrap" use:tooltip={logos.some(Boolean) ? '' : 'Empty: add a logo first.'}>
      <select
        value={items.logoSize}
        disabled={!logos.some(Boolean)}
        onchange={(e) => (items.logoSize = e.currentTarget.value as LogoSize)}
      >
        {#each LOGO_SIZES as s (s.value)}
          <option value={s.value}>{s.label}</option>
        {/each}
      </select>
    </span>
  </label>
  <Counted label="Caption under the map" rows={2} max={CAPTION_MAX} placeholder="Optional" bind:value={items.caption} />
  <Counted label="Notes on the map" rows={3} max={NOTES_MAX} placeholder="Optional" bind:value={items.notes} />
  <label class="field">
    <span>Notes position</span>
    <span class="tip-wrap" use:tooltip={items.notes.trim() ? '' : 'Empty: type a note first.'}>
      <select
        value={items.corner}
        disabled={!items.notes.trim()}
        onchange={(e) => (items.corner = e.currentTarget.value as CaptionCorner)}
      >
        {#each CORNERS as c (c.value)}
          <option value={c.value}>{c.label}</option>
        {/each}
      </select>
    </span>
  </label>
</fieldset>

<style>
  .highlight-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .highlight-row .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
    margin: 0;
    padding: 0;
    border: none;
    font-size: var(--text-sm);
  }
  .opt {
    display: flex;
    gap: var(--space-1);
    align-items: center;
  }
  /* A switch and its words, and under the words where its line prints. */
  .placed {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-height: var(--control-height);
  }
  .place {
    align-self: flex-start;
    width: auto;
    margin-left: calc(var(--switch-width) + var(--space-1));
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  select {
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
  select:disabled,
  input[type='range']:disabled {
    cursor: default;
    opacity: 0.6;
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
