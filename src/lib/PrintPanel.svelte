<script lang="ts">
  import { api, type PrintPreview, type PrintRequest, type PrintSaved } from './api';
  import {
    canSavePreview,
    checkPagesLine,
    PAPERS,
    PREVIEW_FAILED,
    PRINT_TEXT_MAX,
    previewLine,
    printNotes,
    savedLines,
    type PreviewImage,
    type PrintSettings,
  } from './printJob';
  import { formatBytes } from './exportJob';
  import ImageryOption from './ImageryOption.svelte';
  import type { PrintableMap } from './online';

  let {
    settings = $bindable(),
    online,
    map,
    imagery = $bindable(),
    planPrints = $bindable(),
    request,
    before,
    onareas,
    ondismiss,
  }: {
    settings: PrintSettings;
    /** Whether the online map is on, so the panel can say what is printed under the page. */
    online: boolean;
    /** The map shown now as a page can print it, or null. */
    map: PrintableMap | null;
    /** Whether to print that map under the page. */
    imagery: boolean;
    /** The person's word that their MapTiler plan includes printing. */
    planPrints: boolean;
    /** The request for the map's view right now, or why there is nothing to print. */
    request: () => PrintRequest | string;
    /** Work done before the page is made, such as capturing Google's map; throws why it failed. */
    before?: (r: PrintRequest) => Promise<void>;
    /** Switches to printing several saved areas into one file. */
    onareas: () => void;
    ondismiss: () => void;
  } = $props();

  let stage = $state<'setup' | 'preparing' | 'preview' | 'saving' | 'done'>('setup');
  let preview = $state.raw<PrintPreview | null>(null);
  let saved = $state.raw<PrintSaved | null>(null);
  let error = $state<string | null>(null);
  let imageUrl = $state<string | null>(null);
  let image = $state<PreviewImage>('loading');

  // The preview is an SVG drawn from the PDF itself; an <img> shows it without running anything in it.
  $effect(() => {
    if (!preview) return;
    const url = URL.createObjectURL(new Blob([preview.svg], { type: 'image/svg+xml' }));
    image = 'loading';
    imageUrl = url;
    return () => {
      URL.revokeObjectURL(url);
      imageUrl = null;
    };
  });

  async function makePreview() {
    error = null;
    const r = request();
    if (typeof r === 'string') {
      error = r;
      return;
    }
    stage = 'preparing';
    try {
      if (before) await before(r);
      preview = await api.preparePrint(r);
      stage = 'preview';
    } catch (e) {
      preview = null;
      error = `${e}`;
      stage = 'setup';
    }
  }

  async function save() {
    if (!preview || !canSavePreview(image)) return;
    error = null;
    stage = 'saving';
    try {
      const result = await api.savePrint(preview.token);
      if (result) {
        saved = result;
        stage = 'done';
      } else {
        stage = 'preview';
      }
    } catch (e) {
      error = `${e}`;
      stage = 'preview';
    }
  }

  function change() {
    preview = null;
    error = null;
    stage = 'setup';
  }

  const busy = $derived(stage === 'preparing' || stage === 'saving');
  const done = $derived(saved ? savedLines(saved) : null);
</script>

