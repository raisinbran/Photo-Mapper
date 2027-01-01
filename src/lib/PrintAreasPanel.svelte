<script lang="ts">
  import Counted from './Counted.svelte';
  import { onMount, type Snippet, untrack } from 'svelte';
  import { api, type Extent, type Margin, type Paper, type PrintArea, type PrintPreview, type PrintRequest, type PrintSaved, type PrintSet, type PrintSummary, type SetView, type PublishRequest } from './api';
  import AreaOverlay from './AreaOverlay.svelte';
  import HighlightHandles from './HighlightHandles.svelte';
  import { moveSpot, resetSpot } from './highlightSpots';
  import { metricPaper } from './paper';
  import { halfTurn,
    buildPublishRequest,
    DEFAULT_PAGE,
    includedAreas,
    MAX_AREAS,
    moved,
    NAME_MAX,
    newAreaName,
    newSetName,
    newSetProject,
    scopeFrom,
    scopeValue,
    startScope,
    visibleSets,
    type SetScope,
    pageName,
    newAreaPage,
    atScale,
    scaleOf,
    shapedExtent,
    shapeOf,
    pageOf,
    publishBlocked,
    withChanges,
    type AreaHost,
    type PageSettings,
  } from './printAreas';
  import { canSavePreview, DEFAULT_MARGIN, inTurn, MARGINS, PRINT_TEXT_MAX, printArea, printExtent, savedLines, type CameraState, type PreviewImage } from './printJob';
  import { formatBytes } from './exportJob';
  import ImageryOption from './ImageryOption.svelte';
  import PageItemsFields from './PageItemsFields.svelte';
  import { noFilters, type Filters } from './filters';
  import { captureView, viewFilters, viewItems } from './sheetView';
  import { captureProgress, nextProgress, pagesProgress, type JobProgress } from './jobProgress';
  import { PAUSED } from './googleCapture';
  import JobProgressRow from './JobProgressRow.svelte';
  import { defaultItems, pageItems, type ItemSettings } from './pageItems';
  import PaperPicker from './PaperPicker.svelte';
  import type { PrintableMap } from './online';

  let {
    host,
    camera,
    content,
    map,
    imagery = $bindable(),
    items = $bindable(defaultItems()),
    projects = [],
    filters = noFilters,
    basemap = '',
    onrestore,
    before,
    captureNote = null,
    paused = false,
    onshow,
    ondismiss,
    onsingle,
    picker,
    tools,
    extra,
    pinSize = 1,
    names,
    onpinsize,
  }: {
    host: AreaHost | null;
    /** The map's camera now, for "Add current view". */
    camera: () => CameraState | null;
    /** What the map draws now, as the page needs it, or why there is nothing to print. */
    content: () => Pick<PrintRequest, 'photos' | 'drawings' | 'imagery'> | string;
    /** The map shown now as a page can print it, or null. */
    map: PrintableMap | null;
    /** Whether to print that map under every page. */
    imagery: boolean;
    /** What is added to every page. */
    items?: ItemSettings;
    /** The projects a sheet set can belong to. */
    projects?: { id: number; name: string }[];
    /** The photo filters and map as they are now, which the chosen set remembers. */
    filters?: Filters;
    basemap?: string;
    /** Puts a set's filters and map back. */
    onrestore?: (filters: Filters, basemap: string | null) => void;
    /**
     * Work done before the pages are made, such as capturing Google's map; throws why it failed.
     * `onpicture` hears how many of the capture's pictures are taken.
     */
    before?: (r: PublishRequest, onpicture: (done: number, total: number) => void) => Promise<void>;
    /** What is being captured of Google's map, which leaving Publish stops; null when nothing is. */
    captureNote?: string | null;
    /** Another page is showing: what changes there is not kept in the set. */
    paused?: boolean;
    /** Frames the map on an area. */
    onshow: (e: Extent) => void;
    ondismiss: () => void;
    /** Switches back to publishing one page. */
    onsingle?: () => void;
    /** The choice of map under the pages. */
    picker?: Snippet;
    /** The buttons under the map that move it. */
    tools?: Snippet;
    /** More controls for the bar over the view. */
    extra?: Snippet;
    /** The pins' size, shared with the Map page. */
    pinSize?: number;
    /** The photos' names, for the highlights' list. */
    names?: Map<number, string>;
    onpinsize?: (size: number) => void;
  } = $props();

  /** Whether the view can be left now; a save or a change under way keeps it open. */
  export function idle(): boolean {
    // Leaving stops a capture of Google's map, so it does not keep the view open.
    return !working || capturing;
  }

  let sets = $state.raw<PrintSet[]>([]);
  let setId = $state<number | null>(null);
  /** Which sets the picker lists, and the search text that narrows them. */
  let scope = $state<SetScope>(untrack(() => startScope(filters.project)));
  let query = $state('');
  const listed = $derived(visibleSets(sets, scope, query, setId));
  let areaId = $state<number | null>(null);
  let drawing = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  /** Bumped when a change is refused, so the controls show the stored values again. */
  let refused = $state(0);
  /**
   * What a Delete asks about: the target and the words it showed, kept together, so the question
   * and the delete always name the same thing. Cleared whenever the chosen set changes.
   */
  type Confirm = { kind: 'set' | 'area'; id: number; setId: number; text: string };
  let confirming = $state<Confirm | null>(null);
  /** False once a read of the sets failed: the list may not be what is stored, so nothing can change. */
  let current = $state(false);
  /** The page settings new areas start with: those of the area chosen last. */
  let nextPage = $state<PageSettings>({ ...DEFAULT_PAGE });

  let title = $state('');
  let titleFor = $state<number | null>(null);
  /** The view last kept for the chosen set, and one waiting to be. */
  let lastView = '';
  let pending: { id: number; view: SetView } | null = null;
  let viewTimer: ReturnType<typeof setTimeout> | undefined;
  let keyPage = $state(true);
  /** Brings a note that appears below the fold of the settings column into sight. */
  const reveal = (node: HTMLElement) => void node.scrollIntoView?.({ block: 'nearest' });
  let keyPaper = $state<Paper>('letter');
  let keyLandscape = $state(true);
  let keyMargin = $state<Margin>(DEFAULT_MARGIN);

  let stage = $state<'edit' | 'preparing' | 'preview' | 'saving'>('edit');
  /** How far the pages being made are, and when their work began. */
  let progress = $state.raw<JobProgress | null>(null);
  let startedAt = $state<number | null>(null);
  const capturing = $derived(captureNote !== null);
  let preview = $state.raw<PrintPreview | null>(null);
  /** The areas the previewed file was made from, to name its pages. */
  let previewAreas = $state.raw<PrintArea[]>([]);
  let previewKey = $state(false);
  let pageIndex = $state(0);
  let pageSvg = $state<{ svg: string; widthPt: number; heightPt: number; summary: PrintSummary } | null>(null);
  let pageImg = $state<HTMLImageElement | null>(null);
  let seen = $state(new Set<number>());
  let imageUrl = $state<string | null>(null);
  let image = $state<PreviewImage>('loading');
  let saved = $state.raw<PrintSaved | null>(null);
  /** The pages seen so far, small, to go back to. */
  let thumbs = $state<Record<number, string>>({});
  /** What the map drew when the pages were made. */
  let prepared = '';
  let changedNote = $state<string | null>(null);

  const set = $derived(sets.find((s) => s.id === setId) ?? null);
  // Another set chosen (or the chosen one gone): a question about the old one no longer stands.
  $effect(() => {
    if (confirming && confirming.setId !== setId) confirming = null;
  });
  const area = $derived(set?.areas.find((a) => a.id === areaId) ?? null);
  const why = $derived(publishBlocked(set));
  const sheets = $derived(set ? includedAreas(set).length : 0);

  // Choosing a set brings back what it remembers; a set with nothing saved takes its name as the
  // title and keeps the screen as it is, but for its project.
  $effect(() => {
    const s = set;
    if (!s || titleFor === s.id) return;
    untrack(() => {
      flushView();
      const view = s.view ?? null;
      const project = s.project ?? null;
      title = view ? view.title : s.name;
      if (view) {
        items = viewItems(view, items);
        imagery = view.imagery;
      }
      lastView = view ? JSON.stringify(view) : '';
      onrestore?.(viewFilters(view, project, filters), view?.basemap ?? null);
      titleFor = s.id;
    });
  });

  // What the chosen set remembers is kept a moment after it changes.
  $effect(() => {
    const view = captureView(title, filters, basemap, imagery, items);
    const id = titleFor;
    if (paused || id === null || id !== setId) return;
    const text = JSON.stringify(view);
    untrack(() => {
      if (text === (pending ? JSON.stringify(pending.view) : lastView)) return;
      clearTimeout(viewTimer);
      pending = { id, view };
      viewTimer = setTimeout(flushView, 600);
    });
  });

  function flushView() {
    clearTimeout(viewTimer);
    const next = pending;
    if (!next) return;
    pending = null;
    lastView = JSON.stringify(next.view);
    sets = sets.map((s) => (s.id === next.id ? { ...s, view: next.view } : s));
    void (async () => {
      try {
        await api.savePrintSetView(next.id, next.view);
      } catch (e) {
        error = `The sheet set's filters and text could not be kept: ${e}`;
      }
    })();
  }

  const moveSet = (project: number | null) =>
    run(async () => {
      if (!set) return;
      await api.setPrintSetProject(set.id, project);
      scope = project ?? 'none';
      onrestore?.({ ...filters, project }, null);
    });

  $effect(() => {
    if (!pageSvg) return;
    const url = URL.createObjectURL(new Blob([pageSvg.svg], { type: 'image/svg+xml' }));
    image = 'loading';
    imageUrl = url;
    return () => {
      URL.revokeObjectURL(url);
      imageUrl = null;
    };
  });

  async function load() {
    current = false;
    sets = await api.listPrintSets();
    current = true;
    if (!sets.some((s) => s.id === setId)) setId = sets[0]?.id ?? null;
    const s = sets.find((x) => x.id === setId);
    if (!s?.areas.some((a) => a.id === areaId)) areaId = null;
  }

  /**
   * Runs one change at a time, then reads the sets again so every frame and row is as stored. Any
   * pending delete question is dropped first: its text named the set as it was, and a change of
   * any kind can make that wrong. The confirmed delete runs through here too, after its question
   * has closed.
   */
  async function run(change: () => Promise<void>) {
    if (busy || !current) return;
    confirming = null;
    busy = true;
    error = null;
    let changed = false;
    try {
      await change();
      changed = true;
    } catch (e) {
      error = e instanceof Error ? e.message : `${e}`;
      refused++;
    }
    await reload(changed);
    busy = false;
  }

  /** Reads the sets again; on failure says what is known and leaves editing off until a retry. */
  async function reload(changed: boolean) {
    try {
      await load();
    } catch (e) {
      const why = e instanceof Error ? e.message : `${e}`;
      error = changed
        ? `Your change was saved, but the sheet sets could not be read again (${why}). Reload them before changing anything else.`
        : `The sheet sets could not be read (${why}). Reload them before changing anything.`;
    }
  }

  async function retryLoad() {
    if (busy) return;
    confirming = null;
    busy = true;
    error = null;
    await reload(false);
    busy = false;
  }

  onMount(() => {
    void retryLoad();
    return () => {
      flushView();
      dropThumbs();
    };
  });

  function choose(a: PrintArea) {
    areaId = a.id;
    nextPage = pageOf(a);
  }

  const newSet = () =>
    run(async () => {
      const project = newSetProject(scope, filters.project);
      const s = await api.createPrintSet(newSetName(sets.filter((x) => x.project === project)), project);
      query = '';
      setId = s.id;
      areaId = null;
    });

  const renameSet = (name: string) =>
    run(async () => {
      if (set && name.trim() !== set.name) await api.renamePrintSet(set.id, name);
    });

  /** A new area is fitted to its page, so its size is set on the map, and takes its own shape's orientation. */
  function add(extent: Extent) {
    drawing = false;
    return run(async () => {
      let s = set;
      if (!s) {
        const project = newSetProject(scope, filters.project);
        s = await api.createPrintSet(newSetName(sets.filter((x) => x.project === project)), project);
        setId = s.id;
      }
      if (s.areas.length >= MAX_AREAS) throw new Error(`A sheet set can hold at most ${MAX_AREAS} areas.`);
      const a = await api.addPrintArea(s.id, { name: newAreaName(s.areas), extent, ...newAreaPage({ ...nextPage, scale: null }, extent), bearing: 0, included: true });
      areaId = a.id;
    });
  }

  function addView() {
    const b = printArea(camera());
    if (typeof b === 'string') {
      error = b;
      return;
    }
    // The largest box of the page's shape inside the view, so nothing outside it is taken in.
    const view = printExtent(b);
    const page = newAreaPage({ ...nextPage, scale: null }, view);
    void add(shapedExtent(view, shapeOf(page), 'inside'));
  }

  const update = (a: PrintArea, changes: Parameters<typeof withChanges>[1]) =>
    run(async () => {
      const next = withChanges(a, changes);
      // A new page size changes the map window's shape, and the area's with it, about its middle.
      const reshaped = ['paper', 'landscape', 'margin'].some((k) => k in changes) && next.scale === null;
      if (reshaped) next.extent = shapedExtent(next.extent, shapeOf(next), 'area');
      const stored = await api.updatePrintArea(a.id, next);
      if (stored.id === areaId) nextPage = pageOf(stored);
    });

  /** Feet to the inch on inch paper, the `n` of 1:n on metric, to a tenth. */
  const perUnit = (a: PrintArea) => (metricPaper(a.paper) ? 1 : 12);
  const shownScale = (a: PrintArea) => Math.round((scaleOf(a.extent, a) / perUnit(a)) * 10) / 10;

  function setScale(a: PrintArea, field: HTMLInputElement) {
    const n = field.valueAsNumber * perUnit(a);
    const extent = n > 0 ? atScale(a.extent, a, n) : null;
    // Past the map's limit, or no number: the field goes back to what the area is.
    if (extent && extent.south > -85.0511 && extent.north < 85.0511 && extent.east - extent.west <= 360)
      void update(a, { extent, scale: null });
    else field.value = String(shownScale(a));
  }

  const reorder = (index: number, delta: number) =>
    run(async () => {
      if (!set) return;
      const ids = moved(
        set.areas.map((a) => a.id),
        index,
        delta,
      );
      if (ids) await api.reorderPrintAreas(set.id, ids);
    });

  const duplicate = (a: PrintArea) =>
    run(async () => {
      areaId = (await api.duplicatePrintArea(a.id)).id;
    });

  function ask(kind: 'set' | 'area', id: number, text: string) {
    if (setId !== null) confirming = { kind, id, setId, text };
  }

  function remove(c: Confirm) {
    confirming = null;
    // Only the target the question named, and only while its set is still the one shown.
    if (c.setId !== setId) return;
    return run(async () => {
      if (c.kind === 'set') await api.deletePrintSet(c.id);
      else await api.deletePrintArea(c.id);
    });
  }

  async function publish() {
    if (!set || why || busy || !current) return;
    const c = content();
    if (typeof c === 'string') {
      error = c;
      return;
    }
    error = null;
    changedNote = null;
    drawing = false;
    confirming = null;
    prepared = JSON.stringify(c);
    progress = null;
    startedAt = null;
    stage = 'preparing';
    const key = keyPage ? { paper: keyPaper, landscape: keyLandscape, margin: keyMargin } : null;
    const request = buildPublishRequest(set, title, key, c.photos, c.drawings, c.imagery, { ...pageItems(items), pinSize });
    try {
      const p = await inTurn(async () => {
        startedAt = Date.now();
        let captured = false;
        const report = (p: JobProgress) => (progress = nextProgress(progress, p));
        await before?.(request, (done, total) => {
          captured = true;
          report(captureProgress(done, total));
        });
        return api.preparePublish(request, (p) => report(pagesProgress(p, captured)));
      });
      preview = p;
      previewAreas = includedAreas(set);
      previewKey = key !== null;
      dropThumbs();
      pageIndex = 0;
      seen = new Set();
      pageSvg = { svg: p.svg, widthPt: p.widthPt, heightPt: p.heightPt, summary: p.summary };
      stage = 'preview';
    } catch (e) {
      const refusal = `${e}`;
      busy = true;
      stage = 'edit';
      await reload(false);
      // The refusal comes first; a failed read adds its own line.
      error = error ? `${refusal} ${error}` : refusal;
      busy = false;
    }
  }

  async function showPage(index: number) {
    if (!preview || busy || index < 0 || index >= preview.pages) return;
    busy = true;
    error = null;
    try {
      const p = await api.printPagePreview(preview.token, index);
      pageIndex = index;
      pageSvg = p;
    } catch (e) {
      error = `${e}`;
    } finally {
      busy = false;
    }
  }

  async function save() {
    if (!preview || !canSavePreview(image) || busy) return;
    error = null;
    saved = null;
    busy = true;
    stage = 'saving';
    try {
      const result = await api.savePrint(preview.token);
      saved = result;
      stage = 'preview';
    } catch (e) {
      error = `${e}`;
      stage = 'preview';
    } finally {
      busy = false;
    }
  }

  // The pages are of the photos and map as they were; after a change they are made again.
  $effect(() => {
    if (stage !== 'preview' || JSON.stringify(content()) === prepared) return;
    backToAreas();
    changedNote = 'The photos or map changed. Preview the pages again.';
  });

  function dropThumbs() {
    for (const url of Object.values(thumbs)) URL.revokeObjectURL(url);
    thumbs = {};
  }

  function backToAreas() {
    dropThumbs();
    preview = null;
    pageSvg = null;
    saved = null;
    error = null;
    stage = 'edit';
    void retryLoad();
  }

  /** The image for the page on screen now was drawn; an older page's image, still loading, counts nothing. */
  function shown(img: Element) {
    if (img.getAttribute('src') !== imageUrl) return;
    image = 'shown';
    seen = new Set([...seen, pageIndex]);
    if (pageSvg && !thumbs[pageIndex]) thumbs[pageIndex] = URL.createObjectURL(new Blob([pageSvg.svg], { type: 'image/svg+xml' }));
  }

  const done = $derived(saved ? savedLines(saved) : null);
  const working = $derived(busy || stage === 'preparing' || stage === 'saving');
  // Editing also stays off while the list on screen may not be what is stored, and while pages
  // made from it are on screen.
  const locked = $derived(working || !current || stage !== 'edit');
  const pages = $derived(sheets + (keyPage && sheets > 0 ? 1 : 0));
