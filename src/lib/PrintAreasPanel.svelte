<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Extent, type Paper, type PrintArea, type PrintPreview, type PrintRequest, type PrintSaved, type PrintSet } from './api';
  import AreaOverlay from './AreaOverlay.svelte';
  import {
    buildPublishRequest,
    DEFAULT_PAGE,
    includedAreas,
    MAX_AREAS,
    moved,
    NAME_MAX,
    newAreaName,
    newSetName,
    pageName,
    pageOf,
    publishBlocked,
    SCALES,
    withChanges,
    type AreaHost,
    type PageSettings,
  } from './printAreas';
  import { canSavePreview, PAPERS, PREVIEW_FAILED, PRINT_TEXT_MAX, printArea, printExtent, savedLines, type CameraState, type PreviewImage } from './printJob';
  import { formatBytes } from './exportJob';

  let {
    host,
    camera,
    content,
    onshow,
    ondismiss,
  }: {
    host: AreaHost | null;
    /** The map's camera now, for "Add current view". */
    camera: () => CameraState | null;
    /** What the map draws now, as the page needs it, or why there is nothing to print. */
    content: () => Pick<PrintRequest, 'photos' | 'drawings'> | string;
    /** Frames the map on an area. */
    onshow: (e: Extent) => void;
    ondismiss: () => void;
  } = $props();

  let sets = $state.raw<PrintSet[]>([]);
  let setId = $state<number | null>(null);
  let areaId = $state<number | null>(null);
  let drawing = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  /** Bumped when a change is refused, so the controls show the stored values again. */
  let refused = $state(0);
  let confirming = $state<{ kind: 'set' | 'area'; id: number } | null>(null);
  /** The page settings new areas start with: those of the area chosen last. */
  let nextPage = $state<PageSettings>({ ...DEFAULT_PAGE });

  let title = $state('');
  let titleFor = $state<number | null>(null);
  let keyPage = $state(true);
  let keyPaper = $state<Paper>('letter');
  let keyLandscape = $state(true);

  let stage = $state<'edit' | 'preparing' | 'preview' | 'saving' | 'done'>('edit');
  let preview = $state.raw<PrintPreview | null>(null);
  /** The areas the previewed file was made from, to name its pages. */
  let previewAreas = $state.raw<PrintArea[]>([]);
  let previewKey = $state(false);
  let pageIndex = $state(0);
  let pageSvg = $state<{ svg: string; widthPt: number; heightPt: number } | null>(null);
  let seen = $state(new Set<number>());
  let imageUrl = $state<string | null>(null);
  let image = $state<PreviewImage>('loading');
  let saved = $state.raw<PrintSaved | null>(null);

  const set = $derived(sets.find((s) => s.id === setId) ?? null);
  const area = $derived(set?.areas.find((a) => a.id === areaId) ?? null);
  const why = $derived(publishBlocked(set));
  const sheets = $derived(set ? includedAreas(set).length : 0);

  // The title starts as the set's name each time another set is chosen.
  $effect(() => {
    if (set && titleFor !== set.id) {
      title = set.name;
      titleFor = set.id;
    }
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
    sets = await api.listPrintSets();
    if (!sets.some((s) => s.id === setId)) setId = sets[0]?.id ?? null;
    const s = sets.find((x) => x.id === setId);
    if (!s?.areas.some((a) => a.id === areaId)) areaId = null;
  }

  /** Runs one change at a time, then reads the sets again so every frame and row is as stored. */
  async function run(change: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = null;
    try {
      await change();
    } catch (e) {
      error = e instanceof Error ? e.message : `${e}`;
      refused++;
    }
    try {
      await load();
    } catch (e) {
      error ??= `${e}`;
    } finally {
      busy = false;
    }
  }

  onMount(() => void run(async () => {}));

  function choose(a: PrintArea) {
    areaId = a.id;
    nextPage = pageOf(a);
  }

  const newSet = () =>
    run(async () => {
      const s = await api.createPrintSet(newSetName(sets));
      setId = s.id;
      areaId = null;
    });

  const renameSet = (name: string) =>
    run(async () => {
      if (set && name.trim() !== set.name) await api.renamePrintSet(set.id, name);
    });

  function add(extent: Extent) {
    drawing = false;
    return run(async () => {
      let s = set;
      if (!s) {
        s = await api.createPrintSet(newSetName(sets));
        setId = s.id;
      }
      if (s.areas.length >= MAX_AREAS) throw new Error(`A print set can hold at most ${MAX_AREAS} areas.`);
      const a = await api.addPrintArea(s.id, { name: newAreaName(s.areas), extent, ...nextPage, included: true });
      areaId = a.id;
    });
  }

  function addView() {
    const b = printArea(camera());
    if (typeof b === 'string') {
      error = b.replace('Preview the page again', 'Try again');
      return;
    }
    void add(printExtent(b));
  }

  const update = (a: PrintArea, changes: Parameters<typeof withChanges>[1]) =>
    run(async () => {
      const stored = await api.updatePrintArea(a.id, withChanges(a, changes));
      if (stored.id === areaId) nextPage = pageOf(stored);
    });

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

  const remove = (c: { kind: 'set' | 'area'; id: number }) =>
    run(async () => {
      confirming = null;
      if (c.kind === 'set') await api.deletePrintSet(c.id);
      else await api.deletePrintArea(c.id);
    });

  async function publish() {
    if (!set || why || busy) return;
    const c = content();
    if (typeof c === 'string') {
      error = c;
      return;
    }
    error = null;
    drawing = false;
    stage = 'preparing';
    const key = keyPage ? { paper: keyPaper, landscape: keyLandscape } : null;
    const request = buildPublishRequest(set, title, key, c.photos, c.drawings);
    try {
      const p = await api.preparePublish(request);
      preview = p;
      previewAreas = includedAreas(set);
      previewKey = key !== null;
      pageIndex = 0;
      seen = new Set([0]);
      pageSvg = { svg: p.svg, widthPt: p.widthPt, heightPt: p.heightPt };
      stage = 'preview';
    } catch (e) {
      error = `${e}`;
      stage = 'edit';
      await load().catch(() => {});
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
      seen = new Set([...seen, index]);
    } catch (e) {
      error = `${e}`;
    } finally {
      busy = false;
    }
  }

  async function save() {
    if (!preview || !canSavePreview(image) || busy) return;
    error = null;
    busy = true;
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
    } finally {
      busy = false;
    }
  }

  function backToAreas() {
    preview = null;
    pageSvg = null;
    saved = null;
    error = null;
    stage = 'edit';
    void run(async () => {});
  }

  const done = $derived(saved ? savedLines(saved) : null);
  const working = $derived(busy || stage === 'preparing' || stage === 'saving');