<div class="panel" role="dialog" aria-label="Print map to PDF">
  {#if stage === 'setup' || stage === 'preparing'}
    <div class="row">
      <p class="grow">Make a PDF page of the map's current area, with the photos and drawings it shows.</p>
      <button class="btn" onclick={onareas} disabled={busy}>Print several areas…</button>
    </div>
    <ul class="notes">
      {#each printNotes(online, map, imagery) as note}
        <li>{note}</li>
      {/each}
    </ul>
    <ImageryOption {map} bind:use={imagery} bind:planPrints disabled={busy} />
    <label class="field">
      <span>Title</span>
      <input type="text" maxlength={PRINT_TEXT_MAX} bind:value={settings.title} disabled={busy} />
    </label>
    <label class="field">
      <span>Subtitle</span>
      <input type="text" maxlength={PRINT_TEXT_MAX} bind:value={settings.subtitle} placeholder="Optional" disabled={busy} />
    </label>
    <div class="row">
      <label class="field grow">
        <span>Paper</span>
        <select bind:value={settings.paper} disabled={busy}>
          {#each PAPERS as p (p.value)}
            <option value={p.value}>{p.label}</option>
          {/each}
        </select>
      </label>
      <fieldset class="field" disabled={busy}>
        <legend>Orientation</legend>
        <label class="opt"><input type="radio" bind:group={settings.landscape} value={true} /> Landscape</label>
        <label class="opt"><input type="radio" bind:group={settings.landscape} value={false} /> Portrait</label>
      </fieldset>
    </div>
    <div class="row">
      <button class="btn primary" onclick={makePreview} disabled={busy}>
        {stage === 'preparing' ? 'Making the page…' : 'Preview page'}
      </button>
      <button class="btn" onclick={ondismiss} disabled={busy}>Cancel</button>
    </div>
  {:else if (stage === 'preview' || stage === 'saving') && preview}
    {#if imageUrl}
      <img
        class="page"
        class:hidden={image === 'failed'}
        src={imageUrl}
        alt="Preview of the printed page"
        style:aspect-ratio={`${preview.widthPt} / ${preview.heightPt}`}
        onload={() => (image = 'shown')}
        onerror={() => (image = 'failed')}
      />
    {/if}
    <p>{previewLine(preview)} <span class="muted">{formatBytes(preview.bytes)} PDF.</span></p>
    {#if checkPagesLine(preview.checkPages)}
      <p class="error" role="alert">{checkPagesLine(preview.checkPages)}</p>
    {/if}
    {#if image === 'failed'}
      <p class="error" role="alert">{PREVIEW_FAILED}</p>
    {/if}
    <p class="muted">
      This preview is drawn from the PDF that will be saved. Moving the map now does not change it.
    </p>
    {#if stage === 'saving'}
      <p>Choose where to save in the window that opened.</p>
    {/if}
    <div class="row">
      <button class="btn primary" onclick={save} disabled={busy || !canSavePreview(image)}>Save PDF…</button>
      <button class="btn" onclick={change} disabled={busy}>Change settings</button>
      <button class="btn" onclick={ondismiss} disabled={busy}>Cancel</button>
    </div>
  {:else if stage === 'done' && done}
    <div class="row">
      <p class="grow">{done.text}</p>
      <button class="btn" onclick={ondismiss}>Dismiss</button>
    </div>
    {#if done.left}
      <p role="alert">{done.left}</p>
    {/if}
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</div>

<style>
  .panel {
    position: absolute;
    left: var(--space-card-pad);
    right: var(--space-card-pad);
    top: var(--space-card-pad);
    max-width: 640px;
    max-height: calc(100% - 2 * var(--space-card-pad));
    overflow: auto;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    z-index: 3;
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: var(--space-3);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  p {
    margin: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-size: var(--text-sm);
  }
  fieldset.field {
    margin: 0;
    padding: 0;
    border: none;
    flex-direction: row;
    gap: var(--space-3);
    align-items: center;
  }
  legend {
    float: left;
    margin-right: var(--space-2);
  }
  .field input[type='text'],
  .field select {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
  }
  .opt {
    display: flex;
    gap: var(--space-1);
    align-items: center;
  }
  .page {
    display: block;
    width: 100%;
    max-height: 55vh;
    object-fit: contain;
    background: var(--color-paper);
    border: 1px solid var(--color-border);
  }
  .page.hidden {
    display: none;
  }
  .notes {
    margin: 0;
    padding-left: var(--space-3);
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
  .muted {
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
  .error {
    color: var(--color-danger);
  }
  .btn {
    flex: none;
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
  .btn.primary {
    background: var(--color-accent);
    color: var(--color-on-accent);
  }
</style>
