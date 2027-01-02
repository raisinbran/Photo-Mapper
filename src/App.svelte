<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import {
    api,
    type AppInfo,
    type CatalogCounts,
    type Control,
    type CrsConfirmation,
    type DrawingInfo,
    type ExportPreview,
    type ExportReport,
    type ConflictPolicy,
    type ImportProgress,
    type ImportReport,
    type PhotoGroup,
    type Point,
    type PointSource,
    type PrintRequest,
    type PublishRequest,
  } from './lib/api';
  import FilterBar from './lib/FilterBar.svelte';
  import { mapReady, mapStarted, type Readiness } from './lib/readyText';
  import { applyFilters, areaFromCamera, cameras, drawingsForProject, indexGroups, noFilters, pruneGroups, type Filters } from './lib/filters';
  import PhotosScreen from './lib/PhotosScreen.svelte';
  import { SORTS, isSortKey, sortPoints, type SortKey } from './lib/sort';
  import type { PictureTimingOutcome } from './lib/pictureBench';
  import { runRemoval } from './lib/removeJob';
  import { listLoads } from './lib/listLoads';
  import RemoveNote from './lib/RemoveNote.svelte';
  import InterruptedExportNote from './lib/InterruptedExportNote.svelte';
  import { runFilterBench } from './lib/filterBench';
  import { createFlagger } from './lib/flags';
  import { isLocated, listed, withMissing, type Bounds } from './lib/geo';
  import Icon from './lib/Icon.svelte';
  import {
    canOpenExport,
    canRemovePhotos,
    canStartExport,
    canRunExport,
    canBackup,
    canChooseRestore,
    canRelink,
    canStartImport,
    snapshotForExport,
    type ExportSnapshot,
  } from './lib/exportJob';
  import { idleBackup, runBackup } from './lib/backupJob';
  import { chooseRestore, discardRestore, idleRestore, refreshRestore } from './lib/restoreJob';
  import { idleRelink, refreshRoots, relinkRoot } from './lib/relinkJob';
  import ExportPanel from './lib/ExportPanel.svelte';
  import PrintPanel from './lib/PrintPanel.svelte';
  import PrintAreasPanel from './lib/PrintAreasPanel.svelte';
  import { boxStyle, pageLayout } from './lib/publishView';
  import { MAX_HIGHLIGHTS } from './lib/pageItems';
  import { keepSpots } from './lib/highlightSpots';
  import { buildPrintRequest, defaultPrintSettings, imageryChoice, landscapeFor, printArea, printBlocked, type DrawingsState } from './lib/printJob';
  import DrawingsScreen from './lib/DrawingsScreen.svelte';
  import { createPlacementGuards, drawingFrame, holdsMap, layersForDrawings, mapDrawings, zoomableIds, type GeometryCache, type MapDrawing } from './lib/drawings';
  import ImportPanel from './lib/ImportPanel.svelte';
  import { libraryLine, offMapLine } from './lib/importText';
  import MapView from './lib/MapView.svelte';
  import { captureGoogle, needsCapture } from './lib/googleCapture';
  import PhotoPreview from './lib/PhotoPreview.svelte';
  import PhotoViewer from './lib/PhotoViewer.svelte';
  import PointList from './lib/PointList.svelte';
  import Settings from './lib/Settings.svelte';
  import Sidebar, { type Page } from './lib/Sidebar.svelte';
  import HelpScreen from './lib/HelpScreen.svelte';
  import { applyTheme, loadThemeSetting } from './lib/theme';
  import { dateFormats } from './lib/dates.svelte';
  import { applyPhotoSize, loadPhotoSize, PHOTO_SIZE_MAX, PHOTO_SIZE_MIN, PHOTO_SIZE_STEP } from './lib/photoSize';
  import { tooltip, tooltipRight } from './lib/tooltip';
  import {
    NO_KEYS,
    keyedService,
    printableMap,
    readBasemap,
    readKeys,
    readScope,
    shownBasemap,
    usableBasemap,
    basemapGroups,
    permits,
    type Basemap,
    type CustomImagery,
    type KeyedService,
    type MapKeys,
    type OnlineScope,
  } from './lib/online';

  type Scope = 'all' | 'view';

  let screen = $state<'map' | 'settings' | 'drawings' | 'photos' | 'help'>('map');
  let theme = $state(loadThemeSetting());
  let photoSize = $state(applyPhotoSize(loadPhotoSize()));
  let info = $state<AppInfo | null>(null);
  let points = $state.raw<Point[]>([]);
  let source = $state<PointSource>('photos');
  const flagged = new SvelteSet<number>();
  const flagPending = new SvelteSet<number>();
  const flagger = createFlagger(flagged, flagPending, (id, on) => api.setFlag(source, id, on));
  let selectedId = $state<number | null>(null);
  /** The photos of the pin clicked on the map, which narrow the list to them; null for all. */
  let pinIds = $state<number[] | null>(null);
  /** The selected photo is shown large over the map. */
  let viewing = $state(false);
  let bounds = $state<Bounds | null>(null);
  let scope = $state<Scope>(localStorage.getItem('pm.scope') === 'view' ? 'view' : 'all');
  let filters = $state<Filters>({ ...noFilters });
  const savedSort = localStorage.getItem('pm.sort');
  let sort = $state<SortKey>(isSortKey(savedSort) ? savedSort : 'added');
  let groups = $state.raw<PhotoGroup[]>([]);
  let groupNote = $state<string | null>(null);
  let onlineScope = $state<OnlineScope>('off');
  const online = $derived(onlineScope !== 'off');
  /** The saved setting has been read, so "off" is known rather than assumed. */
  let onlineRead = $state(false);
  /** Whether to print the shown map under a page. */
  let printImagery = $state(true);
  let onlineError = $state<string | null>(null);
  /** The person's own imagery source (host and credit only), once known. */
  let custom = $state<CustomImagery | null>(null);
  let customLoaded = $state(false);
  /** Which map services with the person's own key have one saved (never the keys). */
  let mapKeys = $state<MapKeys>(NO_KEYS);
  /** Bumped when a key is saved, so the map reloads a service shown under the old key. */
  let keyVersion = $state(0);
  /** A removed key whose cached tiles could not all be deleted, or null. */
  let keyLeftover = $state<KeyedService | null>(null);
  let keysLoaded = $state(false);
  let keyBusy = $state(false);
  let keyError = $state<string | null>(null);
  let customError = $state<string | null>(null);
  /** A save or removal is running; the form's buttons wait for it. */
  let customBusy = $state(false);
  let showMissing = $state(localStorage.getItem('pm.showMissing') !== 'false');
  let basemap = $state<Basemap>(readBasemap(localStorage.getItem('pm.basemap')));
  /** What the map may load: nothing online until the choice it needs (own source, key) is read. */
  const mapScope = $derived<OnlineScope>(
    (customLoaded || basemap !== 'custom') && (keysLoaded || keyedService(basemap) === null)
      ? onlineScope
      : 'off',
  );
  /** The map shown now, as a page can print it under the photos and drawings. */
  const printMap = $derived(printableMap(shownBasemap(mapScope, usableBasemap(basemap, custom, mapKeys)), custom));
  /** The map shown now: when it was made and first idle (see readyText). */
  let readiness = $state<Readiness>({ readyMs: null, startedMs: null });
  const readyMs = $derived(readiness.readyMs);
  /** The library could not be opened: stays on screen, since nothing else explains the empty map. */
  let openError = $state<string | null>(null);
  /** The last failed action, until it is dismissed or an import or export starts. */
  let error = $state<string | null>(null);
  let mapView = $state<MapView>();
  const turnLock = $derived(mapView?.turnWhyNot() ?? null);
  const pageOnlyTurn = $derived(mapView?.turnsPageOnly() ?? false);
  /** How far the published page is turned over Google's map, in degrees. */
  let pageTurn = $state(0);
  type BenchResult = { frames: number; p50Ms: number; p95Ms: number; maxMs: number };
  let bench = $state<BenchResult | null>(null);
  let benchRunning = $state(false);
  let pictureTiming = $state<PictureTimingOutcome | null>(null);
  let counts = $state<CatalogCounts | null>(null);
  let importing = $state(false);
  let cancelling = $state(false);
  let importProgress = $state<ImportProgress | null>(null);
  let importReport = $state<ImportReport | null>(null);
  const backup = $state(idleBackup());
  const restore = $state(idleRestore());
  const restoreCalls = {
    load: () => api.restoreState(),
    stage: () => api.stageRestore(),
    discard: () => api.discardRestore(),
  };
  const relink = $state(idleRelink());
  const relinkCalls = {
    list: () => api.listRoots(),
    relink: (rootId: number) => api.relinkRoot(rootId),
    // The relink already committed the verified state of this folder's photos; no second check.
    changed: () => loadPoints(),
  };
  let drawings = $state.raw<DrawingInfo[]>([]);
  /** The layers last loaded; `mapLayers` is what the current project filter lets through. */
  let loadedLayers = $state.raw<MapDrawing[]>([]);
  /** The newest drawing reload has not finished: the layers may lack drawings the filter allows. */
  /**
   * The project and tag list: `ready` once the newest read worked (so `groups` is what is saved),
   * `loading` from the moment a read starts until the newest one settles, `stale` after a failure.
   */
  let groupsState = $state<'ready' | 'loading' | 'stale'>('ready');
  let drawingsLoading = $state(false);
  /** The newest drawing list read failed, so the layers are not confirmed for the filter. */
  let drawingsFailed = $state(false);
  /** What Publish may rely on: the drawings, and the projects that decide which of them show. */
  const drawingsState = $derived<DrawingsState>(
    drawingsLoading || groupsState === 'loading' ? 'loading' : drawingsFailed || groupsState === 'stale' ? 'stale' : 'ready',
  );
  let brokenDrawings = $state.raw<number[]>([]);
  let brokenReasons = $state.raw<Record<number, string>>({});
  let droppedFeatures = $state(0);
  let drawingBusy = $state(false);
  let drawingNote = $state<{ text: string; error: boolean } | null>(null);
  let geometryCache: GeometryCache = new Map();
  let exportStage = $state<'confirm' | 'running' | 'review' | 'done' | null>(null);
  let exportPreview = $state<ExportPreview | null>(null);
  let exportProgress = $state<ImportProgress | null>(null);
  let exportReport = $state<ExportReport | null>(null);
  let exportSnapshot = $state<ExportSnapshot>({ items: [], missing: 0 });
  let exportCancelling = $state(false);
  let printOpen = $state(false);
  /** Another page is showing. Publish keeps its work, and comes back as it was left. */
  let publishAway = $state(false);
  /** Publish is what the person is looking at, or would be on the map screen. */
  const publishing = $derived(printOpen && !publishAway);
  /** What the Map page may change that Publish gets back: its view, filters and map. */
  let publishKept: { view: () => void; filters: Filters; basemap: typeof basemap } | null = null;
  // The print window prints the current view, or several saved areas into one file.
  let printMode = $state<'view' | 'areas'>('view');
  /** Why the Publish page's turn buttons are greyed, or null. */
  const turnWhyNot = $derived(
    printMode !== 'view' ? 'Nonfunctional: turn each area instead.' : pageOnlyTurn ? null : turnLock,
  );
  let removing = $state(false);
  let removeNote = $state<{ text: string; error: boolean } | null>(null);
  // True from the moment a removal commits until a newer list load applies its rows: the list may
  // still show photos that are gone, so export and removal stay off. The warning and the reload
  // button appear only if the newest load fails.
  let listBehind = $state(false);
  let reloadProblem = $state<string | null>(null);
  // Kept while the app is open, so the next page starts from the last title and paper.
  let printSettings = $state(defaultPrintSettings());
  /** Whether the person picked the page's orientation; until then each opening follows the view. */
  let printOrientationPicked = $state(false);

  /** Photos without a usable location are listed but cannot be drawn. */
  /** Photos whose original is missing are shown unless the person hides them. */
  const unfiltered = $derived(withMissing(points, showMissing));
  const groupIndex = $derived(indexGroups(groups));
  /** The drawings the project filter lets through (all of them with no project chosen). */
  const projectDrawings = $derived(drawingsForProject(drawings, filters.project, groupIndex));
  /** At once follows the filter, even while the reload for a change is still running. */
  const mapLayers = $derived(layersForDrawings(loadedLayers, projectDrawings));
  const shown = $derived(applyFilters(unfiltered, filters, groupIndex));
  const cameraList = $derived(cameras(points));
  // A camera that left the catalogue can't stay selected: the picker would show blank while filtering.
  $effect(() => {
    if (filters.camera !== '' && !cameraList.includes(filters.camera)) filters.camera = '';
  });
  // A deleted project or tag can't stay in the filters: its picker would show blank while filtering.
  $effect(() => {
    const pruned = pruneGroups(filters, groups);
    if (pruned.filters === filters) return;
    filters = pruned.filters;
    if (pruned.lostProject) groupNote = 'The project you filtered by was deleted, so all projects are shown.';
  });
  const plottable = $derived(shown.filter(isLocated));
  const framed = $derived(unfiltered.filter(isLocated));
  /** Photos the person switched off the page, one by one. Filters are the main way to choose. */
  const offPage = new SvelteSet<number>();
  /** Stars a photo for the page, or takes the star off. A page highlights only a few. */
  function toggleHighlight(id: number) {
    const now = printSettings.items.highlights;
    printSettings.items.highlights = now.includes(id) ? now.filter((x) => x !== id) : now.length < MAX_HIGHLIGHTS ? [...now, id] : now;
    printSettings.items.highlightSpots = keepSpots(printSettings.items.highlightSpots, printSettings.items.highlights);
  }
  /** The photos' names, for the highlights' list. */
  const photoNames = $derived(new Map(plottable.map((p) => [p.id, p.label])));
  const onPage = $derived(publishing ? plottable.filter((p) => !offPage.has(p.id)) : plottable);
  const offCount = $derived(plottable.filter((p) => offPage.has(p.id)).length);
  const hasContent = $derived(framed.length > 0 || mapLayers.length > 0 || holdsMap(drawings));
  // The map is there even when empty, once the photos are read, so that it starts on them.
  const mapMounted = $derived(counts !== null || hasContent);
  // Bounds belong to a mounted map; with nothing to draw there is no map and so no view.
  // Sorting orders the list only: the map draws `shown` as is, and export copies in catalog order.
  const sorted = $derived(source === 'fixtures' ? shown : sortPoints(shown, sort));
  const visible = $derived(listed(sorted, scope, framed.length > 0 ? bounds : null));
  const visibleIds = $derived(visible.map((p) => p.id));
  const selected = $derived(points.find((a) => a.id === selectedId) ?? null);
  const inList = $derived.by(() => {
    if (printOpen || !pinIds) return visible;
    const ids = new Set(pinIds);
    return visible.filter((p) => ids.has(p.id));
  });
  // Putting the pin's photo down, or picking one from elsewhere, brings the whole list back.
  $effect(() => {
    if (pinIds && (selectedId === null || !pinIds.includes(selectedId))) pinIds = null;
  });
  $effect(() => {
    if (!selected || screen !== 'map' || printOpen) viewing = false;
  });
  function stepViewer(delta: number) {
    const at = inList.findIndex((p) => p.id === selectedId);
    const next = inList[(at + delta + inList.length) % inList.length];
    if (next) selectedId = next.id;
  }
  const fixtures = $derived(source === 'fixtures');
  const listName = $derived(fixtures ? 'Fixture points' : 'Photos');
  const offMap = $derived(counts && !fixtures ? offMapLine(counts) : null);
  // The Publish view lays the page over the live map: the size of the map card says where.
  let stageW = $state(0);
  let stageH = $state(0);
  let mapMoving = $state(false);
  /** What is being captured of Google's map for a PDF, or null. */
  let captureNote = $state<string | null>(null);
  /** The narrow window keeps the photos and drawings behind a button. */
  let sideOpen = $state(false);
  /** The side of the pictures in the Publish view's photo list. */
  const PICTURE = { min: 36, max: 112, step: 4 };
  let pictureSize = $state(
    Math.min(PICTURE.max, Math.max(PICTURE.min, Number(localStorage.getItem('pm.publishPicture')) || 56)),
  );
  $effect(() => localStorage.setItem('pm.publishPicture', String(pictureSize)));
  /** Set once the Photos page has been opened; it then stays, so coming back shows it at once. */
  let photosOpened = $state(false);
  $effect(() => {
    if (screen === 'photos') photosOpened = true;
  });
  /** Escape puts down the photo selected on the map. */
  function onescape(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented || screen !== 'map' || publishing) return;
    if (!(e.target as Element).closest?.('input, select, textarea, [role="dialog"]')) selectedId = null;
  }
  let printView = $state<{ idle: () => boolean }>();
  let restoreView: (() => void) | null = null;
  /** The map is still taking the page's size; no page is made from it until it has. */
  let fitting = $state(false);
  const printLayout = $derived(
    publishing && printMode === 'view' ? pageLayout(stageW, stageH, printSettings.paper, printSettings.landscape, printSettings.margin) : null,
  );
  const printWhyNot = $derived(printBlocked(fixtures, hasContent, drawingsState));

  $effect(() => applyTheme(theme));
  $effect(() => localStorage.setItem('pm.scope', scope));
  $effect(() => localStorage.setItem('pm.sort', sort));
  $effect(() => localStorage.setItem('pm.showMissing', String(showMissing)));
  $effect(() => localStorage.setItem('pm.basemap', basemap));
  // A photo hidden by the toggle or a filter can't stay selected: its header and preview would linger.
  $effect(() => {
    if (selectedId !== null && !shown.some((p) => p.id === selectedId)) selectedId = null;
  });

  onMount(async () => {
    // An unreadable optional setting leaves online maps off; it must not stop the library opening.
    api
      .onlineMaps()
      .then((scope) => (onlineScope = readScope(scope)))
      .catch(() => (onlineScope = 'off'))
      .finally(() => (onlineRead = true));
    api
      .customImagery()
      .then((c) => (custom = c))
      .catch(() => (custom = null))
      .finally(() => (customLoaded = true));
    api
      .mapKeys()
      .then((k) => (mapKeys = readKeys(k)))
      .catch(() => (mapKeys = NO_KEYS))
      .finally(() => (keysLoaded = true));
    void refreshRestore(restore, restoreCalls);
    void refreshRoots(relink, relinkCalls);
    void refreshDrawings();
    void refreshGroups();
    try {
      info = await api.appInfo();
      await loadPoints();
    } catch (e) {
      openError = `The library could not be opened: ${e}`;
      return;
    }
    try {
      // Originals may have moved since the last session. The missing count alone can stay the
      // same while different photos go missing, so always reload.
      await api.checkFiles();
      await loadPoints();
      void refreshRoots(relink, relinkCalls);
    } catch (e) {
      error = `Photo files could not be checked: ${e}`;
    }
  });

  // Startup check, import, relink and removal can all reload; only the newest request may apply
  // its answer, and only it decides whether the list has caught up with a removal.
  const loads = listLoads({
    behind: (behind) => (listBehind = behind),
    problem: (problem) => (reloadProblem = problem),
  });
  function loadPoints(): Promise<void> {
    return loads.load(() => api.listPoints(), applyPoints);
  }
  function applyPoints(result: Awaited<ReturnType<typeof api.listPoints>>) {
    if (result.source !== source) {
      // Ids from the old source name different items: drop the selection, the map's last
      // bounds (its map is rebuilt) and any flag write still in flight.
      selectedId = null;
      bounds = null;
      flagger.reset();
      // Photo filters mean nothing to fixture points, whose filter bar is hidden: a tag or name
      // filter left on could hide every point with no way to clear it.
      filters = { ...noFilters };
    }
    flagged.clear();
    for (const p of result.points) if (p.flagged) flagged.add(p.id);
    source = result.source;
    counts = result.counts;
    points = result.points;
    if (selectedId !== null && !points.some((p) => p.id === selectedId)) selectedId = null;
  }

  // Each change reloads the list; only the newest request may apply its answer.
  let groupSeq = 0;
  async function refreshGroups() {
    const seq = ++groupSeq;
    groupsState = 'loading';
    try {
      const list = await api.listGroups();
      if (seq !== groupSeq) return;
      groupNote = null;
      groupsState = 'ready';
      groups = list;
    } catch (e) {
      if (seq === groupSeq) {
        groupsState = 'stale';
        groupNote = `Projects and tags could not be loaded: ${e}`;
      }
    }
  }

  /** Saves one project or tag change, then reloads the list whether or not it worked. */
  async function changeGroups<T>(action: () => Promise<T>): Promise<T> {
    try {
      return await action();
    } finally {
      await refreshGroups();
    }
  }

  // Several quick changes can overlap; only the newest request may apply its answer.
  let drawingSeq = 0;
  async function refreshDrawings() {
    const seq = ++drawingSeq;
    drawingsLoading = true;
    try {
      const list = await api.listDrawings();
      // The project filter decides which drawings are drawn; the Drawings page lists them all.
      const result = await mapDrawings(drawingsForProject(list, filters.project, groupIndex), (id) => api.drawingMapGeometry(id), geometryCache);
      if (seq !== drawingSeq) return;
      geometryCache = result.cache;
      drawings = list;
      droppedFeatures = result.dropped;
      drawingsFailed = false;
      loadedLayers = result.drawings;
      brokenDrawings = result.failed;
      brokenReasons = result.reasons;
    } catch (e) {
      if (seq === drawingSeq) {
        drawingsFailed = true;
        drawingNote = { text: `Drawings could not be loaded: ${e}`, error: true };
      }
    } finally {
      if (seq === drawingSeq) drawingsLoading = false;
    }
  }

  // After a failed read, coming back to the Map or Drawings page tries the reads again.
  $effect(() => {
    if (screen !== 'map' && screen !== 'drawings') return;
    untrack(() => {
      if (groupsState === 'stale') void refreshGroups();
      if (drawingsFailed) void refreshDrawings();
    });
  });

  // Choosing another project, or changing which drawings are in one, changes which are drawn.
  $effect(() => {
    filters.project;
    groupIndex;
    untrack(() => void refreshDrawings());
  });

  /** Runs one drawing change, then reloads; a failure is shown and the list is reloaded anyway. */
  async function changeDrawing(action: () => Promise<unknown>) {
    drawingNote = null;
    try {
      await action();
    } catch (e) {
      drawingNote = { text: `${e}`, error: true };
    }
    await refreshDrawings();
  }

  /** Switches to the map and frames the drawing; nothing happens when it is not drawn. */
  async function zoomToDrawing(id: number) {
    const box = drawingFrame(mapLayers, id);
    if (!box) return;
    screen = 'map';
    await tick();
    mapView?.frameBox(box);
  }

  async function importDrawing() {
    if (drawingBusy || !canStartImport(jobs)) return;
    drawingBusy = true;
    drawingNote = null;
    try {
      const r = await api.importDrawing();
      if (r) {
        drawingNote = {
          text: r.created
            ? 'Drawing added. Place it on the map below.'
            : 'Drawing reloaded from its file.',
          error: false,
        };
        await refreshDrawings();
      }
    } catch (e) {
      drawingNote = { text: `${e}`, error: true };
      // A failed reload can still have marked the stored drawing out of date; show that too.
      await refreshDrawings();
    } finally {
      drawingBusy = false;
    }
  }

  // Control-point save, known-system save and taking a drawing off the map replace the same
  // stored placement, so they run one at a time per drawing. Kept here so it survives leaving
  // the Drawings screen and coming back.
  let placing = $state.raw<number[]>([]);
  const placementGuards = createPlacementGuards((ids) => (placing = ids));

  async function registerDrawing(id: number, controls: Control[], revision: string) {
    return placementGuards.run(id, async () => {
      try {
        const fit = await api.registerDrawing(id, controls, revision);
        await refreshDrawings();
        return fit;
      } catch (e) {
        // A refused save usually means the file was reloaded: show what is stored now.
        await refreshDrawings();
        throw e;
      }
    });
  }

  async function placeWithCrs(id: number, code: string, confirmation: CrsConfirmation, revision: string) {
    return placementGuards.run(id, async () => {
      try {
        const placed = await api.placeDrawingWithCrs(id, code, confirmation, revision);
        await refreshDrawings();
        return placed;
      } catch (e) {
        // A refused placement usually means the file was reloaded: show what is stored now.
        await refreshDrawings();
        throw e;
      }
    });
  }

  async function importPhotos() {
    if (!canStartImport(jobs)) return;
    importing = true;
    cancelling = false;
    importProgress = null;
    importReport = null;
    error = null;
    try {
      const report = await api.importPhotos((p) => (importProgress = p));
      if (report) {
        importReport = report;
        await loadPoints();
        void refreshRoots(relink, relinkCalls);
      }
    } catch (e) {
      error = `Photos could not be imported: ${e}`;
    } finally {
      importing = false;
    }
  }

  const jobs = $derived({
    importing,
    exportStage,
    relinking: relink.busy,
    backingUp: backup.running,
    restoring: restore.busy,
    removing,
    listStale: listBehind,
  });

  /**
   * Removes photos from the library, then reloads the list and the projects and tags. The outcome
   * is kept here, not in the panel, which may leave the page once the list is empty. Whether the
   * list caught up with the removal is decided by the newest list load, not by this reload alone.
   * Export, import and relink stay off until the reload finishes.
   */
  async function removePhotos(ids: number[]): Promise<void> {
    if (!canRemovePhotos(jobs)) return;
    removing = true;
    removeNote = null;
    try {
      const outcome = await runRemoval(ids, {
        remove: (chosen) => api.removePhotos(chosen),
        reload: async () => {
          loads.removed();
          await loadPoints();
          await refreshGroups();
        },
      });
      removeNote = outcome.note;
    } finally {
      removing = false;
    }
  }

  /** Reloads the list again; the newest list load sets or clears the problem, not this call. */
  async function retryReload(): Promise<void> {
    try {
      await loadPoints();
      await refreshGroups();
    } catch {
      // Reported by the list's load state, only if this was still the newest load.
    }
  }

  function openExport(items: Point[]) {
    if (!canOpenExport(jobs) || publishing) return;
    exportSnapshot = snapshotForExport(items);
    exportReport = null;
    exportStage = 'confirm';
  }

  async function openPrint() {
    if (printWhyNot || printOpen || exportStage !== null) return;
    screen = 'map';
    // A finished import banner would overlap the print panel's own messages.
    if (!importing) importReport = null;
    // The page starts in the orientation of the map's view, so the map fills the most paper.
    const camera = mapView?.camera();
    if (!printOrientationPicked && camera) printSettings.landscape = landscapeFor(camera.bounds);
    screen = 'map';
    restoreView = mapView?.keepView() ?? null;
    sideOpen = false;
    fitting = true;
    printOpen = true;
    publishAway = false;
    // The page's box is measured once the view is laid out; then what was on screen goes into it.
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    await frame();
    await frame();
    await tick();
    if (printOpen && camera) mapView?.fitView(camera.bounds, camera.bearing);
    fitting = false;
  }


  /**
   * The page for the map's view now. The area is read from the map's camera, never from the last
   * view it reported, which can be out of date while the camera moves or after the map is replaced.
   * Reading `bounds` makes the live preview follow the map each time it stops.
   */
  function turnPage(step: number | null) {
    if (!pageOnlyTurn) return mapView?.turnBy(step);
    pageTurn = step === null ? 0 : ((pageTurn + step + 540) % 360) - 180;
  }

  function printRequest() {
    void bounds;
    const why = printBlocked(fixtures, hasContent, drawingsState);
    if (why) return why;
    const camera = mapView?.camera() ?? null;
    const area = printArea(camera);
    if (typeof area === 'string') return area;
    const r = buildPrintRequest(printSettings, area, onPage, mapLayers, imageryChoice(printMap, printImagery), pageOnlyTurn ? pageTurn : camera?.bearing);
    return { ...r, items: { ...r.items!, pinSize: photoSize } };
  }

  /** What the map draws now, for publishing a sheet set; each sheet keeps what is inside its area. */
  function printContent() {
    const why = printBlocked(fixtures, hasContent, drawingsState);
    if (why) return why;
    return {
      photos: onPage.map((p) => ({ id: p.id, lon: p.lon, lat: p.lat })),
      drawings: mapLayers.map((d) => ({ id: d.id, display: d.display })),
      imagery: imageryChoice(printMap, printImagery),
    };
  }

  /** Captures Google's map for the pages first, when Google's map is what they print over. */
  async function beforePrint(
    target: { print: PrintRequest } | { publish: PublishRequest },
    draft = false,
    onpicture?: (done: number, total: number) => void,
  ) {
    const choice = 'print' in target ? target.print.imagery : target.publish.imagery;
    if (!needsCapture(choice)) return;
    await captureGoogle(
      {
        viewport: () => [window.innerWidth, window.innerHeight],
        dpr: () => window.devicePixelRatio || 1,
        capturing: (note) => (captureNote = note),
        // Leaving Publish ends the capture at its next picture.
        stopped: () => !publishing,
      },
      target,
      draft,
      onpicture,
    );
  }

  /**
   * Puts an idle Publish view aside for another page, and the map back as it was before Publish.
   * Nothing is thrown away: the panel stays, hidden, with its pages and choices.
   */
  async function leavePublish() {
    if (!publishing || !printView?.idle()) return;
    publishKept = { view: mapView?.keepView() ?? (() => {}), filters, basemap };
    publishAway = true;
    const restore = restoreView;
    restoreView = null;
    await tick();
    restore?.();
  }

  async function returnToPublish() {
    screen = 'map';
    if (!publishAway) return;
    restoreView = mapView?.keepView() ?? null;
    const kept = publishKept;
    publishKept = null;
    if (kept) ({ filters, basemap } = kept);
    publishAway = false;
    // The page's box is measured once the view is laid out again; then its view goes back in it.
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    await tick();
    await frame();
    await frame();
    if (publishing) kept?.view();
  }

  function showPhotos() {
    screen = 'photos';
    void leavePublish();
  }

  /** Switches to the map, selects the photo and flies to it. */
  async function showOnMap(id: number) {
    const photo = points.find((p) => p.id === id);
    if (!photo || !isLocated(photo)) return;
    if (photo.missing) showMissing = true;
    screen = 'map';
    await tick();
    if (!shown.some((p) => p.id === id)) filters = { ...noFilters };
    selectedId = id;
    await tick();
    mapView?.flyTo(id);
  }

  /** Flags or unflags each photo that differs; stops at the first that can't be saved. */
  async function setFlags(ids: number[], on: boolean) {
    try {
      for (const id of ids) if (flagged.has(id) !== on) await flagger.toggle(id);
    } catch (e) {
      error = `The flag could not be saved: ${e}`;
    }
  }

  /** The Map button puts Publish aside, unless it is in the middle of something. */
  function showMap() {
    screen = 'map';
    void leavePublish();
  }

  async function closePrint() {
    printOpen = false;
    publishAway = false;
    publishKept = null;
    printMode = 'view';
    const restore = restoreView;
    restoreView = null;
    await tick();
    restore?.();
  }

  /** Step 1: pick the folder and preview which names already exist there. Nothing is written. */
  async function chooseExportFolder() {
    if (!canStartExport(jobs, exportSnapshot)) return;
    exportStage = 'running';
    exportCancelling = false;
    exportProgress = null;
    exportReport = null;
    exportPreview = null;
    error = null;
    try {
      const preview = await api.exportPreview(exportSnapshot.items.map((i) => i.id));
      exportPreview = preview;
      exportStage = preview ? 'review' : 'confirm';
    } catch (e) {
      error = `The export folder could not be checked: ${e}`;
      exportStage = null;
    }
  }

  /** Step 2: copy into the previewed folder with the chosen conflict policy. */
  async function startExport(policy: ConflictPolicy) {
    if (!canRunExport(jobs, exportSnapshot)) return;
    exportStage = 'running';
    exportCancelling = false;
    exportProgress = null;
    try {
      exportReport = await api.exportPhotos(
        exportSnapshot.items.map((i) => i.id),
        policy,
        (p) => (exportProgress = p),
      );
      exportStage = 'done';
    } catch (e) {
      error = `Photos could not be exported: ${e}`;
      exportStage = null;
    }
  }

  async function cancelExport() {
    exportCancelling = true;
    try {
      await api.cancelExport();
    } catch (e) {
      exportCancelling = false;
      error = `The export could not be cancelled: ${e}`;
    }
  }

  async function cancelImport() {
    cancelling = true;
    await api.cancelImport();
  }

  async function setOnline(on: boolean) {
    onlineError = null;
    try {
      // Turning maps on agrees to every service Settings lists, never only the old street map.
      const scope = on ? 'all' : 'off';
      await api.setOnlineMaps(scope);
      onlineScope = scope;
    } catch (e) {
      onlineError = `The setting could not be saved: ${e}`;
    }
  }

  /**
   * After a failed save or removal, asks native code what is actually saved. "Nothing was changed"
   * is said only when that shows the same source as before; if it cannot be read, or differs, the
   * outcome is reported as unconfirmed rather than guessed.
   */
  async function failureNote(e: unknown, before: string | null): Promise<string> {
    try {
      custom = await api.customImagery();
    } catch {
      return `${e} Whether the change was made could not be confirmed.`;
    }
    return (custom?.id ?? null) === before
      ? `Nothing was changed. ${e}`
      : `${e} The saved source differs from before, so the change may have been made.`;
  }

  async function saveCustom(template: string, credit: string): Promise<boolean> {
    if (customBusy) return false;
    customBusy = true;
    customError = null;
    const before = custom?.id ?? null;
    try {
      custom = await api.setCustomImagery(template, credit);
      basemap = 'custom';
      return true;
    } catch (e) {
      customError = await failureNote(e, before);
      return false;
    } finally {
      customBusy = false;
    }
  }

  async function removeCustom() {
    if (customBusy) return;
    customBusy = true;
    customError = null;
    const before = custom?.id ?? null;
    try {
      custom = await api.removeCustomImagery();
      if (basemap === 'custom') basemap = readBasemap(null);
    } catch (e) {
      customError = await failureNote(e, before);
    } finally {
      customBusy = false;
    }
  }

  /** Saves the person's key for Esri or MapTiler, then shows that map. */
  async function saveKey(service: KeyedService, key: string): Promise<boolean> {
    if (keyBusy) return false;
    keyBusy = true;
    keyError = null;
    // A new key ends any retry offered for an earlier removal.
    keyLeftover = null;
    try {
      mapKeys = readKeys(await api.setMapKey(service, key));
      keyVersion++;
      basemap = service;
      return true;
    } catch (e) {
      keyError = await keyFailure(e);
      return false;
    } finally {
      keyBusy = false;
    }
  }

  async function removeKey(service: KeyedService) {
    if (keyBusy) return;
    keyBusy = true;
    keyError = null;
    keyLeftover = null;
    try {
      mapKeys = readKeys(await api.removeMapKey(service));
      if (basemap === service) basemap = readBasemap(null);
    } catch (e) {
      keyError = await keyFailure(e);
      // The key is gone but some of its cached tiles are not: offer to delete them again.
      if (!mapKeys[service]) {
        keyLeftover = service;
        if (basemap === service) basemap = readBasemap(null);
      }
    } finally {
      keyBusy = false;
    }
  }

  /** Deletes the tiles a key removal left behind. Native code refuses while a key is saved. */
  async function clearLeftover(service: KeyedService) {
    if (keyBusy) return;
    keyBusy = true;
    keyError = null;
    try {
      mapKeys = readKeys(await api.clearMapKeyTiles(service));
      keyLeftover = null;
    } catch (e) {
      keyError = await keyFailure(e);
      if (mapKeys[service]) keyLeftover = null;
    } finally {
      keyBusy = false;
    }
  }

  /** After a failed save or removal, reads back which keys are saved rather than guessing. */
  async function keyFailure(e: unknown): Promise<string> {
    try {
      mapKeys = readKeys(await api.mapKeys());
      return `${e}`;
    } catch {
      return `${e} Whether the change was made could not be confirmed.`;
    }
  }

  async function toggleFlag(id: number) {
    try {
      await flagger.toggle(id);
    } catch (e) {
      error = `The flag could not be saved: ${e}`;
    }
  }

  /** A menu pick during a speed test: the finished test then leaves the person where they went. */
  let leftTest = false;
  function pickPage(page: Page) {
    leftTest = benchRunning;
    if (page === 'map') showMap();
    else if (page === 'photos') showPhotos();
    else if (page === 'publish') {
      if (printOpen) void returnToPublish();
      else void openPrint();
    } else {
      // Every other page puts Publish aside rather than ending it.
      screen = page;
      void leavePublish();
      if (page === 'settings') void refreshRoots(relink, relinkCalls);
    }
  }

  /** The result lives here, not in Help, because the test shows the map and so unmounts Help. */
  async function runBench(returnTo: 'map' | 'help'): Promise<BenchResult | null> {
    if (benchRunning || !mapView) return null;
    benchRunning = true;
    leftTest = false;
    try {
      screen = 'map';
      await tick();
      bench = await mapView.runBench();
      return bench;
    } finally {
      benchRunning = false;
      if (screen === 'map' && !leftTest) screen = returnTo;
    }
  }

  /**
   * Times the map pictures around the map's current view. Comes back to Help afterwards only
   * if the map is still showing and the person did not stop the test by using the map.
   */
  async function timePictures() {
    if (benchRunning || !mapView) return;
    benchRunning = true;
    leftTest = false;
    let outcome: PictureTimingOutcome | null = null;
    try {
      screen = 'map';
      await tick();
      outcome = await mapView.timePictures();
    } catch (e) {
      outcome = { ok: false, reason: `The test failed: ${e}`, byPerson: false };
    } finally {
      pictureTiming = outcome;
      benchRunning = false;
      if (screen === 'map' && !leftTest && !(outcome && !outcome.ok && outcome.byPerson)) screen = 'help';
    }
  }

  /**
   * Times the filter path in bench runs: a date bound that hides every photo, then clearing it,
   * repeated. Each sample starts from a confirmed settled map, offline, and counts only if the map
   * settles again and the photo counts come out right. The first number (filter to updated list and
   * counts) is the one the plan's filter target is about; the second (filter to map settled) also
   * includes the map redraw.
   */
  function benchFilters() {
    const want = (step: 'hide' | 'restore') => (step === 'hide' ? 0 : unfiltered.length);
    return runFilterBench({
      now: () => performance.now(),
      baseline: async () => !!mapView && (await mapView.settled()),
      mapSettledAfterChange: () => mapView?.whenIdle() ?? Promise.resolve(false),
      change: (step) => {
        filters = step === 'hide' ? { ...noFilters, from: '9999-12-31' } : { ...noFilters };
      },
      uiUpdated: async () => {
        await tick();
        await new Promise((r) => requestAnimationFrame(() => r(null)));
      },
      countsOk: (step) => shown.length === want(step) && plottable.length === want(step),
      isolated: () => !online,
    });
  }

  async function onready(ms: number, rendered: number, startedMs: number) {
    readiness = mapReady(readiness, ms, startedMs);
    if (!info?.bench) return;
    // Bench runs: let the first idle settle, then report to the native side's stdout.
    await new Promise((r) => setTimeout(r, 1000));
    const result = await runBench('map');
    if (!result) return;
    const f = await benchFilters();
    const webgl2 = document.createElement('canvas').getContext('webgl2') !== null;
    await api.reportMetrics({ readyMs: ms, webgl2, rendered, points: points.length, ...result, filterUiP50Ms: f.uiP50Ms, filterIdleP50Ms: f.idleP50Ms, filterSamples: f.total, filterValid: f.valid, sentMs: performance.now() });
  }
