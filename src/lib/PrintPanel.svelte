<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { api, type PrintPreview, type PrintRequest, type PrintSaved } from './api';
  import {
    canSavePreview,
    captureKey,
    checkPagesLine,
    inTurn,
    MARGINS,
    pageKey,
    PAPERS,
    PREVIEW_DELAY_MS,
    PREVIEW_FAILED,
    PRINT_TEXT_MAX,
    previewLine,
    savedLines,
    steady,
    type PreviewImage,
    type PrintSettings,
  } from './printJob';
  import { formatBytes } from './exportJob';
  import ImageryOption from './ImageryOption.svelte';
  import type { PrintableMap } from './online';

  let {
    settings = $bindable(),
    orientationPicked = $bindable(false),
    map,
    imagery = $bindable(),
    planPrints = $bindable(),
    request,
    before,
    onareas,
    ondismiss,
  }: {
    settings: PrintSettings;
    /** Whether the person has picked the orientation; until then it follows the map's view. */
    orientationPicked?: boolean;
    /** The map shown now as a page can print it, or null. */
    map: PrintableMap | null;
    /** Whether to print that map under the page. */
    imagery: boolean;
    /** The person's word that their MapTiler plan includes printing. */
    planPrints: boolean;
    /**
     * The request for the map's view right now, or why there is nothing to print. The preview is
     * made again whenever something it reads changes.
     */
    request: () => PrintRequest | string;
    /**
     * Work done before the page is made, such as capturing Google's map (which it then names in
     * the request); throws why it failed. A `draft` takes fewer pictures.
     */
    before?: (r: PrintRequest, draft: boolean) => Promise<void>;
    /** Switches to printing several saved areas into one file. */
    onareas: () => void;
    ondismiss: () => void;
  } = $props();

  let panel: HTMLElement;
  let stage = $state<'edit' | 'saving' | 'done'>('edit');
  let preview = $state.raw<PrintPreview | null>(null);
  /** The preview is not (yet) of the settings and the map as they are now. */
  let stale = $state(true);
  let making = $state(false);
  let saved = $state.raw<PrintSaved | null>(null);
  /** Why there is no page for the settings and the map as they are now. */
  let error = $state<string | null>(null);
  let saveError = $state<string | null>(null);
  let imageUrl = $state<string | null>(null);
  let image = $state<PreviewImage>('loading');

  /** The request the preview was made from. */
  let made: PrintRequest | null = null;
  /**
   * The request that failed last. It is made again only when the person asks: a capture moves the
   * map and puts it back, which would otherwise start the same failing capture over and over.
   */
  let failed: PrintRequest | null = null;
  /** Pictures of Google's map native code still holds, and what they were taken for. */
  let captured: { key: string; id: number; draft: boolean } | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** A change's timer ran out while a page was being made. */
  let again = false;
  let opened = false;
  let closed = false;
  onDestroy(() => {
    closed = true;
    clearTimeout(timer);
  });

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

  $effect(() => {
    void request();
    stale = true;
    clearTimeout(timer);
    timer = setTimeout(update, opened ? PREVIEW_DELAY_MS : 0);
    opened = true;
  });

  /** Composes the page for `r`, taking pictures of Google's map only when those held don't fit. */
  async function compose(r: PrintRequest, draft: boolean): Promise<PrintPreview> {
    const key = captureKey(r);
    if (r.imagery && captured?.key === key && (draft || !captured.draft)) {
      r.imagery.capture = captured.id;
    } else if (before) {
      captured = null;
      const focused = document.activeElement;
      await before(r, draft);
      if (r.imagery?.capture != null) {
        captured = { key, id: r.imagery.capture, draft };
        // The capture hid this panel, which took the focus from the control in use.
        await tick();
        if (focused instanceof HTMLElement && panel?.contains(focused)) focused.focus();
      }
    }
    return api.preparePrint(r);
  }

  /** Makes the preview again if the page has changed; a change meanwhile is picked up after. */
  async function update() {
    if (making) again = true;
    if (making || closed || stage !== 'edit') return;
    making = true;
    try {
      await inTurn(async () => {
        if (closed) return;
        const now = request();
        if (typeof now === 'string') {
          error = now;
          return;
        }
        if (failed && pageKey(steady(now, failed)) === pageKey(failed)) return;
        const r = steady(now, made);
        const key = pageKey(r);
        if (!preview || !made || pageKey(made) !== key) {
          try {
            const p = await compose(r, true);
            if (closed) return;
            preview = p;
            made = r;
            failed = null;
            saveError = null;
          } catch (e) {
            noPage(r, e);
            return;
          }
        }
        error = null;
        const after = request();
        stale = typeof after === 'string' || pageKey(steady(after, r)) !== key;
      });
    } finally {
      making = false;
    }
    // Changed while the page was being made: the timer for that change found this one running.
    if (again) {
      again = false;
      clearTimeout(timer);
      timer = setTimeout(update, 0);
    }
  }

  function noPage(r: PrintRequest, e: unknown) {
    captured = null;
    preview = null;
    made = null;
    failed = r;
    error = `${e}`;
  }

  function retry() {
    clearTimeout(timer);
    failed = null;
    error = null;
    preview = null;
    made = null;
    void update();
  }

  /** Waits until the page on screen has been drawn, or could not be. */
  async function drawn(): Promise<boolean> {
    await tick();
    while (image === 'loading' && !closed) await new Promise((r) => setTimeout(r, 20));
    return canSavePreview(image) && !closed;
  }

  async function save() {
    if (!canSave || !preview || !made) return;
    saveError = null;
    stage = 'saving';
    try {
      // The live preview over Google's map uses few pictures; the file gets them all, and is
      // shown here before the save dialog opens.
      if (captured?.draft && made.imagery) {
        const r: PrintRequest = { ...made, imagery: { ...made.imagery } };
        try {
          preview = await inTurn(() => compose(r, false));
        } catch (e) {
          noPage(r, e);
          stage = 'edit';
          return;
        }
        made = r;
        if (!(await drawn())) {
          stage = 'edit';
          return;
        }
      }
      const token = preview.token;
      const result = await inTurn(() => api.savePrint(token));
      if (result) saved = result;
      stage = result ? 'done' : 'edit';
    } catch (e) {
      saveError = `${e}`;
      stage = 'edit';
    }
    // The map may have changed while the save was under way.
    if (stage === 'edit') {
      clearTimeout(timer);
      timer = setTimeout(update, 0);
    }
  }

  const busy = $derived(stage === 'saving');
  const canSave = $derived(stage === 'edit' && !stale && !making && error === null && preview !== null && canSavePreview(image));
  const done = $derived(saved ? savedLines(saved) : null);