</script>

{#if stage === 'edit'}
  <AreaOverlay
    {host}
    areas={set?.areas ?? []}
    selectedId={areaId}
    {drawing}
    busy={working}
    onselect={(id) => {
      const a = set?.areas.find((x) => x.id === id);
      if (a) choose(a);
    }}
    onchange={(a, extent) => update(a, { extent })}
    ondraw={add}
    oncanceldraw={() => (drawing = false)}
  />
{/if}

<div class="panel" class:wide={stage !== 'edit'} role="dialog" aria-label="Print areas">
  {#if stage === 'edit'}
    <div class="row">
      <h2 class="grow">Print areas</h2>
      <button class="btn" onclick={ondismiss}>Close</button>
    </div>
    <p class="muted">
      Print several areas of the map into one PDF, one sheet each, with a key page that shows where they are.
      Each set is separate from your projects and from other sets.
    </p>

    <div class="row">
      <label class="field grow">
        <span>Print set</span>
        <select value={setId} onchange={(e) => (setId = Number(e.currentTarget.value), areaId = null)} disabled={working || sets.length === 0}>
          {#if sets.length === 0}<option value={null}>No sets yet</option>{/if}
          {#each sets as s (s.id)}
            <option value={s.id}>{s.name}</option>
          {/each}
        </select>
      </label>
      <button class="btn" onclick={newSet} disabled={working}>New set</button>
    </div>
    {#key refused}
    {#if set}
      <div class="row">
        <label class="field grow">
          <span>Set name</span>
          <input type="text" maxlength={NAME_MAX} value={set.name} onchange={(e) => renameSet(e.currentTarget.value)} disabled={working} />
        </label>
        <button class="btn" onclick={() => (confirming = { kind: 'set', id: set.id })} disabled={working}>Delete set</button>
      </div>
    {/if}
    {/key}
    {#if confirming?.kind === 'set' && set}
      <div class="confirm" role="alert">
        <p>Delete “{set.name}” and its {set.areas.length} {set.areas.length === 1 ? 'area' : 'areas'}? Photos and drawings are not touched.</p>
        <button class="btn danger" onclick={() => confirming && remove(confirming)} disabled={working}>Delete</button>
        <button class="btn" onclick={() => (confirming = null)}>Keep</button>
      </div>
    {/if}

    <div class="row">
      <button class="btn" class:primary={drawing} aria-pressed={drawing} onclick={() => (drawing = !drawing)} disabled={working}>
        {drawing ? 'Drawing: drag on the map' : 'Draw area'}
      </button>
      <button class="btn" onclick={addView} disabled={working}>Add current view</button>
    </div>
    {#if drawing}
      <p class="muted">Drag a box on the map. Press Esc to stop.</p>
    {/if}

    {#key refused}
    {#if set && set.areas.length > 0}
      <ol class="areas" aria-label="Areas in sheet order">
        {#each set.areas as a, i (a.id)}
          <li class:chosen={a.id === areaId}>
            <input
              type="checkbox"
              checked={a.included}
              aria-label={`Print ${a.name}`}
              onchange={(e) => update(a, { included: e.currentTarget.checked })}
              disabled={working}
            />
            <button class="name" aria-pressed={a.id === areaId} onclick={() => choose(a)}>{i + 1}. {a.name}</button>
            <button class="mini" aria-label={`Move ${a.name} up`} onclick={() => reorder(i, -1)} disabled={working || i === 0}>↑</button>
            <button class="mini" aria-label={`Move ${a.name} down`} onclick={() => reorder(i, 1)} disabled={working || i === set.areas.length - 1}>↓</button>
            <button class="mini" aria-label={`Copy ${a.name}`} onclick={() => duplicate(a)} disabled={working || set.areas.length >= MAX_AREAS}>Copy</button>
            <button class="mini" aria-label={`Delete ${a.name}`} onclick={() => (confirming = { kind: 'area', id: a.id })} disabled={working}>Delete</button>
          </li>
          {#if confirming?.kind === 'area' && confirming.id === a.id}
            <li class="confirm" role="alert">
              <p>Delete “{a.name}”?</p>
              <button class="btn danger" onclick={() => confirming && remove(confirming)} disabled={working}>Delete</button>
              <button class="btn" onclick={() => (confirming = null)}>Keep</button>
            </li>
          {/if}
        {/each}
      </ol>
    {:else if set}
      <p class="muted">No areas yet. Draw one on the map or add the current view.</p>
    {/if}

    {#if area}
      <fieldset class="settings" disabled={working}>
        <legend>{area.name}</legend>
        <label class="field">
          <span>Name</span>
          <input type="text" maxlength={NAME_MAX} value={area.name} onchange={(e) => update(area, { name: e.currentTarget.value })} />
        </label>
        <div class="row">
          <label class="field grow">
            <span>Paper</span>
            <select value={area.paper} onchange={(e) => update(area, { paper: e.currentTarget.value as Paper })}>
              {#each PAPERS as p (p.value)}
                <option value={p.value}>{p.label}</option>
              {/each}
            </select>
          </label>
          <label class="field">
            <span>Orientation</span>
            <select value={area.landscape ? 'landscape' : 'portrait'} onchange={(e) => update(area, { landscape: e.currentTarget.value === 'landscape' })}>
              <option value="landscape">Landscape</option>
              <option value="portrait">Portrait</option>
            </select>
          </label>
        </div>
        <label class="field">
          <span>Scale</span>
          <select value={area.scale ?? 'fit'} onchange={(e) => update(area, { scale: e.currentTarget.value === 'fit' ? null : Number(e.currentTarget.value) })}>
            <option value="fit">Fit to page</option>
            {#each SCALES as s (s.value)}
              <option value={s.value}>{s.label}</option>
            {/each}
          </select>
        </label>
        <p class="muted">
          {area.scale === null
            ? 'The area is fitted to the page. Drag its corners to resize it, or its edges or label to move it.'
            : 'At a fixed scale the frame’s size comes from the paper and the scale. Drag its edges or label to move it.'}
        </p>
        <button class="btn" onclick={() => onshow(area.extent)}>Show on map</button>
      </fieldset>
    {/if}
    {/key}

    {#if set && set.areas.length > 0}
      <fieldset class="settings" disabled={working}>
        <legend>Publish</legend>
        <label class="field">
          <span>Title on every page</span>
          <input type="text" maxlength={PRINT_TEXT_MAX} bind:value={title} />
        </label>
        <label class="opt"><input type="checkbox" bind:checked={keyPage} /> Start with a key page that shows every sheet’s area</label>
        {#if keyPage}
          <div class="row">
            <label class="field grow">
              <span>Key page paper</span>
              <select bind:value={keyPaper}>
                {#each PAPERS as p (p.value)}
                  <option value={p.value}>{p.label}</option>
                {/each}
              </select>
            </label>
            <label class="field">
              <span>Orientation</span>
              <select bind:value={keyLandscape}>
                <option value={true}>Landscape</option>
                <option value={false}>Portrait</option>
              </select>
            </label>
          </div>
        {/if}
        <button class="btn primary" onclick={publish} disabled={working || why !== null}>
          Preview {sheets + (keyPage && sheets > 0 ? 1 : 0)} {sheets + (keyPage && sheets > 0 ? 1 : 0) === 1 ? 'page' : 'pages'}
        </button>
        {#if why}<p class="muted">{why}</p>{/if}
      </fieldset>
    {/if}
  {:else if stage === 'preparing'}
    <p>Making the pages…</p>
  {:else if (stage === 'preview' || stage === 'saving') && preview && pageSvg}
    {#if imageUrl}
      <img
        class="page"
        class:hidden={image === 'failed'}
        src={imageUrl}
        alt={`Preview of ${pageName(pageIndex, previewAreas, previewKey)}`}
        style:aspect-ratio={`${pageSvg.widthPt} / ${pageSvg.heightPt}`}
        onload={() => (image = 'shown')}
        onerror={() => (image = 'failed')}
      />
    {/if}
    <div class="row">
      <button class="btn" onclick={() => showPage(pageIndex - 1)} disabled={working || pageIndex === 0}>Previous</button>
      <p class="grow center" aria-live="polite">
        Page {pageIndex + 1} of {preview.pages}: {pageName(pageIndex, previewAreas, previewKey)}
      </p>
      <button class="btn" onclick={() => showPage(pageIndex + 1)} disabled={working || pageIndex >= preview.pages - 1}>Next</button>
    </div>
    {#if image === 'failed'}
      <p class="error" role="alert">{PREVIEW_FAILED.replace('Change settings', 'Back to areas')}</p>
    {/if}
    <p class="muted">
      You have looked at {seen.size} of {preview.pages} pages. {formatBytes(preview.bytes)} PDF. These pages are drawn
      from the file that will be saved; changing the areas or the map now does not change it.
    </p>
    {#if stage === 'saving'}
      <p>Choose where to save in the window that opened.</p>
    {/if}
    <div class="row">
      <button class="btn primary" onclick={save} disabled={working || !canSavePreview(image)}>Save PDF…</button>
      <button class="btn" onclick={backToAreas} disabled={working}>Back to areas</button>
      <button class="btn" onclick={ondismiss} disabled={working}>Close</button>
    </div>
  {:else if stage === 'done' && done}
    <p>{done.text}</p>
    {#if done.left}
      <p role="alert">{done.left}</p>
    {/if}
    <div class="row">
      <button class="btn" onclick={backToAreas}>Back to areas</button>
      <button class="btn" onclick={ondismiss}>Close</button>
    </div>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</div>

<style>
  .panel {
    position: absolute;
    top: var(--space-card-pad);
    right: var(--space-card-pad);
    bottom: var(--space-card-pad);
    width: 340px;
    max-width: calc(100% - 2 * var(--space-card-pad));
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    z-index: 3;
  }
  .panel.wide {
    left: var(--space-card-pad);
    bottom: auto;
    width: auto;
    max-width: 640px;
    max-height: calc(100% - 2 * var(--space-card-pad));
    margin: 0 auto;
  }
  h2 {
    margin: 0;
    font-size: var(--text-md, 1rem);
  }
  p {
    margin: 0;
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: var(--space-2);
  }
  .grow {
    flex: 1;
    min-width: 0;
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
    align-items: center;
    gap: var(--space-1);
    padding: 2px var(--space-1);
    border-radius: var(--radius-control);
  }
  .areas li.chosen {
    background: var(--color-surface-selected);
  }
  .name {
    flex: 1;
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
