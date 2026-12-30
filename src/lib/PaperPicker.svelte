<script lang="ts">
  import { untrack } from 'svelte';
  import type { Paper } from './api';
  import { tooltip } from './tooltip';
  import { customLimits, customPaper, PAPER_GROUPS, paperLabel, paperPoints, parseCustom, type CustomSize } from './paper';

  let {
    value,
    onchange,
    label = 'Paper',
    disabled = false,
  }: {
    value: Paper;
    /** Called with a size the composer takes; a half-typed custom size is not sent. */
    onchange: (paper: Paper) => void;
    label?: string;
    disabled?: boolean;
  } = $props();

  /** What the custom fields hold, which may be out of range while being typed. */
  let typed = $state<CustomSize>({ width: 24, height: 36, unit: 'in' });
  $effect(() => {
    const now = parseCustom(value);
    if (now && untrack(() => customPaper(typed)) !== value) typed = now;
  });

  const custom = $derived(parseCustom(value) !== null);
  const limits = $derived(customLimits(typed.unit));
  const inches = (v: number) => Math.round((v / 72) * 100) / 100;
  /** What the size fields show: the typed size, or greyed, the named sheet's own. */
  const sheet = $derived.by((): CustomSize => {
    if (custom) return typed;
    const [w, h] = paperPoints(value);
    return { width: inches(w), height: inches(h), unit: 'in' };
  });

  function pick(next: string) {
    if (next !== 'custom') return onchange(next as Paper);
    // Starts from the size on screen, so switching to Custom changes nothing by itself.
    const [w, h] = paperPoints(value);
    typed = { width: Math.round((w / 72) * 100) / 100, height: Math.round((h / 72) * 100) / 100, unit: 'in' };
    const paper = customPaper(typed);
    if (paper) onchange(paper);
  }

  function type(change: Partial<CustomSize>) {
    typed = { ...typed, ...change };
    const paper = customPaper(typed);
    if (paper) onchange(paper);
  }

  /** The same sheet in the other unit. */
  function convert(unit: CustomSize['unit']) {
    if (unit === typed.unit) return;
    const by = unit === 'mm' ? 25.4 : 1 / 25.4;
    const side = (v: number) => Math.round(v * by * 100) / 100;
    type({ unit, width: side(typed.width), height: side(typed.height) });
  }
</script>

<label class="field">
  <span>{label}</span>
  <select value={custom ? 'custom' : value} onchange={(e) => pick(e.currentTarget.value)} {disabled}>
    {#each PAPER_GROUPS as g (g.label)}
      <optgroup label={g.label}>
        {#each g.sizes as s (s.value)}
          <option value={s.value}>{paperLabel(s)}</option>
        {/each}
      </optgroup>
    {/each}
    <option value="custom">Custom size…</option>
  </select>
</label>
<!-- Always there, so picking "Custom size…" moves nothing (owner, 2026-12-30). -->
<div class="custom" use:tooltip={custom ? '' : 'Fixed: pick Custom size to change these.'}>
  <label class="field">
    <span>Width</span>
    <input type="number" min={limits[0]} max={limits[1]} step="any" value={sheet.width} onchange={(e) => type({ width: e.currentTarget.valueAsNumber })} disabled={disabled || !custom} />
  </label>
  <label class="field">
    <span>Height</span>
    <input type="number" min={limits[0]} max={limits[1]} step="any" value={sheet.height} onchange={(e) => type({ height: e.currentTarget.valueAsNumber })} disabled={disabled || !custom} />
  </label>
  <label class="field">
    <span>Unit</span>
    <select value={sheet.unit} onchange={(e) => convert(e.currentTarget.value as CustomSize['unit'])} disabled={disabled || !custom}>
      <option value="in">in</option>
      <option value="mm">mm</option>
    </select>
  </label>
</div>
{#if custom && customPaper(typed) === null}
  <p class="error" role="alert">Use {limits[0]} to {limits[1]} {typed.unit} per side.</p>
{/if}

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
    font-size: var(--text-sm);
  }
  select,
  input {
    width: 100%;
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
  }
  select:disabled,
  input:disabled {
    opacity: 0.6;
  }
  .custom :disabled {
    pointer-events: none;
  }
  .custom {
    display: grid;
    grid-template-columns: 1fr 1fr 4.5rem;
    gap: var(--space-2);
  }
  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-sm);
  }
</style>
