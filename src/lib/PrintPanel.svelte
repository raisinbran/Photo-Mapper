<script lang="ts">
  import { onDestroy, tick, untrack, type Snippet } from 'svelte';
  import { api, type PrintPreview, type PrintRequest, type PrintSaved } from './api';
  import {
    canSavePreview,
    captureKey,
    inTurn,
    MARGINS,
    pageKey,
    PREVIEW_DELAY_MS,
    PREVIEW_FAILED,
    PRINT_TEXT_MAX,
    previewLine,
    savedLines,
    SLOW_MS,
    steady,
    type PreviewImage,
    type PrintSettings,
  } from './printJob';
  import { formatBytes } from './exportJob';
  import ImageryOption from './ImageryOption.svelte';
  import Counted from './Counted.svelte';
  import PageItemsFields from './PageItemsFields.svelte';
  import { PAUSED } from './googleCapture';
  import JobProgressRow from './JobProgressRow.svelte';
  import { captureProgress, nextProgress, pagesProgress, type JobProgress } from './jobProgress';
  import HighlightHandles from './HighlightHandles.svelte';
  import { moveSpot, resetSpot } from './highlightSpots';
  import PaperPicker from './PaperPicker.svelte';
  import type { PrintableMap } from './online';
  import { boxStyle, type PageLayout } from './publishView';

  let {
    settings = $bindable(),
    orientationPicked = $bindable(false),
    map,
    imagery = $bindable(),
    planPrints = $bindable(),
    maptilerKey = false,
    request,
    before,
    captureNote = null,
    onareas,
    ondismiss,
    paused = false,
    layout = null,
    moving = false,
    picker,
    tools,
    extra,
    pinSize = 1,
    onpinsize,
    names,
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
    /** Whether a MapTiler key is saved, so that its printing switch has a use. */
    maptilerKey?: boolean;
    /**
     * The request for the map's view right now, or why there is nothing to print. The preview is
     * made again whenever something it reads changes.
     */
    request: () => PrintRequest | string;
    /**
     * Work done before the page is made, such as capturing Google's map (which it then names in
     * the request); throws why it failed. A `draft` takes fewer pictures.
     */
    before?: (r: PrintRequest, draft: boolean, onpicture: (done: number, total: number) => void) => Promise<void>;
    /** What is being captured of Google's map, which leaving Publish stops; null when nothing is. */
    captureNote?: string | null;
    /** Switches to printing several saved areas into one file. */
    onareas: () => void;
    ondismiss: () => void;
    /** Another page is showing: nothing is made until the person is back. */
    paused?: boolean;
    /** Where the page sits in the stage, over the live map; null before the stage has a size. */
    layout?: PageLayout | null;
    /** Whether the map under the page is moving, when the preview would not match it. */
    moving?: boolean;
    /** The choice of map under the page. */
    picker?: Snippet;
    /** The buttons under the page that move the map. */
    tools?: Snippet;
    /** More controls for the bar over the view. */
    extra?: Snippet;
    /** The pins' size, shared with the Map page. */
    pinSize?: number;
    onpinsize?: (size: number) => void;
    /** The photos' names, for the highlights' list. */
    names?: Map<number, string>;
  } = $props();

  /** Whether the view can be left now; a save or a change under way keeps it open. */
  export function idle(): boolean {
    return !(stage === 'saving');
  }

  let panel: HTMLElement;
  let stage = $state<'edit' | 'saving'>('edit');
  let preview = $state.raw<PrintPreview | null>(null);
  let pageImg = $state<HTMLImageElement | null>(null);
  /** The preview is not (yet) of the settings and the map as they are now. */
  let stale = $state(true);
  let making = $state(false);
  /** The page being composed: how far it is, and since when. */
  let job = $state.raw<{ startedAt: number; progress: JobProgress | null } | null>(null);
  const capturing = $derived(captureNote !== null);
  /**
   * The change being made leaves the map as it is (a title, a logo, a photo switched off), so the
   * page stays in view with no Updating card, unless it takes long.
   */
  let sameMap = $state(false);
  let slow = $state(false);
  let saved = $state.raw<PrintSaved | null>(null);
  /** Why there is no page for the settings and the map as they are now. */
  let error = $state<string | null>(null);
  let saveError = $state<string | null>(null);
  let imageUrl = $state<string | null>(null);
  let image = $state<PreviewImage>('loading');
  /** The map shows another view than the preview was made from. */
  let offView = $state(false);

  /** The request the preview was made from. */
  let made: PrintRequest | null = null;
  /**
   * The request that failed last. It is made again only when the person asks, so the same failing
   * capture does not start over and over.
   */
  let failed: PrintRequest | null = null;
  let failedWhy = '';
  /** Pictures of Google's map native code still holds, and what they were taken for. */
  let captured: { key: string; id: number; draft: boolean } | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** A change's timer ran out while a page was being made. */
  let again = false;
  let opened = false;
  let closed = false;
  /** The person left while a page was being made, so why it failed says nothing about the page. */
  let interrupted = false;
  onDestroy(() => {
    closed = true;
    clearTimeout(timer);
  });

  /** Whether `now` shows another view than `page` does. */
  function moved(now: PrintRequest, page: PrintRequest) {
    const r = steady(now, page);
    return r.extent !== page.extent || r.bearing !== page.bearing;
  }

  // The preview is an SVG drawn from the PDF itself; an <img> shows it without running anything in
  // it. A new one is decoded before it takes the old one's place, so the page does not blink.
  $effect(() => {
    if (!preview) return;
    const url = URL.createObjectURL(new Blob([preview.svg], { type: 'image/svg+xml' }));
    let current = true;
    const show = () => {
      if (!current || untrack(() => imageUrl) === url) return;
      image = 'loading';
      imageUrl = url;
    };
    image = 'loading';
    const next = new Image();
    next.src = url;
    // A picture that cannot be decoded is shown all the same, so that its failure is said.
    if (next.decode) next.decode().then(show, show);
    else show();
    return () => {
      current = false;
      URL.revokeObjectURL(url);
    };
  });

  $effect(() => {
    if (!sameMap) return;
    const timer = setTimeout(() => (slow = true), SLOW_MS);
    return () => {
      clearTimeout(timer);
      slow = false;
    };
  });

  $effect(() => {
    if (paused) {
      interrupted = true;
      clearTimeout(timer);
      return;
    }
    const now = request();
    // Kept in a local: reading `offView` here would run this again when a finished page clears it.
    const away = made !== null && typeof now !== 'string' && moved(now, made);
    offView = away;
    sameMap = made !== null && typeof now !== 'string' && !away && captureKey(steady(now, made)) === captureKey(made);
    stale = true;
    clearTimeout(timer);
    timer = setTimeout(update, opened ? PREVIEW_DELAY_MS : 0);
    opened = true;
  });

  /**
   * Composes the page for `r`, taking pictures of Google's map only when those held don't fit. A
   * preview's pictures show a little more than its page, so they often fit after a small move;
   * native code knows whether they do.
   */
  async function compose(r: PrintRequest, draft: boolean): Promise<PrintPreview> {
    const key = captureKey(r);
    const begin = () => (job = { startedAt: Date.now(), progress: null });
    const report = (p: JobProgress) => {
      if (job) job = { ...job, progress: nextProgress(job.progress, p) };
    };
    let pictured = false;
    const make = () => api.preparePrint(r, (p) => report(pagesProgress(p, pictured, true)));
    begin();
    try {
      if (draft && r.imagery && captured?.draft && captured.key !== key) {
        r.imagery.capture = captured.id;
        try {
          return await make();
        } catch {
          // Moved too far: new pictures, below. Any other reason is met again there, and said.
          begin();
        }
      }
      if (r.imagery && captured?.key === key && (draft || !captured.draft)) {
        r.imagery.capture = captured.id;
      } else if (before) {
        captured = null;
        await before(r, draft, (done, total) => {
          pictured = true;
          report(captureProgress(done, total));
        });
        if (r.imagery?.capture != null) captured = { key, id: r.imagery.capture, draft };
      }
      return await make();
    } finally {
      job = null;
    }
  }

  /** Makes the preview again if the page has changed; a change meanwhile is picked up after. */
  async function update() {
    if (making) again = true;
    if (making || closed || paused || stage !== 'edit') return;
    making = true;
    try {
      await inTurn(async () => {
        if (closed || paused) return;
        interrupted = false;
        const now = request();
        if (typeof now === 'string') {
          error = now;
          return;
        }
        // Back on the view that failed (the map may have moved in between): say why again.
        if (failed && pageKey(steady(now, failed)) === pageKey(failed)) {
          error = failedWhy;
          return;
        }
        const r = steady(now, made);
        const key = pageKey(r);
        if (!preview || !made || pageKey(made) !== key) {
          // The panel stays in view during a capture, so an earlier complaint must not.
          error = null;
          try {
            const p = await compose(r, true);
            if (closed) return;
            preview = p;
            made = r;
            saved = null;
            failed = null;
            saveError = null;
          } catch (e) {
            // Leaving stops a capture; back again, the page is simply made again.
            if (interrupted) again = true;
            else noPage(r, e);
            return;
          }
        }
        sameMap = false;
        error = null;
        const after = request();
        offView = typeof after !== 'string' && moved(after, r);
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
    imageUrl = null;
    sameMap = false;
    made = null;
    failed = r;
    failedWhy = `${e}`;
    error = failedWhy;
  }

  function retry() {
    clearTimeout(timer);
    failed = null;
    error = null;
    preview = null;
    imageUrl = null;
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
    saved = null;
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
      saved = result;
      stage = 'edit';
    } catch (e) {
      saveError = `${e}`;
      stage = 'edit';
    }
    // The map may have changed while the save was under way.
    clearTimeout(timer);
    timer = setTimeout(update, 0);
  }

  const busy = $derived(stage === 'saving');
  const canSave = $derived(stage === 'edit' && !stale && !making && error === null && preview !== null && canSavePreview(image));
  const done = $derived(saved ? savedLines(saved) : null);
  // The preview covers the live map only while both show the same page.
  const covers = $derived(
    !moving &&
      !offView &&
      image !== 'failed' &&
      (!layout || !preview || Math.abs(preview.widthPt / preview.heightPt - layout.sheet.width / layout.sheet.height) < 0.01),
  );
</script>

<div class="pub" role="dialog" aria-label="Publish map to PDF" bind:this={panel}>
  <header class="pub-top">
    <h2>Publish</h2>
    <div class="pub-seg" role="group" aria-label="What to publish">
      <button aria-pressed="true">One page</button>
      <button aria-pressed="false" onclick={onareas} disabled={busy}>Several areas</button>
    </div>
    <p class="pub-summary" role="status">
      {done ? done.text : preview ? `${previewLine(preview)} ${formatBytes(preview.bytes)} PDF.` : ''}
    </p>
    {@render extra?.()}
    <button class="btn" onclick={ondismiss} disabled={busy && !capturing}>{saved ? 'Close' : 'Cancel'}</button>
    <button class="btn primary" onclick={save} disabled={!canSave}>Save PDF…</button>
  </header>
  <div class="pub-settings">
    {#if done?.left}
      <p role="alert">{done.left}</p>
    {/if}
      <h3>Page</h3>
      <Counted label="Title" max={PRINT_TEXT_MAX} bind:value={settings.title} disabled={busy} />
      <Counted label="Subtitle" max={PRINT_TEXT_MAX} bind:value={settings.subtitle} placeholder="Optional" disabled={busy} />
      <PaperPicker value={settings.paper} onchange={(paper) => (settings.paper = paper)} disabled={busy} />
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
      <ImageryOption {picker} {map} {maptilerKey} bind:use={imagery} bind:planPrints disabled={busy} />
      <PageItemsFields bind:items={settings.items} disabled={busy} {pinSize} {onpinsize} {names} />
      {#if error ?? (image === 'failed' && preview)}
        <p class="error" role="alert">{error ?? PREVIEW_FAILED}</p>
        <button class="btn" onclick={retry} disabled={busy || making}>Try again</button>
      {/if}
      {#if saveError}
        <p class="error" role="alert">{saveError}</p>
      {/if}
  </div>
  <div class="pub-stage" aria-busy={error === null && (stale || making || job !== null)}>
    {#if imageUrl && preview}
      <img
        bind:this={pageImg}
        class="page"
        class:hidden={!covers}
        src={imageUrl}
        alt="Preview of the page"
        style={layout ? boxStyle(layout.sheet) : ''}
        onload={() => (image = 'shown')}
        onerror={() => (image = 'failed')}
      />
    {/if}
    {#if imageUrl && preview && covers && !stale && !making && error === null && preview.summary.highlightFrames?.length}
      <HighlightHandles
        img={pageImg}
        frames={preview.summary.highlightFrames}
        mapBox={preview.summary.mapBox}
        widthPt={preview.widthPt}
        heightPt={preview.heightPt}
        {names}
        onmove={(id, at) => (settings.items.highlightSpots = moveSpot(settings.items.highlightSpots, id, at))}
        onreset={(id) => (settings.items.highlightSpots = resetSpot(settings.items.highlightSpots, id))}
      />
    {/if}
    {#if error === null && (stale || making || job) && (!sameMap || slow || captureNote !== null)}
      <div class="pub-updating">
        {#key job?.startedAt}
          <JobProgressRow
            name="Updating"
            waiting="Updating…"
            progress={job?.progress ?? null}
            startedAt={job?.startedAt ?? null}
            detail={captureNote}
            paused={captureNote === PAUSED}
          />
        {/key}
      </div>
    {/if}
    <div class="pub-tools">{@render tools?.()}</div>
  </div>
</div>

<style>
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
    background: var(--color-paper);
  }
  .page.hidden {
    display: none;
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
    font-weight: 600;
  }
</style>