</script>

<div class="panel" class:small={stage === 'done'} role="dialog" aria-label="Publish map to PDF" bind:this={panel}>
  {#if stage === 'done' && done}
    <div class="row">
      <p class="grow">{done.text}</p>
      <button class="btn" onclick={ondismiss}>Dismiss</button>
    </div>
    {#if done.left}
      <p role="alert">{done.left}</p>
    {/if}
  {:else}
    <div class="row head">
      <h2 class="grow">Publish to PDF</h2>
      <button class="btn" onclick={onareas} disabled={busy}>Publish several areas…</button>
    </div>
    <div class="columns">
      <div class="settings">
        <ImageryOption {map} bind:use={imagery} bind:planPrints disabled={busy} />
        <label class="field">
          <span>Title</span>
          <input type="text" maxlength={PRINT_TEXT_MAX} bind:value={settings.title} disabled={busy} />
        </label>
        <label class="field">
          <span>Subtitle</span>
          <input type="text" maxlength={PRINT_TEXT_MAX} bind:value={settings.subtitle} placeholder="Optional" disabled={busy} />
        </label>
        <label class="field">
          <span>Paper</span>
          <select bind:value={settings.paper} disabled={busy}>
            {#each PAPERS as p (p.value)}
              <option value={p.value}>{p.label}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span>Margins</span>
          <select bind:value={settings.margin} disabled={busy}>
            {#each MARGINS as m (m.value)}
              <option value={m.value}>{m.label}</option>
            {/each}
          </select>
        </label>
        <fieldset class="field" disabled={busy}>
          <legend>Orientation</legend>
          <label class="opt">
            <input type="radio" bind:group={settings.landscape} value={true} onchange={() => (orientationPicked = true)} />
            Landscape
          </label>
          <label class="opt">
            <input type="radio" bind:group={settings.landscape} value={false} onchange={() => (orientationPicked = true)} />
            Portrait
          </label>
        </fieldset>
      </div>
      <div class="view" aria-busy={error === null && (stale || making)}>
        <div class="sheet">
          {#if imageUrl && preview}
            <img
              class="page"
              class:hidden={image === 'failed'}
              class:stale={stale || making}
              src={imageUrl}
              alt="Preview of the page"
              style:aspect-ratio={`${preview.widthPt} / ${preview.heightPt}`}
              onload={() => (image = 'shown')}
              onerror={() => (image = 'failed')}
            />
          {/if}
          {#if error === null && (stale || making)}
            <span class="updating">Updating…</span>
          {/if}
        </div>
        {#if preview}
          <p class="muted">{previewLine(preview)} {formatBytes(preview.bytes)} PDF.</p>
          {#if checkPagesLine(preview.checkPages)}
            <p class="error" role="alert">{checkPagesLine(preview.checkPages)}</p>
          {/if}
        {/if}
      </div>
    </div>
    {#if error ?? (image === 'failed' && preview)}
      <div class="row">
        <p class="error grow" role="alert">{error ?? PREVIEW_FAILED}</p>
        <button class="btn" onclick={retry} disabled={busy || making}>Try again</button>
      </div>
    {/if}
    {#if saveError}
      <p class="error" role="alert">{saveError}</p>
    {/if}
    <div class="row end">
      <button class="btn" onclick={ondismiss} disabled={busy}>Cancel</button>
      <button class="btn primary" onclick={save} disabled={!canSave}>Save PDF…</button>
    </div>
  {/if}
</div>

<style>
  .panel {
    position: absolute;
    left: calc(var(--space-card-pad) + var(--map-controls-inset));
    right: var(--space-card-pad);
    top: var(--space-card-pad);
    max-width: 960px;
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
    container-type: inline-size;
  }
  .panel.small {
    max-width: 640px;
  }
  .panel > * {
    flex: none;
  }
  .columns {
    display: flex;
    gap: var(--space-4);
  }
  .settings {
    flex: 0 0 200px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .view {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  /* A fixed height, so the panel does not jump while a page is made or changes shape. */
  .sheet {
    position: relative;
    height: 55vh;
    display: grid;
    place-items: center;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
  }
  .updating {
    position: absolute;
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    font-size: var(--text-sm);
  }
  @container (max-width: 520px) {
    .columns {
      gap: var(--space-3);
    }
    .settings {
      flex-basis: 170px;
    }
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
  .row.end {
    justify-content: flex-end;
  }
  .row.head {
    align-items: center;
  }
  h2 {
    margin: 0;
    font-size: var(--text-md);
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
    flex-flow: row wrap;
    gap: var(--space-1) var(--space-3);
  }
  legend {
    padding: 0;
    margin-bottom: var(--space-1);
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
    position: absolute;
    inset: 0;
    margin: auto;
    max-width: 100%;
    max-height: 100%;
    background: var(--color-paper);
    border: 1px solid var(--color-border);
  }
  .page.stale {
    opacity: 0.6;
  }
  .page.hidden {
    display: none;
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