</script>

{#snippet jobPanels()}
        <ImportPanel
          running={importing}
          progress={importProgress}
          {cancelling}
          report={importReport}
          oncancel={cancelImport}
          ondismiss={() => (importReport = null)}
        />
        {#if exportStage}
          <ExportPanel
            snapshot={exportSnapshot}
            stage={exportStage}
            progress={exportProgress}
            cancelling={exportCancelling}
            report={exportReport}
            preview={exportPreview}
            onchoose={chooseExportFolder}
            onstart={startExport}
            oncancel={cancelExport}
            ondismiss={() => (exportStage = null)}
          />
        {/if}
{/snippet}
{#snippet mapPicker()}
  {#if onlineScope === 'off'}
    <span class="pub-map-off" use:tooltip={'Off: turn on online maps in Settings.'}>
      <select class="pub-map" aria-label="Map under the page" disabled><option>Online maps are off</option></select>
    </span>
  {:else}
    <select class="pub-map" aria-label="Map under the page" value={shownBasemap(mapScope, usableBasemap(basemap, custom, mapKeys))} onchange={(e) => (basemap = e.currentTarget.value as Basemap)}>
      {#each basemapGroups(custom, mapKeys) as group, i (group[0].id)}
        {#if i}<hr />{/if}
        {#each group as b (b.id)}
          {@const allowed = permits(mapScope, b.id)}
          <option value={b.id} disabled={!allowed || b.needs !== null} data-tip={b.needs ?? (allowed ? null : 'Off: allow it in Settings.')}>{allowed || b.needs ? b.label : `${b.label} (allow in Settings)`}</option>
        {/each}
      {/each}
    </select>
  {/if}
{/snippet}
<!-- Each tooltip sits on a wrapper, so a greyed-out button can still say why. -->
{#snippet publishTools()}
  <span use:tooltip={'Zoom out'}><button type="button" aria-label="Zoom out" onclick={() => mapView?.zoomBy(-1)}>−</button></span>
  <span use:tooltip={'Zoom in'}><button type="button" aria-label="Zoom in" onclick={() => mapView?.zoomBy(1)}>+</button></span>
  <span use:tooltip={'Show every photo on the page'}><button type="button" onclick={() => mapView?.fitPoints()} disabled={plottable.length === 0}>Fit all photos</button></span>
  <span use:tooltip={turnWhyNot ?? 'Turn left 15°'}><button type="button" aria-label="Turn the page left" disabled={turnWhyNot !== null} onclick={() => turnPage(-15)}><Icon name="turnLeft" size={20} /></button></span>
  <span use:tooltip={turnWhyNot ?? 'Turn right 15°'}><button type="button" aria-label="Turn the page right" disabled={turnWhyNot !== null} onclick={() => turnPage(15)}><Icon name="turnRight" size={20} /></button></span>
  <span use:tooltip={turnWhyNot ?? 'Turn back to north up'}><button type="button" disabled={turnWhyNot !== null} onclick={() => turnPage(null)}>North up</button></span>
{/snippet}
{#snippet sideButton()}
  <button type="button" class="side-button" aria-expanded={sideOpen} aria-controls="list-card" onclick={() => (sideOpen = !sideOpen)}>
    Photos and drawings ({onPage.length})
  </button>
{/snippet}

<svelte:window onkeydown={onescape} />

<!-- The Publish view shows this with its progress bar; elsewhere it still has to be seen. -->
{#if captureNote && !(publishing && screen === 'map')}
  <p class="capture-note" role="status">{captureNote}</p>
{/if}
<div class="shell" class:publishing={publishing && screen === 'map'}>
  <Sidebar
    current={screen === 'map' && publishing ? 'publish' : screen}
    publishWhyNot={printWhyNot}
    publishDisabled={printWhyNot !== null || exportStage !== null}
    publishing={publishing && screen === 'map'}
    onpick={pickPage}
  />

  <main class="workspace">
    <div class="map-screen" class:hidden={screen !== 'map'} class:publishing class:side-open={sideOpen}>
      <section class="card map-card" aria-label="Map" bind:clientWidth={stageW} bind:clientHeight={stageH}>
        {#if printLayout}
          <div class="sheet" style={boxStyle(printLayout.sheet)} style:font-size={`${printLayout.sheet.height / 40}px`} aria-hidden="true">
            <div style:padding={`${printLayout.map.left - printLayout.sheet.left}px`}>
              <strong>{printSettings.title}</strong><br />{printSettings.subtitle}
            </div>
          </div>
        {/if}
        {#if viewing && selected}
          <PhotoViewer
            photo={selected}
            onstep={stepViewer}
            onshow={(id) => {
              viewing = false;
              mapView?.flyTo(id);
            }}
            onclose={() => (viewing = false)}
          />
        {/if}
        <div
          class="map-holder"
          style={printLayout ? boxStyle(printLayout.map) : ''}
        >
        {#if mapMounted}
          {#key source}
            <MapView
              bind:this={mapView}
              points={onPage}
              frame={framed}
              scope={mapScope}
              basemap={usableBasemap(basemap, custom, mapKeys)}
              onbasemap={(b) => (basemap = b)}
              {custom}
              keys={mapKeys}
              {keyVersion}
              drawings={mapLayers}
              label={`Map of ${listName.toLowerCase()}`}
            {selectedId}
              onselect={(id) => (selectedId = id)}
              onpin={(ids, lead) => {
                selectedId = lead;
                // The Publish list is the page's own; a pin does not narrow it, then or afterwards.
                pinIds = printOpen ? null : ids;
              }}
              onbaremap={() => {
                // A click on bare ground puts the picked photo down, so no pin stays blue.
                pinIds = null;
                selectedId = null;
              }}
              onbounds={(b) => {
                bounds = b;
                mapMoving = false;
              }}
              onmoving={() => (mapMoving = true)}
              {onready}
              onstart={(ms) => (readiness = mapStarted(ms))}
              pinScale={photoSize}
              active={screen === 'map'}
              turnable={!publishing || printMode === 'view'}
            />
          {/key}
        {/if}
        </div>
        {#if !publishing}
          <label class="photo-size" use:tooltip={framed.length === 0 ? 'Empty: add photos with a location first.' : ''}>
            Pin size
            <input
              type="range"
              min={PHOTO_SIZE_MIN}
              max={PHOTO_SIZE_MAX}
              step={PHOTO_SIZE_STEP}
              value={photoSize}
              aria-valuetext="{Math.round(photoSize * 100)}%"
              disabled={framed.length === 0}
              oninput={(e) => (photoSize = applyPhotoSize(Number(e.currentTarget.value)))}
            />
          </label>
        {/if}
        {#if onlineRead && !online && mapMounted && !publishing}
          <div class="offline-note">
            <span>Online map is off</span>
            <button onclick={() => (screen = 'settings')}>Turn on in Settings</button>
          </div>
        {/if}
        {#if info && !hasContent && !openError && !error}
          <p class="empty map-empty">
            {#if counts && counts.total > 0 && points.some(isLocated)}
              The photos with a location all have a missing original, and those are hidden.
            {:else if counts && counts.total > 0}
              None of your photos has a location.
            {:else}
              No photos yet. Add them on the Photos page.
            {/if}
          </p>
        {/if}
        {#if screen !== 'photos'}{@render jobPanels()}{/if}
        {#if screen !== 'photos' && (openError || error)}
          <div class="error" role="alert">
            <span>{openError ?? error}</span>
            {#if !openError}
              <button onclick={() => (error = null)}>Dismiss</button>
            {/if}
          </div>
        {/if}
      </section>

        {#if printOpen && !fitting}
          <div class="publish-keep" class:away={publishAway}>
          {#if printMode === 'view'}
            <PrintPanel
              bind:this={printView}
              paused={publishAway}
              bind:settings={printSettings}
              bind:orientationPicked={printOrientationPicked}
              map={printMap}
              bind:imagery={printImagery}
              request={printRequest}
              pinSize={photoSize}
              onpinsize={(v) => (photoSize = applyPhotoSize(v))}
              names={photoNames}
              before={(r, draft, onpicture) => beforePrint({ print: r }, draft, onpicture)}
              {captureNote}
              onareas={() => {
                // Sheet areas are drawn north up.
                mapView?.areaHost()?.makeLevel();
                printMode = 'areas';
              }}
              ondismiss={closePrint}
              layout={printLayout}
              moving={mapMoving}
              picker={mapPicker}
              tools={publishTools}
              extra={sideButton}
            />
          {:else}
            <PrintAreasPanel
              bind:this={printView}
              paused={publishAway}
              host={mapView?.areaHost() ?? null}
              camera={() => mapView?.camera() ?? null}
              content={printContent}
              map={printMap}
              bind:imagery={printImagery}
              bind:items={printSettings.items}
              pinSize={photoSize}
              onpinsize={(v) => (photoSize = applyPhotoSize(v))}
              names={photoNames}
              projects={groups.filter((g) => g.kind === 'project')}
              {filters}
              {basemap}
              onrestore={(f, b) => {
                filters = pruneGroups(f, groups).filters;
                if (b && permits(mapScope, b as Basemap)) basemap = b as Basemap;
              }}
              before={(r, onpicture) => beforePrint({ publish: r }, false, onpicture)}
              {captureNote}
              onsingle={() => (printMode = 'view')}
              picker={mapPicker}
              tools={publishTools}
              extra={sideButton}
              onshow={(e) => mapView?.frameBox([[e.west, e.south], [e.east, e.north]])}
              ondismiss={closePrint}
            />
          {/if}
          </div>
        {/if}
      <section class="card list-card" id="list-card" aria-labelledby="list-title">
        <header class="list-head">
          <div class="title-row">
            <h1 id="list-title">{listName}</h1>
            {#if offMap && counts}
              <!-- A warning sign, so it takes no rows of the list's column. -->
              <button type="button" class="off-map" aria-label={offMap} use:tooltip={offMap}>
                <Icon name="warning" /> {counts.total - counts.located + counts.missing}
              </button>
            {/if}
          </div>
          {#if fixtures}
            <p class="hint">Synthetic test data, not imported photos.</p>
          {/if}
          {#if !fixtures && counts && counts.missing > 0}
            <label class="toggle">
              <input type="checkbox" role="switch" bind:checked={showMissing} />
              Show photos whose original is missing
            </label>
          {/if}
          {#if !fixtures && points.length > 0}
            <FilterBar
              bind:filters
              dateFormat={printOpen ? dateFormats.publish : dateFormats.library}
              cameras={cameraList}
              matched={shown.length}
              total={unfiltered.length}
              {groups}
              takearea={framed.length > 0 ? () => areaFromCamera(mapView?.camera() ?? null) : undefined}
              onshowarea={(a) => mapView?.frameBox([[a.west, a.south], [a.east, a.north]])}
            />
          {/if}
          {#if groupNote}
            <p class="hint" role="status">{groupNote}</p>
          {/if}
          {#if drawingsFailed}
            <p class="hint" role="status">
              The drawings could not be reloaded, so the drawings on the map may be out of date. Switch to another page and back to try again.
            </p>
          {/if}
          <div class="list-tools">
            <div class="segmented" role="group" aria-label="List scope">
              <button aria-pressed={!pinIds && scope === 'all'} onclick={() => { pinIds = null; scope = 'all'; }}>All</button>
              <button aria-pressed={!pinIds && scope === 'view'} onclick={() => { pinIds = null; scope = 'view'; }}>In current view</button>
              <!-- Always there, greyed until a pin is picked, so nothing moves. -->
              <span class="seg-wrap" use:tooltip={pinIds ? 'Only the photos at the picked pin' : 'Unavailable: pick a pin on the map first.'}>
                <!-- Greyed but focusable (aria-disabled), so its reason can be reached by keyboard. -->
                <button aria-pressed={pinIds !== null} aria-disabled={pinIds === null}>This pin</button>
              </span>
            </div>
            {#if !fixtures && points.length > 1}
              <label class="sort">
                Sort
                <select bind:value={sort}>
                  {#each Object.entries(SORTS) as [key, text] (key)}
                    <option value={key}>{text}</option>
                  {/each}
                </select>
              </label>
            {/if}
          </div>
          <div class="count-row">
            <p class="hint count">{inList.length} of {points.length} shown</p>
          </div>
          {#if publishing && plottable.length > 0}
            <div class="page-tools">
              <button disabled={offCount === 0} onclick={() => offPage.clear()}>Select all</button>
              <button disabled={offCount === plottable.length} onclick={() => plottable.forEach((p) => offPage.add(p.id))}
                >Deselect all</button
              >
              {#if offCount > 0}<span class="hint">{offCount} switched off.</span>{/if}
            </div>
            {#if !fixtures}
              <label class="picture-size">
                Thumbnail size
                <input type="range" min={PICTURE.min} max={PICTURE.max} step={PICTURE.step} bind:value={pictureSize} />
              </label>
            {/if}
          {/if}
        </header>
        <!-- Outside the header, which scrolls: the selected photo is whole on screen in a small window. -->
        {#if !publishing && selected}
          <div class="chosen">
            {#if !fixtures}
              <button class="enlarge" data-keep-viewer aria-label="View {selected.label} larger" aria-pressed={viewing} use:tooltip={viewing ? 'Close large view' : 'View larger'} onclick={() => (viewing = !viewing)}>
                <PhotoPreview id={selected.id} rev={selected.rev} label={selected.label} />
              </button>
            {/if}
            <div class="selection" aria-live="polite">
              <span class="sel-label">{selected.label}</span>
              <button
                class="flag-btn"
                aria-pressed={flagged.has(selected.id)}
                disabled={flagPending.has(selected.id)}
                use:tooltip={'Mark this photo for later'}
                onclick={() => selected && toggleFlag(selected.id)}
              >
                <Icon name="flag" />
                {flagged.has(selected.id) ? 'Flagged' : 'Flag'}
              </button>
            </div>
          </div>
        {/if}
        <!-- Outside the header, which scrolls and gives up height to the list: the note keeps its whole height. -->
        <InterruptedExportNote found={info?.interruptedExport ?? null} />
        {#if inList.length > 0}
          <PointList
            items={inList}
            {flagged}
            {selectedId}
            onselect={(id) => (selectedId = id)}
            onactivate={(id) => {
              // On a single page the map is the page: flying to a photo would change what is printed.
              if (!publishing || printMode === 'areas') mapView?.flyTo(id);
            }}
            label={listName}
            pictures={!fixtures}
            pictureSize={publishing ? pictureSize : undefined}
            off={publishing ? offPage : undefined}
            ontoggle={publishing ? (id) => (offPage.has(id) ? offPage.delete(id) : offPage.add(id)) : undefined}
            highlighted={publishing ? new Set(printSettings.items.highlights) : undefined}
            onhighlight={publishing ? toggleHighlight : undefined}
            highlightOff={printSettings.items.highlightStyle === 'off' ? 'Off: choose Large pins or Cards under Highlighted photos first.' : ''}
          />
        {:else}
          <p class="empty">
            {#if unfiltered.length > 0 && shown.length === 0}
              No {listName.toLowerCase()} match the filters.
            {:else if scope === 'view' && shown.length > 0 && framed.length === 0}
              None of these {listName.toLowerCase()} has a location.
            {:else}
              No {listName.toLowerCase()} {scope === 'view' ? 'in this view' : 'yet'}.
            {/if}
          </p>
        {/if}
        {#if publishing && projectDrawings.length > 0}
          <fieldset class="pub-drawings">
            <legend>Drawings</legend>
            {#each projectDrawings as d (d.id)}
              <label class="toggle">
                <input type="checkbox" role="switch" checked={d.visible} onchange={(e) => changeDrawing(() => api.setDrawingVisible(d.id, e.currentTarget.checked))} />
                {d.relPath.split('/').pop()}
              </label>
            {/each}
          </fieldset>
        {/if}
      </section>
    </div>

    {#if screen === 'drawings'}
      <DrawingsScreen
        {drawings}
        projects={groups.filter((g) => g.kind === 'project')}
        onproject={async (projectId, drawingId, member) => {
          drawingNote = null;
          try {
            await changeGroups(() => api.setProjectDrawings(projectId, [drawingId], member));
            // Saved, but the reload failed: the boxes show the older state, so say so.
            if (groupsState === 'stale') {
              drawingNote = { text: `The change was saved, but the list of projects could not be reloaded, so the boxes may be out of date. ${groupNote ?? ''}`, error: true };
            }
          } catch (e) {
            drawingNote = { text: `The project was not changed: ${e}`, error: true };
          }
        }}
        broken={brokenDrawings}
        reasons={brokenReasons}
        dropped={droppedFeatures}
        busy={drawingBusy || !canStartImport(jobs)}
        note={drawingNote}
        onimport={importDrawing}
        onvisible={(id, on) => changeDrawing(() => api.setDrawingVisible(id, on))}
        onopacity={(id, v) => changeDrawing(() => api.setDrawingOpacity(id, v))}
        onlayer={(id, name, on) => changeDrawing(() => api.setDrawingLayerVisible(id, name, on))}
        onpreview={(controls) => api.previewRegistration(controls)}
        onunit={(id, unit, revision) =>
          placementGuards.run(id, () => changeDrawing(() => api.setDrawingUnit(id, unit, revision)))}
        onregister={registerDrawing}
        crs={{ list: api.listKnownCrs, suggest: api.suggestKnownCrs, fromPhotos: api.suggestCrsForDrawing, place: placeWithCrs }}
        {placing}
        drawn={zoomableIds(mapLayers)}
        onzoom={zoomToDrawing}
        onclear={(id) =>
          placementGuards.run(id, () => changeDrawing(() => api.clearDrawingRegistration(id)))}
        onremove={(id) => changeDrawing(() => api.removeDrawing(id))}
      />
    {/if}

    {#if photosOpened || screen === 'photos'}
      <div class="photos-screen" class:hidden={screen !== 'photos'}>
        <PhotosScreen
          active={screen === 'photos'}
          {points}
          {groups}
          {flagged}
          bind:filters
          bind:sort
          cameras={cameraList}
          {fixtures}
          canImport={canStartImport(jobs)}
          canExport={canOpenExport(jobs) && !publishing}
          canRemove={canRemovePhotos(jobs)}
          onimport={importPhotos}
          onexport={openExport}
          onremove={removePhotos}
          onflag={setFlags}
          onshow={showOnMap}
          onmember={(kind, id, ids, member) => changeGroups(() => api.setGroupMembers(kind, id, ids, member))}
          oncreate={(kind, name) => changeGroups(() => api.createGroup(kind, name))}
          onrename={(kind, id, name) => changeGroups(() => api.renameGroup(kind, id, name))}
          ondelete={(kind, id) => changeGroups(() => api.deleteGroup(kind, id))}
        >
          {#snippet notes()}
            {#if groupNote}<p class="hint" role="status">{groupNote}</p>{/if}
            <RemoveNote note={removeNote} problem={reloadProblem} onretry={retryReload} ondismiss={() => (removeNote = null)} />
          {/snippet}
        </PhotosScreen>
        {#if screen === 'photos'}{@render jobPanels()}{/if}
        {#if screen === 'photos' && (openError || error)}
          <div class="error" role="alert">
            <span>{openError ?? error}</span>
            {#if !openError}
              <button onclick={() => (error = null)}>Dismiss</button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}

    {#if screen === 'settings'}
      <Settings
        bind:theme
        {info}
        {online}
        streetOnly={onlineScope === 'street'}
        onsetonline={setOnline}
        {onlineError}
        {custom}
        {customError}
        {customBusy}
        onsavecustom={saveCustom}
        onremovecustom={removeCustom}
        keys={mapKeys}
        {keyError}
        {keyLeftover}
        {keyBusy}
        onsavekey={saveKey}
        onremovekey={removeKey}
        onclearleftover={clearLeftover}
        onclearcache={() => api.clearTileCache()}
        {backup}
        {restore}
        {relink}
        canrelink={canRelink(jobs)}
        onrelink={(id) => relinkRoot(relink, id, relinkCalls, () => !canRelink(jobs))}
        onchooserestore={() => canChooseRestore(jobs) && chooseRestore(restore, restoreCalls)}
        ondiscardrestore={() => discardRestore(restore, restoreCalls)}
        canbackup={canBackup(jobs)}
        canchooserestore={canChooseRestore(jobs)}
        onbackup={() => canBackup(jobs) && runBackup(backup, () => api.backupLibrary())}
        contents={fixtures
          ? `${points.length} synthetic fixture points. Nothing imported yet.`
          : libraryLine(counts ?? { total: 0, located: 0, absent: 0, invalid: 0, missing: 0 })}
      />
    {/if}

    {#if screen === 'help'}
      <HelpScreen
        {info}
        {readyMs}
        readyStartMs={readiness.startedMs}
        {bench}
        {benchRunning}
        onrunbench={() => runBench('help')}
        {pictureTiming}
        ontimepictures={timePictures}
      />
    {/if}
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    height: 100%;
    background: var(--color-page);
  }
  .workspace {
    min-width: 0;
    min-height: 0;
    position: relative;
  }
  .map-screen {
    display: grid;
    grid-template-columns: 1fr var(--list-width);
    gap: var(--space-card-gap);
    padding: var(--space-card-gap);
    height: 100%;
  }
  /* The live map fills its card, or in the Publish view the page's map box. */
  .map-holder {
    position: absolute;
    inset: 0;
    /* The pins carry their own stacking order; it stays within the map, under Publish's page. */
    isolation: isolate;
  }
  .capture-note {
    position: fixed;
    /* Above the buttons under the Publish page. */
    bottom: calc(var(--control-height) + var(--space-card-gap) * 3 + var(--space-2));
    left: 50%;
    transform: translateX(-50%);
    z-index: 4;
    margin: 0;
    max-width: 80%;
    padding: var(--space-1) var(--space-2);
    background: var(--color-card);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    font-size: var(--text-xs);
    pointer-events: none;
  }
  /* The panels place themselves on the map screen's grid. */
  .publish-keep {
    display: contents;
  }
  .publish-keep.away {
    display: none;
  }
  .publishing .map-card {
    grid-area: stage;
    background: var(--color-card-inset);
  }
  .publishing .list-card {
    grid-area: side;
  }
  .sheet {
    position: absolute;
    box-sizing: border-box;
    background: var(--color-paper);
    color: var(--color-paper-text);
    box-shadow: var(--shadow-overlay);
    overflow: hidden;
    line-height: 1.2;
  }
  /* The app's own map controls and credit would sit on the page; it carries its own credit. */
  .publishing .map-holder :global(.map-controls),
  .publishing .map-holder :global(.basemap),
  .publishing .map-holder :global(.credit p:not([role='status'])) {
    display: none;
  }
  .publishing .map-holder :global(.credit:not(:has([role='status']))) {
    display: none;
  }
  .publishing .map-card > .error {
    z-index: 3;
  }
  .side-button {
    display: none;
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    white-space: nowrap;
    cursor: pointer;
  }
  .pub-map-off {
    display: flex;
    min-width: 0;
  }
  .pub-map-off select {
    width: 100%;
    opacity: 0.6;
  }
  .pub-map {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background-color: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-sm);
  }
  .pub-drawings {
    flex: none;
    max-height: 30%;
    overflow: auto;
    margin: 0 calc(-1 * var(--focus-room)) calc(-1 * var(--focus-room));
    padding: var(--space-2) var(--focus-room) var(--focus-room);
    border: none;
    border-top: 1px solid var(--color-border);
  }
  .pub-drawings legend {
    font-weight: 600;
    font-size: var(--text-sm);
  }
  /* A narrow window gives the page the room: icons alone at the left, and the photos on a button. */
  @media (max-width: 1099px) {
    .map-screen.publishing {
      grid-template-columns: 220px minmax(0, 1fr);
      grid-template-areas:
        'top top'
        'settings stage';
    }
    .publishing .side-button {
      display: block;
    }
    .publishing .list-card {
      display: none;
    }
    .publishing.side-open .list-card {
      display: flex;
      grid-area: stage;
      justify-self: end;
      width: var(--list-width);
      position: relative;
      z-index: 5;
      box-shadow: var(--shadow-overlay);
    }
  }
  .photos-screen {
    position: relative;
    height: 100%;
  }
  .map-screen.hidden,
  .photos-screen.hidden {
    visibility: hidden;
    position: absolute;
    inset: 0;
  }
  .page-tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .page-tools button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-control);
    cursor: pointer;
  }
  .page-tools button:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .picture-size {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .picture-size input {
    flex: 1;
    min-width: 0;
  }
  .card {
    background: var(--color-card);
    border-radius: var(--radius);
    min-height: 0;
  }
  .map-card {
    position: relative;
    overflow: hidden;
  }
  .enlarge {
    display: block;
    width: 100%;
    flex-shrink: 0;
    padding: 0;
    border: none;
    background: none;
    cursor: zoom-in;
  }
  .photo-size {
    position: absolute;
    left: var(--space-2);
    /* Above the strip where Google's logo sits; the logo moves left on a narrower map. */
    bottom: 2.75rem;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-card);
    color: var(--color-text);
    font-size: var(--text-xs);
  }
  .photo-size input {
    width: 7rem;
  }
  .error {
    position: absolute;
    left: 50%;
    bottom: var(--space-card-pad);
    transform: translateX(-50%);
    max-width: 640px;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    color: var(--color-danger);
  }
  .error span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .error button {
    flex: none;
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    cursor: pointer;
  }
  .offline-note {
    position: absolute;
    top: var(--space-2);
    right: var(--space-2);
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: var(--space-2);
    max-width: calc(100% - 4rem);
    padding: var(--space-1) var(--space-1) var(--space-1) var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    font-size: var(--text-sm);
  }
  .offline-note button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    cursor: pointer;
  }
  .map-empty {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: max-content;
    max-width: 80%;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
    pointer-events: none;
  }
  .list-card {
    display: flex;
    flex-direction: column;
    padding: var(--space-card-pad);
    gap: var(--space-2);
  }
  /* The controls above the list can outgrow the card (many tags, the preview, a question open).
     They then scroll on their own, and the list keeps the space PointList reserves for itself. */
  .list-tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  /* The box shrinks rather than wrap or scroll the panel sideways. */
  .sort {
    display: flex;
    flex: 1 1 10rem;
    white-space: nowrap;
    align-items: center;
    gap: var(--space-1);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    min-width: 0;
    max-width: 100%;
  }
  .sort select {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background-color: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
    max-width: 100%;
    min-width: 0;
    flex: 1;
  }
  .list-head {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    flex: 0 1 auto;
    min-height: 0;
    overflow-y: auto;
    margin: calc(-1 * var(--focus-room));
    padding: var(--focus-room);
  }
  .title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }
  .off-map {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-2);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text-muted);
    font: inherit;
    font-size: var(--text-sm);
    cursor: default;
  }
  h1 {
    font-size: var(--text-lg);
    font-weight: 600;
    margin: 0;
  }
  .hint,
  .empty {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
  }
  .segmented {
    display: flex;
    gap: var(--space-1);
    padding: var(--space-1);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
  }
  .segmented button,
  .flag-btn {
    flex: 1;
    white-space: nowrap;
    height: calc(var(--control-height) - var(--space-2));
    border: none;
    border-radius: var(--radius-control);
    background: none;
    color: var(--color-text-muted);
    cursor: pointer;
  }
  /* Size to the label first, so "In current view" never wraps in the narrow list column. */
  .segmented button {
    flex: 1 1 auto;
    padding: 0 var(--space-2);
  }
  .seg-wrap {
    display: flex;
    flex: 1 1 auto;
  }
  .seg-wrap button {
    flex: 1;
  }
  .segmented button[aria-disabled='true'] {
    opacity: 0.6;
    cursor: default;
  }
  .segmented button[aria-pressed='true'] {
    background: var(--color-card);
    color: var(--color-text);
    font-weight: 600;
  }
  .selection {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: var(--control-height);
  }
  .chosen {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    flex-shrink: 0;
  }
  .sel-label {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 600;
  }
  .flag-btn {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    height: var(--control-height);
    padding: 0 var(--space-3);
    background: var(--color-card-inset);
    color: var(--color-text);
  }
  .flag-btn[aria-pressed='true'] {
    background: var(--color-accent);
    color: var(--color-on-accent);
    font-weight: 600;
  }
  .count-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .count {
    margin-left: auto;
  }
</style>