</script>

<div class="pub" role="dialog" aria-label="Publish several areas">
  <header class="pub-top">
    <h2>Publish</h2>
    <div class="pub-seg" role="group" aria-label="What to publish">
      <!-- Off while a change and its re-read are under way, so no closed view keeps working behind
           a new one; a failed re-read ends the work and turns it back on. -->
      <button aria-pressed="false" onclick={onsingle} disabled={working}>One page</button>
      <button aria-pressed="true">Several areas</button>
    </div>
    <p class="pub-summary" role="status">{done ? done.text : preview && stage !== 'edit' ? `${preview.pages} pages. ${formatBytes(preview.bytes)} PDF.` : ''}</p>
    {@render extra?.()}
    <button class="btn" onclick={ondismiss} disabled={working && !capturing}>{saved ? 'Close' : 'Cancel'}</button>
    <button class="btn primary" onclick={save} disabled={stage !== 'preview' || working || !canSavePreview(image)}>Save PDF…</button>
  </header>

  <div class="pub-settings">
    {#if !current && !working}
      <button class="btn" onclick={retryLoad}>Reload sheet sets</button>
    {/if}
    <div class="row">
      <label class="field">
        <span>Show sets of</span>
        <select value={scopeValue(scope)} onchange={(e) => (scope = scopeFrom(e.currentTarget.value))} disabled={locked}>
          <option value="all">All projects</option>
          <option value="none">No project</option>
          {#each projects as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>
      </label>
      <label class="field grow">
        <span>Search sets</span>
        <input type="search" placeholder="Part of a set name" bind:value={query} disabled={locked} />
      </label>
    </div>
    <div class="row">
      <label class="field grow">
        <span>Sheet set ({listed.length} of {sets.length})</span>
        <select value={setId} onchange={(e) => (setId = Number(e.currentTarget.value), areaId = null)} disabled={locked || sets.length === 0}>
          {#if sets.length === 0}<option value={null}>No sets yet</option>{/if}
          {#each listed as s (s.id)}
            <option value={s.id}>{s.name}</option>
          {/each}
        </select>
      </label>
      <button class="btn" onclick={newSet} disabled={locked}>New set</button>
    </div>
    {#key refused}
    {#if set}
      <div class="row">
        <label class="field grow">
          <span>Set name</span>
          <input type="text" maxlength={NAME_MAX} value={set.name} onchange={(e) => renameSet(e.currentTarget.value)} disabled={locked} />
        </label>
        <button
          class="btn"
          onclick={() =>
            ask('set', set.id, `Delete “${set.name}” and its ${set.areas.length} ${set.areas.length === 1 ? 'area' : 'areas'}? Photos and drawings are not touched.`)}
          disabled={locked}>Delete set</button
        >
      </div>
      {#if projects.length > 0}
        <label class="field">
          <span>Project</span>
          <select value={set.project ?? ''} onchange={(e) => moveSet(e.currentTarget.value === '' ? null : Number(e.currentTarget.value))} disabled={locked}>
            <option value="">No project</option>
            {#each projects as p (p.id)}
              <option value={p.id}>{p.name}</option>
            {/each}
          </select>
        </label>
      {/if}
    {/if}
    {/key}
    {#if confirming?.kind === 'set'}
      <div class="confirm" role="alert">
        <p>{confirming.text}</p>
        <button class="btn danger" onclick={() => confirming && remove(confirming)} disabled={locked}>Delete</button>
        <button class="btn" onclick={() => (confirming = null)}>Keep</button>
      </div>
    {/if}

    <div class="row">
      <button class="btn" class:primary={drawing} aria-pressed={drawing} onclick={() => (drawing = !drawing)} disabled={locked}>
        {drawing ? 'Drawing: drag on the map' : 'Draw area'}
      </button>
      <button class="btn" onclick={addView} disabled={locked}>Add current view</button>
    </div>
    {#if drawing}
      <fieldset class="settings" disabled={locked}>
        <legend>New area</legend>
        <PaperPicker label="New area paper" value={nextPage.paper} onchange={(paper) => (nextPage = { ...nextPage, paper })} />
      </fieldset>
      <p class="muted">Click the map to place the frame on the pointer, or drag to size it. Then pull its corners or edges, as with a crop box. Press Esc to stop.</p>
    {/if}

    {#key refused}
    {#if set && set.areas.length > 0}
      <ol class="areas" aria-label="Areas in sheet order">
        {#each set.areas as a, i (a.id)}
          <li class:chosen={a.id === areaId}>
            <input
              type="checkbox"
              checked={a.included}
              aria-label={`Include ${a.name}`}
              onchange={(e) => update(a, { included: e.currentTarget.checked })}
              disabled={locked}
            />
            <button class="name" aria-pressed={a.id === areaId} onclick={() => choose(a)}>{i + 1}. {a.name}</button>
            <button class="mini" aria-label={`Move ${a.name} up`} onclick={() => reorder(i, -1)} disabled={locked || i === 0}>↑</button>
            <button class="mini" aria-label={`Move ${a.name} down`} onclick={() => reorder(i, 1)} disabled={locked || i === set.areas.length - 1}>↓</button>
            <button class="mini" aria-label={`Copy ${a.name}`} onclick={() => duplicate(a)} disabled={locked || set.areas.length >= MAX_AREAS}>Copy</button>
            <button class="mini" aria-label={`Delete ${a.name}`} onclick={() => ask('area', a.id, `Delete “${a.name}”?`)} disabled={locked}>Delete</button>
          </li>
          {#if confirming?.kind === 'area' && confirming.id === a.id}
            <li class="confirm" role="alert">
              <p>{confirming.text}</p>
              <button class="btn danger" onclick={() => confirming && remove(confirming)} disabled={locked}>Delete</button>
              <button class="btn" onclick={() => (confirming = null)}>Keep</button>
            </li>
          {/if}
        {/each}
      </ol>
    {:else if set}
      <p class="muted">No areas yet. Draw one on the map or add the current view.</p>
    {/if}

    {#if area}
      <fieldset class="settings" disabled={locked}>
        <legend>{area.name}</legend>
        <label class="field">
          <span>Name</span>
          <input type="text" maxlength={NAME_MAX} value={area.name} onchange={(e) => update(area, { name: e.currentTarget.value })} />
        </label>
        <PaperPicker value={area.paper} onchange={(paper) => update(area, { paper })} />
        <div class="row">
          <label class="field">
            <span>Orientation</span>
            <select value={area.landscape ? 'landscape' : 'portrait'} onchange={(e) => update(area, { landscape: e.currentTarget.value === 'landscape' })}>
              <option value="landscape">Landscape</option>
              <option value="portrait">Portrait</option>
            </select>
          </label>
        </div>
        <div class="row">
          <label class="field grow">
            <!-- The scale the area prints at; a number typed here sizes the area about its middle. -->
            <span>{metricPaper(area.paper) ? 'Scale 1:' : 'Scale: 1 inch in feet'}</span>
            <input
              type="number"
              min="0"
              step="any"
              value={shownScale(area)}
              onchange={(e) => setScale(area, e.currentTarget)}
            />
          </label>
          <label class="field">
            <span>Margins</span>
            <select value={area.margin} onchange={(e) => update(area, { margin: e.currentTarget.value as Margin })}>
              {#each MARGINS as m (m.value)}
                <option value={m.value}>{m.label}</option>
              {/each}
            </select>
          </label>
        </div>
        <label class="field">
          <span>Turn (degrees)</span>
          <input
            type="number"
            min="-180"
            max="180"
            step="any"
            value={area.bearing}
            onchange={(e) => {
              const deg = e.currentTarget.valueAsNumber;
              if (Number.isFinite(deg) && Math.abs(deg) <= 360) void update(area, { bearing: halfTurn(deg) });
              else e.currentTarget.value = String(area.bearing);
            }}
          />
        </label>
        <p class="muted">
          Drag inside the frame to move it, its edges or corners to resize it.
        </p>
        <button class="btn" onclick={() => onshow(area.extent)}>Show on map</button>
      </fieldset>
    {/if}
    {/key}

    {#if set && set.areas.length > 0}
      <fieldset class="settings" disabled={locked}>
        <legend>Every page</legend>
        <Counted label="Title on every page" max={PRINT_TEXT_MAX} bind:value={title} />
        <label class="opt"><input type="checkbox" role="switch" bind:checked={keyPage} /> Key page</label>
        {#if keyPage}
          <PaperPicker label="Key page paper" value={keyPaper} onchange={(paper) => (keyPaper = paper)} />
          <div class="row">
            <label class="field">
              <span>Orientation</span>
              <select bind:value={keyLandscape}>
                <option value={true}>Landscape</option>
                <option value={false}>Portrait</option>
              </select>
            </label>
            <label class="field">
              <span>Margins</span>
              <select bind:value={keyMargin}>
                {#each MARGINS as m (m.value)}
                  <option value={m.value}>{m.label}</option>
                {/each}
              </select>
            </label>
          </div>
        {/if}
        <ImageryOption {picker} {map} bind:use={imagery} />
        <PageItemsFields bind:items {pinSize} {onpinsize} {names} />
        {#if why}<p class="muted">{why}</p>{/if}
      </fieldset>
    {/if}
    {#if changedNote}
      <p class="muted" role="status" use:reveal>{changedNote}</p>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if done?.left}
      <p role="alert">{done.left}</p>
    {/if}
  </div>

  <div class="pub-stage">
  {#if stage === 'edit'}
    <AreaOverlay
      {host}
      areas={set?.areas ?? []}
      selectedId={areaId}
      {drawing}
      next={nextPage}
      busy={locked}
      onselect={(id) => {
        const a = set?.areas.find((x) => x.id === id);
        if (a) choose(a);
      }}
      onchange={(a, extent, sized) => update(a, sized ? { extent, scale: null } : { extent })}
      onturn={(a, bearing) => update(a, { bearing })}
      ondraw={add}
      oncanceldraw={() => (drawing = false)}
    />
  {/if}
    <div class="pub-seg stage-seg" role="group" aria-label="Areas and pages">
      <button aria-pressed={stage === 'edit'} onclick={backToAreas} disabled={working}>Place areas</button>
      <button aria-pressed={stage !== 'edit'} onclick={publish} disabled={working || !current || why !== null || stage !== 'edit'}>
        {#if pages === 0}Preview pages{:else}Preview {pages} {pages === 1 ? 'page' : 'pages'}{/if}
      </button>
    </div>
    {#if stage === 'preparing'}
      <div class="sheets"><div class="pub-updating"><JobProgressRow
          name="Making the pages"
          {progress}
          {startedAt}
          detail={captureNote}
          paused={captureNote === PAUSED}
        /></div></div>
    {:else if (stage === 'preview' || stage === 'saving') && preview && pageSvg}
      <div class="sheets">
        {#key imageUrl}
          {#if imageUrl}
            <img
              bind:this={pageImg}
              class="page"
              class:hidden={image === 'failed'}
              src={imageUrl}
              alt={`Preview of ${pageName(pageIndex, previewAreas, previewKey)}`}
              style:aspect-ratio={`${pageSvg.widthPt} / ${pageSvg.heightPt}`}
              onload={(e) => shown(e.currentTarget)}
              onerror={(e) => {
                if (e.currentTarget.getAttribute('src') === imageUrl) image = 'failed';
              }}
            />
          {/if}
        {/key}
        {#if stage === 'preview' && imageUrl && image !== 'failed' && pageSvg.summary.highlightFrames?.length}
          <HighlightHandles
            img={pageImg}
            frames={pageSvg.summary.highlightFrames}
            mapBox={pageSvg.summary.mapBox}
            widthPt={pageSvg.widthPt}
            heightPt={pageSvg.heightPt}
            {names}
            onmove={(id, at) => (items.highlightSpots = moveSpot(items.highlightSpots, id, at))}
            onreset={(id) => (items.highlightSpots = resetSpot(items.highlightSpots, id))}
          />
        {/if}
        <div class="row">
          <button class="btn" onclick={() => showPage(pageIndex - 1)} disabled={working || pageIndex === 0}>Previous</button>
          <p class="center" aria-live="polite">
            Page {pageIndex + 1} of {preview.pages}: {pageName(pageIndex, previewAreas, previewKey)}
          </p>
          <button class="btn" onclick={() => showPage(pageIndex + 1)} disabled={working || pageIndex >= preview.pages - 1}>Next</button>
        </div>
        {#if image === 'failed'}
          <p class="error" role="alert">
            This page could not be shown.
            <button class="btn" onclick={() => showPage(pageIndex)} disabled={working}>Try this page again</button>
          </p>
        {/if}
        <p class="muted">Viewed {seen.size} of {preview.pages} pages.</p>
        <div class="strip">
          {#each Array.from({ length: preview.pages }, (_, i) => i) as i (i)}
            <button class="thumb" class:chosen={i === pageIndex} onclick={() => showPage(i)} disabled={working} aria-label={`Show page ${i + 1}`}>
              {#if thumbs[i]}<img src={thumbs[i]} alt="" />{/if}
              <span>{i + 1}</span>
            </button>
          {/each}
        </div>
      </div>
    {:else}
      <div class="pub-tools">{@render tools?.()}</div>
    {/if}
  </div>
</div>

<style>
  p {
    margin: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-2);
  }
  /* Wide enough to read its choice; the boxes beside it wrap instead. */
  .grow {
    flex: 1;
    min-width: 9rem;
  }
  .center {
    text-align: center;
    align-self: center;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-size: var(--text-sm);
  }
  .field input[type='text'],
  .field input[type='search'],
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
    font-size: var(--text-sm);
  }
  .settings {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
  }
  .areas {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .areas li {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: var(--space-1);
    padding: 2px var(--space-1);
    border-radius: var(--radius-control);
  }
  .areas li.chosen {
    background: var(--color-surface-selected);
  }
  /* The name takes its own line, so the column's buttons never cut it. */
  .name {
    flex: 1 1 calc(100% - 2.5rem);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    border: none;
    background: none;
    color: var(--color-text);
    font: inherit;
    cursor: pointer;
  }
  .mini {
    flex: none;
    padding: 0 var(--space-1);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font-size: var(--text-sm);
    cursor: pointer;
  }
  .confirm {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .stage-seg {
    position: absolute;
    top: var(--space-2);
    left: var(--space-2);
    z-index: 3;
    pointer-events: auto;
    box-shadow: var(--shadow-overlay);
  }
  /* The pages cover the map while they are on screen. */
  .sheets {
    position: absolute;
    inset: 0;
    z-index: 2;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    overflow: auto;
    padding: calc(var(--control-height) + var(--space-4)) var(--space-4) var(--space-3);
    background: var(--color-card-inset);
    pointer-events: auto;
  }
  .page {
    flex: 1 1 0;
    min-height: 200px;
    max-width: 100%;
    object-fit: contain;
  }
  .strip {
    display: flex;
    flex: none;
    gap: var(--space-2);
    max-width: 100%;
    overflow-x: auto;
  }
  .thumb {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1);
    min-width: 3rem;
    padding: var(--space-1);
    border: 2px solid transparent;
    border-radius: var(--radius-control);
    background: var(--color-card);
    color: var(--color-text);
    font-size: var(--text-xs);
    cursor: pointer;
  }
  .thumb.chosen {
    border-color: var(--color-accent);
  }
  .thumb img {
    width: 4rem;
    height: 3rem;
    object-fit: contain;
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
  .btn:disabled,
  .mini:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .btn.primary {
    background: var(--color-accent);
    color: var(--color-on-accent);
  }
  .btn.danger {
    background: var(--color-danger);
    color: var(--color-on-accent);
  }
</style>
