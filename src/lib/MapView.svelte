<script lang="ts">
  import {
    Map as MapLibreMap,
    Marker,
    addProtocol,
    setWorkerUrl,
    type GeoJSONSource,
  } from 'maplibre-gl';
  import 'maplibre-gl/dist/maplibre-gl.css';
  import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url';
  import { onMount, untrack } from 'svelte';
  import { EMBED_TOP_CUT, TERMS_HINT, leftCut, pageAtRest, termsLink, termsPlace, type TermsPlace } from './embedCover';
  import { tooltip } from './tooltip';
  import MapControls from './MapControls.svelte';
  import { wrapBearing } from './turn';
  import type { Located } from './geo';
  import { coLocated, percentile, type Bounds } from './geo';
  import StackPopover from './StackPopover.svelte';
  import MapCredit from './MapCredit.svelte';
  import { api } from './api';
  import HoverPreview from './HoverPreview.svelte';
  import { ThumbCache } from './thumbCache';
  import { HoverTracker, hoverCardAnchor } from './hover';
  import { hoverTiming } from './hoverTiming.svelte';
  import ClusterPreview from './ClusterPreview.svelte';
  import type { PictureRun, PictureTimingOutcome } from './pictureBench';
  import { startPictureTiming } from './pictureTiming';
  import { loadForMarker, MarkerLoader, nearestCopy } from './thumbMarkers';
  import { layoutPins, pinOrder, pinStep, splitZoom, type Pin } from './pins';
  import { buildPinElement, fillPinElement, PinLayer, type PinEntry } from './pinLayer';
  import { CLUSTER_PREVIEW_MAX, ClusterHover, clampCardX, type ClusterTarget } from './clusterHover';
  import { drawingBounds, drawingsKey, shouldFrameDrawings,
    nextFrameState, type FrameState, type MapDrawing } from './drawings';
  import { createStartGuard } from './mapStart';
  import { basemapChoices, basemapInfo, embedLat, embedNudge, embedSettle, embedView, embedViewAt, googleMaxZoom, keyedService, labelsUrl, layerIsCurrent, parseTileUrl, permits, shownBasemap as shownFor,
    tileTrouble, TILE_SCHEME, tileUrl, type Basemap, type CustomImagery, type GoogleMap, type MapKeys, type OnlineScope } from './online';
  import type { CameraState } from './printJob';
  import { frameFor, uprightBounds } from './printJob';
  import type { AreaHost } from './printAreas';
  import type { GoogleHost, Shot } from './googleCapture';

  // The default worker lookup only works on http(s) pages; Tauri serves from its own scheme.
  setWorkerUrl(workerUrl);
  // Tiles for the online layer come from native code through this protocol; MapLibre never opens
  // a network connection itself. The native side refuses the request while online maps are off.
  addProtocol(TILE_SCHEME, async (params, abort) => {
    // MapLibre cancels tiles that scrolled out of view; don't ask the service for those.
    if (abort.signal.aborted) throw new DOMException('Tile no longer wanted.', 'AbortError');
    const t = parseTileUrl(params.url);
    if (!t) throw new Error('Unsupported tile address.');
    return { data: await api.onlineTile(t.source, t.z, t.x, t.y) };
  });

  type Props = {
    points: Located[];
    /** The points to frame the camera on; filters change `points` but not this, so the view stays put. */
    frame: Located[];
    selectedId: number | null;
    onselect: (id: number) => void;
    onbounds: (b: Bounds) => void;
    /** The camera has started to move; `onbounds` follows when it stops. */
    onmoving?: () => void;
    /** `rendered` counts drawn points and clusters; it is zero if the worker never built tiles. */
    /** When the map was first idle and when it was made, both in ms from page start. */
    onready: (ms: number, rendered: number, startedMs: number) => void;
    /** The map was made, at `startedMs` from page start; it is not ready until `onready`. */
    onstart?: (startedMs: number) => void;
    /**
     * Which online maps this library may use; all unless the person turned them off. With
     * `street` (consent from before the aerial and satellite maps) only the street map shows.
     */
    scope: OnlineScope;
    /** The online map the person picked; shown when `scope` allows it. */
    basemap: Basemap;
    /** The person picked another online map. */
    onbasemap: (b: Basemap) => void;
    /** How large the photo pins are; CSS takes it from `--pin-scale`. */
    pinScale?: number;
    /** False while another screen covers the map; pin pictures wait. */
    active?: boolean;
    /** False while the map must stay north up (Publish draws its page that way). */
    turnable?: boolean;
    /** The person's own imagery source, if they added one. */
    custom: CustomImagery | null;
    /** Which map services with the person's own key have one saved; the others are not offered. */
    keys: MapKeys;
    /** Changes each time a key is saved, so a service shown under a replaced key loads again. */
    keyVersion?: number;
    /** Registered CAD drawings, drawn as lines under the photos. */
    drawings: MapDrawing[];
    /** Accessible name, such as "Map of photos". */
    label: string;
  };
  let { points, frame, selectedId, onselect, onbounds, onmoving, onready, onstart, scope, basemap, onbasemap, custom, keys, keyVersion = 0, drawings, label, pinScale = 1, active = true, turnable = true }: Props =
    $props();
  const online = $derived(scope !== 'off');
  /** The map on screen: the pick, or the street map while only that is agreed to. */
  const shown = $derived(shownFor(scope, basemap) ?? basemap);
  const credit = $derived(basemapInfo(shown, custom));

  /** Share of a drawing's opacity used for its filled areas. */
  const FILL_OPACITY = 0.25;

  let container: HTMLDivElement;
  let map: MapLibreMap | undefined;
  let loaded = $state(false);
  const startGuard = createStartGuard((m) => (failure = m));
  let failure = $state<string | null>(null);
  /** The online layer could not load tiles; the blank map stays usable underneath. */
  let onlineProblem = $state<string | null>(null);
  /** The service turned down the key; cleared only when the key or the map changes. */
  let keyProblem = $state<string | null>(null);
  /** A partial-coverage map sent no imagery for some tile of the current view. */
  let noImagery = $state<string | null>(null);

  /**
   * Google's embedded map page, shown under the app's transparent map while a Google map is
   * picked. Each page is built for one centre and whole zoom step; while the map moves, the shown
   * page is shifted and scaled to follow, and after the move a new page is loaded for the new view
   * and swapped in once it has loaded. Google's own logo and copyright, along the bottom of the
   * page, are never covered or cropped at rest: the page ends exactly at the map's bottom and right
   * edges. A strip along the top is cut off, which hides the page's "Open in Maps" card, and one
   * along the left, which hides its layers button (only on a map wide enough, see `leftCut`); the
   * map panel itself keeps its size. Each page keeps the left cut it was made for. The page's centre
   * is a grid corner (`snapEmbedCentre`): after a move the map is nudged onto one, so Google is never
   * sent the exact place and the page's size never depends on where in the cell the view was.
   * `live` is false for a page loaded for a print, which keeps Google's whole links row; a live page
   * hides the row's dead controls (`src-tauri/google-frame.js`).
   */
  type EmbedPage = { key: number; src: string; lng: number; lat: number; zoom: number; cut: number; size: string; live: boolean; ready: boolean; loadedAt?: number; terms?: TermsPlace | null };
  let embedPages = $state<EmbedPage[]>([]);
  let embedKey = 0;
  /** Bumped on every camera change, so each page's position is worked out again. */
  let cameraTick = $state(0);
  /** Waits for a window resize to settle before Google's page is reloaded for the new size. */
  let embedResizeTimer: ReturnType<typeof setTimeout> | undefined;
  /** Google's view has a new size and has not settled on its grid yet, though the camera is still. */
  let embedSettling = false;
  /** The map's width, for the hint over Google's Terms link. */
  let mapWidth = $state(0);
  let embedTimer: ReturnType<typeof setTimeout> | undefined;
  /** The whole zoom step last asked for after a move, so an unreachable one is asked for once. */
  let embedEase: number | null = null;
  /** True while the map moves for a nudge onto the grid (see `embedAfterMove`). */
  let embedNudged = false;
  /** The deepest zoom MapLibre allows by default; restored when Google is no longer shown. */
  const DEFAULT_MAX_ZOOM = 22;

  /**
   * The map pixel under the centre of a page with left cut `cut`: the page is taller and wider than
   * the map by the cut strips, so it sits half a strip high and half a strip to the left.
   */
  function embedCentrePx(cut: number): [number, number] {
    return [container.clientWidth / 2 - cut / 2, container.clientHeight / 2 - EMBED_TOP_CUT / 2];
  }

  /** How far a page is shifted and scaled to keep its centre under the same place on the moving map. */
  function pageShift(page: EmbedPage): { dx: number; dy: number; scale: number } {
    // The copy of the page's centre nearest the camera, so panning across the 180° meridian
    // does not throw the page a whole world away.
    const lng = page.lng + 360 * Math.round((map!.getCenter().lng - page.lng) / 360);
    const p = map!.project([lng, page.lat]);
    const [cx, cy] = embedCentrePx(page.cut);
    return { dx: p.x - cx, dy: p.y - cy, scale: 2 ** (map!.getZoom() - page.zoom) };
  }

  function pageStyle(page: EmbedPage, _tick: number): string {
    if (!map) return '';
    const { dx, dy, scale } = pageShift(page);
    return `transform: translate(${dx}px, ${dy}px) scale(${scale});`;
  }

  /**
   * True only while the page on screen sits exactly where it was loaded. The hint over Google's Terms
   * link is fixed, so it is there only while the link is under it, not while the page is moved or
   * scaled (a pan, a zoom, or an old page waiting for its replacement).
   */
  function embedAtRest(_tick: number): boolean {
    if (!map) return false;
    const page = embedPages.find((p) => p.ready);
    if (!page) return false;
    const { dx, dy, scale } = pageShift(page);
    return pageAtRest(dx, dy, scale);
  }

  /** The frames of Google's pages, in the order of `embedPages`. */
  let embedBox = $state<HTMLDivElement | null>(null);

  /** Google's page says where its Terms link sits; anything from another window is ignored. */
  function embedMessage(e: MessageEvent) {
    if (e.origin !== 'https://www.google.com' || !embedBox) return;
    const i = [...embedBox.querySelectorAll('iframe')].findIndex((f) => f.contentWindow === e.source);
    if (i < 0 || i >= embedPages.length) return;
    embedPages[i].terms = termsPlace(e.data);
  }

  /** Where the hint over Google's Terms link goes, or null while the page is moved or has not said. */
  function termsHint(tick: number) {
    const at = embedAtRest(tick) ? embedPages.find((p) => p.ready)?.terms : null;
    return at ? termsLink(mapWidth, at) : null;
  }

  /** The box of the hint above Google's Terms link, and the hint the pointer is over now. */
  let hintsBox = $state<HTMLDivElement | null>(null);
  let hintShown: Element | null = null;

  /**
   * Opens the hint under the pointer. The hints let pointer events through to the map, so they are
   * found by position here and opened the way their tooltip opens on hover; a pressed button (a
   * drag) closes them.
   */
  function hintPointer(e: PointerEvent) {
    const over =
      e.buttons === 0 && hintsBox
        ? ([...hintsBox.children].find((el) => {
            const r = el.getBoundingClientRect();
            return e.clientX >= r.left && e.clientX < r.right && e.clientY >= r.top && e.clientY < r.bottom;
          }) ?? null)
        : null;
    if (over === hintShown) return;
    hintShown?.dispatchEvent(new Event('pointerleave'));
    hintShown = over;
    over?.dispatchEvent(new Event('pointerenter'));
  }

  /** After a move while Google is shown: settle on a whole zoom step, then load the page for this view. */
  function embedAfterMove() {
    // A resize's delayed call can land while the camera is still travelling (Zoom to drawing shows
    // the map, then flies): any jump or ease below would cancel that move. Its end calls this again.
    if (!map || !embedShown || map.isMoving()) return;
    // Google's page is centred no nearer the poles than GOOGLE_MAX_LAT; the map follows it there,
    // so the page and everything drawn over it share one centre.
    const centre = map.getCenter();
    if (Math.abs(centre.lat - embedLat(centre.lat)) > 1e-6) {
      map.jumpTo({ center: [centre.lng, embedLat(centre.lat)] });
      return;
    }
    const z = map.getZoom();
    // MapLibre keeps the world at least as tall as the view, so a tall window has a floor above 0.
    const floor = Math.max(map.getMinZoom(), Math.log2(Math.max(1, container.clientHeight) / 512));
    const next = embedSettle(z, floor, embedEase);
    if ('ease' in next) {
      embedEase = next.ease;
      map.easeTo({ zoom: next.ease, duration: 150 });
      return;
    }
    embedEase = null;
    // Put the page's centre on its grid corner, at most half a cell away, so the page Google is sent
    // is the same for every view in the cell. A nudge that leaves the map short of the corner (it
    // cannot go that far) is not tried again until the map is moved, and the page then loads as is.
    const c = map.unproject(embedCentrePx(leftCut(container.clientWidth))).wrap();
    const { dx, dy } = embedNudge(c.lat, c.lng, Math.round(z));
    if (Math.hypot(dx, dy) > 0.5 && !embedNudged) {
      embedNudged = true;
      map.panBy([dx, dy], { duration: 150 });
      return;
    }
    embedNudged = false;
    if (embedSettling) {
      embedSettling = false;
      // A page asked for while the view settled was refused as moving; let it ask again.
      emitBounds();
    }
    clearTimeout(embedTimer);
    embedTimer = setTimeout(loadEmbedPage, 250);
  }

  /**
   * Google's page for the view the map shows now, and the centre and zoom it was made for. Loading
   * the page and printing both use this, so a print waits for the very page the map loads.
   */
  function embedFor(which: GoogleMap, m: MapLibreMap) {
    // The page is centred on the place under its own centre (`embedCentrePx`), not the map's
    // centre, so its clipped top strip leaves Google's logo and copyright on the panel's bottom
    // edge. The map has already been nudged so that place is a grid corner (`embedAfterMove`);
    // `embedView` rounds to the corner anyway and returns the centre it really asked for, so the
    // page stays aligned (the Terms hint is off while it is shifted).
    const cut = leftCut(container.clientWidth);
    const c = m.unproject(embedCentrePx(cut)).wrap();
    return { ...embedView(which, c.lat, c.lng, Math.round(m.getZoom())), cut, size: mapSize(), live: captureNote === null };
  }

  function mapSize(): string {
    return `${container.clientWidth}x${container.clientHeight}`;
  }

  /**
   * Whether a page was made for this view. A resize can leave the address unchanged, so the page
   * also has to match the strip cut off it and the map it is drawn for, and whether it is for a print.
   */
  function samePage(p: EmbedPage, want: Pick<EmbedPage, 'src' | 'cut' | 'size' | 'live'>): boolean {
    return p.src === want.src && p.cut === want.cut && p.size === want.size && p.live === want.live;
  }

  function loadEmbedPage() {
    // While pages are captured for a print, `showGoogle` alone decides which pages are loaded.
    if (!map || !embedShown || captureNote !== null) return;
    const want = embedFor(embedShown, map);
    const same = (p: EmbedPage) => samePage(p, want);
    const current = embedPages.find((p) => p.ready);
    if (current && same(current)) {
      embedPages = [current];
      return;
    }
    if (embedPages.some((p) => !p.ready && same(p))) return;
    // Keep the page on screen and at most one loading; a newer view replaces a page still loading.
    embedPages = [...(current ? [current] : []), { key: ++embedKey, ...want, ready: false }];
  }

  /** A loaded page waits a moment for its imagery to draw, then replaces the one on screen. */
  function embedLoaded(key: number) {
    embedPages = embedPages.map((p) => (p.key === key ? { ...p, loadedAt: performance.now() } : p));
    setTimeout(() => {
      if (captureNote !== null) return;
      const page = embedPages.find((p) => p.key === key);
      if (page) embedPages = [{ ...page, ready: true }];
    }, 400);
  }

  /** Longest wait for Google's page for one view to load. */
  const EMBED_WAIT_MS = 20000;
  /** Least time from a page's load to its picture, for its imagery to draw. */
  const EMBED_DRAW_MS = 1900;
  /** Least time a page is on screen before its picture, so the window has drawn it. */
  const EMBED_SHOWN_MS = 300;
  /** What the window says while Google's map is captured for a print; null when not capturing. */
  let captureNote = $state<string | null>(null);

  /**
   * Moves the map for one picture and waits for Google's page for that view; false on timeout. The
   * pages for the pictures after it load meanwhile, unseen, where they will be shown, so each has
   * its whole time to draw without holding up the others. Only the page for this picture is shown.
   */
  async function showGoogle(shot: Shot, next: Shot[]): Promise<boolean> {
    if (!map || !embedShown) return false;
    map.jumpTo({ center: [shot.lng, shot.lat], zoom: shot.zoom, bearing: 0, pitch: 0 });
    const want = embedFor(embedShown, map);
    const { cut, size, live } = want;
    const ahead = next.map((s) => ({ ...embedViewAt(embedShown!, s.lat, s.lng, s.zoom, cut, EMBED_TOP_CUT), cut, size, live }));
    // Pages keep their order: moving one in the document would load it again.
    const kept = embedPages.filter((p) => p.ready || [want, ...ahead].some((w) => samePage(p, w)));
    for (const w of [want, ...ahead]) {
      if (!kept.some((p) => samePage(p, w))) kept.push({ key: ++embedKey, ...w, ready: false });
    }
    embedPages = kept;
    const page = () => embedPages.find((p) => samePage(p, want));
    const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
    const end = performance.now() + EMBED_WAIT_MS;
    // A map resized meanwhile will never show this page; give up at once (the caller says why).
    while (mapSize() === want.size) {
      const now = performance.now();
      const loadedAt = page()?.loadedAt;
      if (loadedAt === undefined && now >= end) return false;
      const wait = loadedAt === undefined ? 50 : loadedAt + EMBED_DRAW_MS - EMBED_SHOWN_MS - now;
      if (wait > 0) {
        await pause(Math.min(wait, 50));
        continue;
      }
      // This page takes the place of the one on screen; the pages after it stay unseen.
      embedPages = embedPages
        .filter((p) => samePage(p, want) || !p.ready)
        .map((p) => (samePage(p, want) ? { ...p, ready: true } : p));
      await pause(EMBED_SHOWN_MS);
      return mapSize() === want.size && page()?.ready === true;
    }
    return false;
  }

  /** What printing over Google's map needs from this map; null unless Google's map is shown. */
  export function googleHost(): GoogleHost | null {
    if (!map || !embedShown) return null;
    const m = map;
    return {
      box: () => {
        const r = container.getBoundingClientRect();
        return { x: r.left, y: r.top, width: r.width, height: r.height };
      },
      viewport: () => [window.innerWidth, window.innerHeight],
      dpr: () => window.devicePixelRatio || 1,
      show: showGoogle,
      unproject: (x, y) => {
        const l = m.unproject([x, y]);
        return { lng: l.lng, lat: l.lat };
      },
      capturing: (note) => {
        captureNote = note;
        // Pages loaded ahead and never shown go; the map loads its own page after its next move.
        if (note === null) embedPages = embedPages.filter((p) => p.ready);
        document.documentElement.classList.toggle('pm-capturing', note !== null);
      },
      keep: () => {
        const camera = { center: m.getCenter(), zoom: m.getZoom(), bearing: m.getBearing(), pitch: m.getPitch() };
        return () => m.jumpTo(camera);
      },
    };
  }

  /** Which Google map is shown under the app's map, or null. */
  let embedShown: GoogleMap | null = null;
  /** Degrees the map is turned, for the compass. */
  let bearing = $state(0);
  const GOOGLE_NO_TURN = "Nonfunctional: Google's map can't be turned.";
  const PUBLISH_NO_TURN = 'Nonfunctional: sheet areas are placed north up; turn each area instead.';
  /** Why the map can't be turned now, or null. Google's page under the map only moves and scales. */
  const turnLocked = $derived(online && credit.embed ? GOOGLE_NO_TURN : turnable ? null : PUBLISH_NO_TURN);

  /** Switches MapLibre's own turning gestures: right or Ctrl drag, two fingers, Shift and arrows. */
  function applyTurning(m: MapLibreMap, locked: boolean) {
    if (locked) {
      m.dragRotate.disable();
      m.touchZoomRotate.disableRotation();
      m.keyboard.disableRotation();
      return;
    }
    m.dragRotate.enable();
    m.touchZoomRotate.enableRotation();
    m.keyboard.enableRotation();
  }

  function turnTo(to: number, ease: boolean) {
    if (!map || turnLocked) return;
    personMoves();
    if (ease) map.easeTo({ bearing: wrapBearing(to), duration: 250 });
    else map.setBearing(wrapBearing(to));
  }

  /**
   * A two-finger twist on a Mac trackpad, which WebKit reports as gesture events that MapLibre
   * does not read. Other engines never send them.
   */
  function twist(node: HTMLElement) {
    let from: number | null = null;
    const start = (e: Event) => {
      e.preventDefault();
      from = map && !turnLocked ? map.getBearing() : null;
    };
    const change = (e: Event) => {
      e.preventDefault();
      const turned = (e as Event & { rotation?: number }).rotation;
      // A pinch carries a little twist with it; only a clear one turns the map.
      if (map && from !== null && typeof turned === 'number' && Math.abs(turned) > 8) map.setBearing(wrapBearing(from - turned));
    };
    node.addEventListener('gesturestart', start);
    node.addEventListener('gesturechange', change);
    return {
      destroy() {
        node.removeEventListener('gesturestart', start);
        node.removeEventListener('gesturechange', change);
      },
    };
  }

  function applyEmbed(which: GoogleMap | null) {
    if (!map || which === embedShown) return;
    embedShown = which;
    embedEase = null;
    if (which && map.getBearing() !== 0) map.jumpTo({ bearing: 0 });
    clearTimeout(embedTimer);
    embedPages = [];
    // The app's own background would hide the page underneath; the map's camera keeps whole
    // zoom steps so the page lines up with the photos and drawings drawn over it.
    map.setPaintProperty('background', 'background-opacity', which ? 0 : 1);
    map.setMaxZoom(which ? googleMaxZoom(which) : DEFAULT_MAX_ZOOM);
    if (which) embedAfterMove();
  }

  /** MapTiler's logo, which its Free plan asks to show on the map, as an image address. */
  let maptilerLogo = $state<string | null>(null);
  let maptilerLogoAsked = false;
  async function showMaptilerLogo() {
    if (maptilerLogoAsked) return;
    maptilerLogoAsked = true;
    try {
      const bytes = await api.maptilerLogo();
      if (!map) return; // The map closed while the logo was on its way.
      maptilerLogo = URL.createObjectURL(new Blob([bytes], { type: 'image/svg+xml' }));
    } catch {
      // Shown as text instead; asked again the next time MapTiler is picked.
      maptilerLogoAsked = false;
    }
  }
  async function openMaptiler() {
    linkProblem = null;
    try {
      await api.openMaptiler();
    } catch {
      linkProblem = 'Could not open the web browser.';
    }
  }
  let linkProblem = $state<string | null>(null);

  $effect(() => {
    if (!online) linkProblem = null;
  });

  async function openCredit() {
    linkProblem = null;
    try {
      await api.openOsmCopyright();
    } catch {
      linkProblem = 'Could not open the web browser.';
    }
  }
  /** Photos drawn on top of each other, listed so each stays reachable. */
  let stack = $state<{ items: Located[]; x: number; y: number; below: boolean; aim: number } | null>(null);
  /** How long a move to a photo or a group takes. */
  const MOVE_MS = 500;
  // Room for a picture on every pin in sight.
  const thumbs = new ThumbCache((id) => api.thumbnail(id), 600);
  let hover = $state<{ p: Located; shared: number; x: number; y: number; below: boolean; aim: number } | null>(null);

  function hideHover() {
    if (hover) hoverTiming.close(hover.p.id);
    hover = null;
  }

  /** When the pointer last moved over the map or a picture on it; a hover card is timed from here. */
  let pointerAt = 0;
  const notePointer = (e: PointerEvent) => {
    pointerAt = e.timeStamp;
  };

  /** Shows the card for the photo under the pointer, on the world copy under the pointer. */
  function showHover({ id, shift, lift }: { id: number; shift: number; lift: number }) {
    const p = points.find((x) => x.id === id);
    if (!map || !p || stack) return;
    const { x, y: dotY } = map.project([p.lon + shift, p.lat]);
    // A 13rem card with a 9rem picture and the name under it.
    const half = 110;
    const { y, below } = hoverCardAnchor(dotY, lift, 194);
    const w = container.clientWidth;
    const cardX = Math.min(Math.max(x, half), w - half);
    hover = {
      p,
      shared: coLocated(points, p.lon, p.lat).length,
      x: cardX,
      y,
      below,
      aim: x - cardX,
    };
    hoverTiming.begin(id, pointerAt);
  }

  const tracker = new HoverTracker(showHover, hideHover);

  let clusterCard = $state<{
    items: { id: number; rev: string | null; label: string }[];
    count: number;
    x: number;
    y: number;
    below: boolean;
    aim: number;
  } | null>(null);

  async function loadClusterIds(t: ClusterTarget): Promise<number[]> {
    return (pinLayer.pin(t.clusterId)?.members ?? []).slice(0, CLUSTER_PREVIEW_MAX).map((p) => p.id);
  }

  function showCluster(t: ClusterTarget, ids: number[]) {
    if (!map || stack) return;
    const items = ids.flatMap((id) => {
      const p = points.find((x) => x.id === id);
      return p ? [{ id: p.id, rev: p.rev, label: p.label }] : [];
    });
    if (items.length === 0) return;
    const { x, y: tipY } = map.project([t.lon + t.shift, t.lat]);
    const cardX = clampCardX(x, 142, container.clientWidth);
    const below = tipY - pinHeight() < 154;
    clusterCard = {
      items,
      count: t.count,
      x: cardX,
      y: below ? tipY : tipY - pinHeight(),
      below,
      aim: x - cardX,
    };
  }

  const clusterTracker = new ClusterHover(loadClusterIds, showCluster, () => (clusterCard = null));
  const leaveHover = () => {
    tracker.leave();
    clusterTracker.leave();
  };

  const POPOVER_HALF = 150;
  /** A pin's picture with its frame, in rem at size 1, and the pointer under it in px. */
  const PIN_REM = 3.5;
  const PIN_TAIL_PX = 7;
  const pinSize = () => {
    const root = parseFloat(getComputedStyle(document.documentElement).fontSize);
    return (Number.isFinite(root) && root > 0 ? root : 16) * PIN_REM * pinScale;
  };
  const pinHeight = () => pinSize() + PIN_TAIL_PX;

  /** The pin the pointer is over; its card goes if the pin does. */
  let pinUnderPointer: number | null = null;
  /** Where the pointer went down, to tell a click on a pin from a drag that starts on one. */
  let pressedAt: { x: number; y: number } | null = null;

  function enterPin(id: number) {
    const pin = pinLayer.pin(id);
    if (!map || !pin || map.isMoving()) return;
    pinUnderPointer = id;
    const drawn = nearestCopy(pin.lon, map.getCenter().lng);
    if (pin.members.length === 1) {
      clusterTracker.leave();
      tracker.move(id, drawn - pin.lon, pinHeight());
    } else {
      tracker.leave();
      clusterTracker.move({ clusterId: id, count: pin.members.length, lon: pin.lon, lat: pin.lat, shift: drawn - pin.lon });
    }
  }

  function leavePin() {
    pinUnderPointer = null;
    leaveHover();
  }

  /** A single photo is selected; several are zoomed apart, or listed when no zoom would part them. */
  function openPin(id: number) {
    const pin = pinLayer.pin(id);
    if (!map || !pin) return;
    leavePin();
    if (pin.members.length === 1) {
      onselect(id);
      return;
    }
    const zoom = splitZoom(pin.members, { zoom: map.getZoom(), bearing: map.getBearing(), size: pinSize() }, map.getMaxZoom());
    if (zoom === null) {
      openStack(pin);
      return;
    }
    const lons = pin.members.map((p) => nearestCopy(p.lon, pin.lon));
    const lats = pin.members.map((p) => p.lat);
    personMoves();
    map.easeTo({
      center: [(Math.min(...lons) + Math.max(...lons)) / 2, (Math.min(...lats) + Math.max(...lats)) / 2],
      zoom,
      duration: MOVE_MS,
    });
  }

  type MapPin = PinEntry & { marker: Marker };
  const pinLayer = new PinLayer<MapPin>({
    create(pin) {
      const entry = buildPinElement() as MapPin;
      const id = pin.id;
      entry.el.addEventListener('pointerenter', () => enterPin(id));
      entry.el.addEventListener('pointerleave', leavePin);
      entry.el.addEventListener('pointerdown', (e) => (pressedAt = { x: e.clientX, y: e.clientY }));
      entry.el.addEventListener('click', (e) => {
        // The map's own click handling must not also run for this click.
        e.stopPropagation();
        if (pressedAt && Math.hypot(e.clientX - pressedAt.x, e.clientY - pressedAt.y) > 4) return;
        openPin(id);
      });
      entry.marker = new Marker({ element: entry.el, anchor: 'bottom' }).setLngLat([pin.lon, pin.lat]).addTo(map!);
      fill(entry, pin);
      return entry;
    },
    update(e, pin) {
      e.marker.setLngLat([pin.lon, pin.lat]);
      fill(e, pin);
    },
    remove(e) {
      // Fades where it stands rather than blinking out; it takes no pointer meanwhile.
      e.el.classList.add('leaving');
      const marker = e.marker;
      setTimeout(() => marker.remove(), 150);
    },
  });

  function fill(e: MapPin, pin: Pin) {
    const p = pin.members[0];
    fillPinElement(e, pin, thumbs.peek(p.id, p.rev), selectedId);
    e.el.style.zIndex = String(100000 - pin.rank);
  }

  /** Every pin for the view's zoom and turn; only those in sight get an element. */
  let laid: { key: string; pins: Pin[] } = { key: '', pins: [] };
  let ordered: Located[] = [];
  let orderedFor: { points: Located[]; selectedId: number | null } | null = null;

  /** Lays the pins out again if the data or the view's step changed, and shows those in sight. */
  function updatePins() {
    if (!map) return;
    // Hidden behind another screen: its picture reads would only hold up that screen's.
    if (container.clientWidth === 0 || container.clientHeight === 0) return markerLoader.stop();
    if (orderedFor?.points !== points || orderedFor.selectedId !== selectedId) {
      orderedFor = { points, selectedId };
      ordered = pinOrder(points, selectedId);
      laid = { key: '', pins: [] };
    }
    const step = pinStep(map.getZoom(), map.getBearing());
    const size = pinSize();
    const key = `${step.zoom} ${step.bearing} ${size}`;
    const relaid = laid.key !== key;
    if (relaid) {
      laid = { key, pins: layoutPins(ordered, { ...step, size }) };
      // The card was about a pin that may no longer exist.
      if (pinUnderPointer !== null) leavePin();
    }
    const margin = size * 2;
    const centreLon = map.getCenter().lng;
    const w = container.clientWidth;
    const h = container.clientHeight;
    const inSight = laid.pins.filter((pin) => {
      const at = map!.project([nearestCopy(pin.lon, centreLon), pin.lat]);
      return at.x > -margin && at.x < w + margin && at.y > -margin && at.y < h + margin;
    });
    // Panning within the same pins changes nothing: MapLibre moves the markers itself.
    const before = pinLayer.shown;
    const same = !relaid && before.length === inSight.length && inSight.every((p) => pinLayer.pin(p.id) === p);
    if (same) return;
    pinLayer.show(inSight);
    loadPinPictures();
  }

  /** Asks for the pictures of the pins in sight, nearest the middle first. */
  function loadPinPictures() {
    if (!map || !active || container.clientWidth === 0) return;
    const centre = map.getCenter();
    const far = (p: Pin) => Math.hypot(nearestCopy(p.lon, centre.lng) - centre.lng, p.lat - centre.lat);
    markerLoader.want(
      pinLayer.shown
        .sort((a, b) => far(a) - far(b))
        .map((p) => ({ id: p.id, rev: p.members[0].rev })),
    );
  }

  /** Shows the pictures that have arrived. */
  function renderPins() {
    for (const pin of pinLayer.shown) fill(pinLayer.entry(pin.id)!, pin);
  }

  /** When the map last reported that the camera stopped, before it put any picture back. */
  let lastStopAt = 0;
  /** The picture timing run in progress, if any; it is stopped by data changes and unmounting. */
  let pictureRun: PictureRun | null = null;
  const markerLoader = new MarkerLoader(thumbs, loadForMarker(thumbs), () => renderPins());

  const cssVar = (name: string) =>
    getComputedStyle(document.documentElement).getPropertyValue(name).trim();

  function graticule(): GeoJSON.FeatureCollection<GeoJSON.LineString> {
    const lines: GeoJSON.Position[][] = [];
    for (let lon = -180; lon <= 180; lon += 30) lines.push([[lon, -85], [lon, 85]]);
    for (let lat = -60; lat <= 60; lat += 30) lines.push([[-180, lat], [180, lat]]);
    return {
      type: 'FeatureCollection',
      features: lines.map((coordinates) => ({
        type: 'Feature',
        properties: {},
        geometry: { type: 'LineString', coordinates },
      })),
    };
  }

  function dataBounds(list: Located[]): [[number, number], [number, number]] {
    const lons = list.map((a) => a.lon);
    const lats = list.map((a) => a.lat);
    return [
      [Math.min(...lons), Math.min(...lats)],
      [Math.max(...lons), Math.max(...lats)],
    ];
  }

  function applyPalette() {
    if (!map) return;
    map.setPaintProperty('background', 'background-color', cssVar('--color-card-inset'));
    map.setPaintProperty('graticule', 'line-color', cssVar('--color-border'));
    for (const l of map.getStyle().layers) {
      if (l.id.startsWith('drawing-')) map.setPaintProperty(l.id, 'line-color', cssVar('--color-drawing'));
      if (l.id.startsWith('drawingfill-')) map.setPaintProperty(l.id, 'fill-color', cssVar('--color-drawing'));
    }
  }

  /**
   * Adds, updates and removes one line layer and one fill layer per drawing; the photo pins are
   * elements above the map. Each layer has its own source of the same id.
   */
  function syncDrawings(list: MapDrawing[]) {
    if (!map) return;
    const wanted = new Set(list.flatMap((d) => [`drawing-${d.id}`, `drawingfill-${d.id}`]));
    for (const l of map.getStyle().layers) {
      if ((l.id.startsWith('drawing-') || l.id.startsWith('drawingfill-')) && !wanted.has(l.id)) {
        map.removeLayer(l.id);
        map.removeSource(l.id);
      }
    }
    for (const d of list) {
      const fillId = `drawingfill-${d.id}`;
      const fills = map.getSource(fillId) as GeoJSONSource | undefined;
      // Light enough that photos and lines under it stay readable.
      const fillOpacity = d.opacity * FILL_OPACITY;
      if (fills) {
        fills.setData(d.lines.areas as GeoJSON.FeatureCollection);
        map.setPaintProperty(fillId, 'fill-opacity', fillOpacity);
      } else {
        map.addSource(fillId, { type: 'geojson', data: d.lines.areas as GeoJSON.FeatureCollection });
        map.addLayer({
          id: fillId,
          type: 'fill',
          source: fillId,
          paint: { 'fill-color': cssVar('--color-drawing'), 'fill-opacity': fillOpacity },
        });
      }
    }
    for (const d of list) {
      const id = `drawing-${d.id}`;
      const source = map.getSource(id) as GeoJSONSource | undefined;
      if (source) {
        source.setData(d.lines as GeoJSON.FeatureCollection);
        map.setPaintProperty(id, 'line-opacity', d.opacity);
      } else {
        map.addSource(id, { type: 'geojson', data: d.lines as GeoJSON.FeatureCollection });
        map.addLayer({
          id,
          type: 'line',
          source: id,
          layout: { 'line-join': 'round', 'line-cap': 'round' },
          paint: { 'line-width': 1.5, 'line-color': cssVar('--color-drawing'), 'line-opacity': d.opacity },
        });
      }
    }
  }

  /** The online map now on the map, or null. */
  let shownBasemap: Basemap | null = null;
  /** The own-source value the current layer was built from; a replaced source reloads the layer. */
  let shownOwn: CustomImagery | null = null;
  /** The key version the current layer was loaded under. */
  let shownVersion = 0;

  function applyOnline(on: boolean, which: Basemap, own: CustomImagery | null, version: number) {
    if (!map) return;
    const embed = on && basemapInfo(which, own).embed ? (which as GoogleMap) : null;
    applyEmbed(embed);
    if (on && keyedService(which) === 'maptiler') void showMaptilerLogo();
    const want = on && !embed ? which : null;
    const built = { id: shownBasemap, own: shownOwn, keyVersion: shownVersion };
    if (layerIsCurrent(built, { id: want, own, keyVersion: version })) return;
    if (shownBasemap !== null) {
      if (map.getLayer('online-labels')) {
        map.removeLayer('online-labels');
        map.removeSource('online-labels');
      }
      if (map.getLayer('online-base')) {
        map.removeLayer('online-base');
        map.removeSource('online-base');
      }
      map.removeLayer('online');
      map.removeSource('online');
    }
    onlineProblem = null;
    keyProblem = null;
    noImagery = null;
    shownBasemap = null;
    if (want !== null) {
      const info = basemapInfo(want, own);
      if (info.floor !== undefined) {
        // The same service's coarse world picture, showing wherever its deeper tiles have nothing:
        // without it the sea off a coast is a square of the app's background.
        map.addSource('online-base', { type: 'raster', tiles: [tileUrl(want, own)], tileSize: 256, maxzoom: info.floor });
        // A 256 px tile is one zoom past the map's, rounded: deeper tiles start half a step early.
        map.addLayer({ id: 'online-base', type: 'raster', source: 'online-base', minzoom: info.floor - 0.5 }, 'graticule');
      }
      map.addSource('online', {
        type: 'raster',
        tiles: [tileUrl(want, own)],
        tileSize: info.tileSize ?? 256,
        maxzoom: info.maxzoom,
        attribution: info.credit,
      });
      map.addLayer({ id: 'online', type: 'raster', source: 'online' }, 'graticule');
      // Esri's imagery labels: 512-pixel tiles drawn over the imagery, under everything else.
      const labels = labelsUrl(want);
      if (labels) {
        map.addSource('online-labels', { type: 'raster', tiles: [labels], tileSize: 512, maxzoom: info.maxzoom });
        map.addLayer({ id: 'online-labels', type: 'raster', source: 'online-labels' }, 'graticule');
      }
      shownBasemap = want;
      shownOwn = own;
      shownVersion = version;
    }
  }

  function emitBounds() {
    if (!map) return;
    const b = map.getBounds();
    const box = { west: b.getWest(), south: b.getSouth(), east: b.getEast(), north: b.getNorth() };
    if (map.getBearing() === 0) return onbounds(box);
    const [w, h] = [container.clientWidth, container.clientHeight];
    const quad = ([[0, 0], [w, 0], [w, h], [0, h]] as [number, number][]).map((c) => {
      const at = map!.unproject(c);
      return [at.lng, at.lat] as [number, number];
    });
    onbounds({ ...box, quad });
  }

  /** Lists a pin's photos, when zooming cannot part them. */
  function openStack(pin: Pin) {
    if (!map) return;
    const { x, y: tipY } = map.project([nearestCopy(pin.lon, map.getCenter().lng), pin.lat]);
    const w = container.clientWidth;
    // Keep the popover inside the map: nudge it sideways, and open below a pin near the top.
    const cardX = Math.min(Math.max(x, POPOVER_HALF), w - POPOVER_HALF);
    const below = tipY - pinHeight() < Math.min(pin.members.length * 64 + 40, 320) + 20;
    stack = { items: pin.members, x: cardX, y: below ? tipY : tipY - pinHeight(), below, aim: x - cardX };
  }

  /** Closes the stack and returns focus to the map, so keyboard users are not left behind. */
  function closeStack() {
    if (!stack) return;
    stack = null;
    map?.getCanvas().focus();
  }

  onMount(() => {
    // The map is made again when the library changes (the sample points give way to imported
    // photos), so its readiness is also timed from here, not only from page start.
    const startedMs = performance.now();
    onstart?.(startedMs);
    try {
      map = new MapLibreMap({
        container,
        // With nothing to frame, the whole world; bounds, when there are some, win over these.
        center: [0, 20],
        zoom: 1,
        bounds: frame.length > 0 ? dataBounds(frame) : (drawingBounds(drawings) ?? undefined),
        fitBoundsOptions: { padding: 48, maxZoom: 15 },
        attributionControl: false,
        // Flat: it turns, but never tilts.
        maxPitch: 0,
        pitchWithRotate: false,
        touchPitch: false,
        style: {
          version: 8,
          sources: {
            graticule: { type: 'geojson', data: graticule() },
          },
          layers: [
            { id: 'background', type: 'background' },
            { id: 'graticule', type: 'line', source: 'graticule', paint: { 'line-width': 1 } },
          ],
        },
      });
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
      return;
    }
    const m = map;
    applyTurning(m, turnLocked !== null);
    m.on('rotate', () => (bearing = m.getBearing()));
    m.on('error', (e: { error?: { message?: string }; sourceId?: string }) => {
      if (e.sourceId === 'online') {
        // Only for the map on screen now: switching maps removes the old layer and its notes.
        const trouble = shownBasemap && tileTrouble(shownBasemap, e.error?.message ?? 'Online map tiles are unavailable.');
        if (trouble?.kind === 'missing') noImagery = trouble.note;
        // A refused key is kept until the key or the map changes: a later pause, or a tile from
        // the cache, says nothing about whether the key works.
        else if (trouble?.kind === 'key') keyProblem = trouble.note;
        else if (trouble) onlineProblem = 'Online map tiles unavailable right now. Photos still show.';
      }
      else if (!loaded) startGuard.error(e.error?.message ?? 'The map failed to load.');
    });
    m.on('sourcedata', (e: { sourceId?: string; isSourceLoaded?: boolean; tile?: unknown }) => {
      if (e.sourceId === 'online' && e.tile) onlineProblem = null;
    });
    m.on('move', () => {
      if (embedShown) cameraTick++;
      if (loaded) updatePins();
    });
    // A note about missing tiles describes the view it came from; a new view starts without one.
    m.on('movestart', () => (noImagery = null));
    m.on('load', () => {
      applyPalette();
      applyOnline(online, shown, custom, keyVersion);
      syncDrawings(drawings);
      loaded = true;
      startGuard.loaded();
      updatePins();
      emitBounds();
      m.once('idle', () => onready(performance.now(), pinLayer.shown.length, startedMs));
    });
    m.on('movestart', () => {
      onmoving?.();
      stack = null;
      leavePin();
    });
    m.on('moveend', () => {
      // First, before any picture is put back: the picture timing test measures from here.
      lastStopAt = performance.now();
      embedAfterMove();
      emitBounds();
      updatePins();
      loadPinPictures();
    });
    // A pin's own click stops before it gets here.
    m.on('click', () => closeStack());
    m.on('resize', () => {
      closeStack();
      leavePin();
      if (loaded) {
        updatePins();
        loadPinPictures();
      }
      // Google's page was made for the old size: it no longer sits at rest, so its hint
      // hides, and a wider map can show a strip it never drew. Once the size settles, load the page
      // for the new size (Mac V1 run, PR 245), as after a move.
      if (embedShown) {
        cameraTick++;
        clearTimeout(embedResizeTimer);
        embedSettling = true;
        // A nudge cut short by the new size says nothing about the new size's grid.
        embedNudged = false;
        embedResizeTimer = setTimeout(embedAfterMove, 200);
      }
    });
    m.on('mousedown', leavePin);
    const themeWatch = new MutationObserver(applyPalette);
    themeWatch.observe(document.documentElement, { attributeFilter: ['data-theme'] });
    // Picture loading that gave way to a hover card starts again shortly after the last card goes,
    // not between two cards the pointer is sliding across.
    let resume: ReturnType<typeof setTimeout> | undefined;
    const stopWatchingCards = thumbs.onForegroundIdle(() => {
      clearTimeout(resume);
      resume = setTimeout(() => {
        if (!thumbs.foregroundActive) loadPinPictures();
      }, 250);
    });
    return () => {
      clearTimeout(resume);
      stopWatchingCards();
      startGuard.dispose();
      themeWatch.disconnect();
      tracker.leave();
      clusterTracker.leave();
      pictureRun?.stop('The map was closed while the test was running.');
      markerLoader.stop();
      pinLayer.clear();
      thumbs.clear();
      clearTimeout(embedTimer);
      clearTimeout(embedResizeTimer);
      if (maptilerLogo) URL.revokeObjectURL(maptilerLogo);
      m.remove();
      map = undefined;
    };
  });

  // New data after an import: redraw and frame it. The first list is drawn by the constructor.
  const initialFrame = untrack(() => frame);
  $effect(() => {
    if (!loaded) return;
    stack = null;
    tracker.leave();
    clusterTracker.leave();
    pictureRun?.stop('The photos changed while the test was running.');
    markerLoader.forgetMissing();
    void points;
    untrack(updatePins);
  });
  $effect(() => {
    const list = frame;
    if (!loaded || !map || list === initialFrame) return;
    if (list.length > 0) fitBox(dataBounds(list));
  });

  $effect(() => {
    const on = online;
    const which = shown;
    const own = custom;
    const version = keyVersion;
    if (loaded) applyOnline(on, which, own, version);
  });

  // With no located photo there is nothing else to frame, so the drawings are framed when they
  // appear, are re-placed, or become the only thing on the map. Layer, visibility and opacity
  // changes keep the same keys and leave the camera alone.
  let frameState: FrameState = untrack(() => ({ key: drawingsKey(drawings), hasPhotos: frame.length > 0 }));
  $effect(() => {
    const list = drawings;
    const now: FrameState = { key: drawingsKey(list), hasPhotos: frame.length > 0 };
    if (!loaded) return;
    syncDrawings(list);
    const prev = frameState;
    frameState = nextFrameState(prev, now);
    const box = shouldFrameDrawings(prev, now) ? drawingBounds(list) : null;
    if (box && map) fitBox(box);
  });

  // A new size closes the open cards, which were placed for the old one, and lays the pins out again.
  $effect(() => {
    void pinScale;
    untrack(() => {
      stack = null;
      leavePin();
      // The page's own size for a pin is set before the layout reads it.
      container?.style.setProperty('--pin-scale', String(pinScale));
      if (loaded) updatePins();
    });
  });

  $effect(() => {
    const locked = turnLocked !== null;
    if (loaded && map) applyTurning(map, locked);
  });

  $effect(() => {
    if (!active) markerLoader.stop();
    else if (loaded) untrack(loadPinPictures);
  });

  // A selection made elsewhere (the list) leaves the popover describing stale content.
  $effect(() => {
    void selectedId;
    untrack(() => (stack = null));
  });

  // The selected photo leads the layout, so it has a pin of its own at its own place.
  $effect(() => {
    void selectedId;
    if (loaded) untrack(() => {
      laid = { key: '', pins: [] };
      updatePins();
      renderPins();
    });
  });

  /** Only located points are here, so an unlocated photo's id leaves the camera where it is. */
  /**
   * The camera this moment, read from the map rather than from the last reported view, so a
   * print never uses a view the map has already left. Null until this map has loaded.
   */
  export function camera(): CameraState | null {
    if (!map || !loaded) return null;
    const b = map.getBounds();
    const turned = Math.abs(map.getBearing()) > 1e-9;
    const box = map.getContainer();
    const c = map.getCenter();
    return {
      // A still map that has yet to settle would be published, then moved, then published again.
      moving: map.isMoving() || (embedShown !== null && embedSettling),
      bearing: map.getBearing(),
      pitch: map.getPitch(),
      bounds: turned
        ? uprightBounds({ lng: c.lng, lat: c.lat, zoom: map.getZoom(), width: box.clientWidth, height: box.clientHeight })
        : { west: b.getWest(), south: b.getSouth(), east: b.getEast(), north: b.getNorth() },
    };
  }

  /** A camera move the person asked for ends a picture timing run first, which then leaves the camera alone. */
  const personMoves = () => pictureRun?.stop('You moved the map while the test was running.', true);

  export function flyTo(id: number) {
    personMoves();
    const a = points.find((x) => x.id === id);
    // A set time, however far: MapLibre's own pace takes seconds across a state.
    if (a && map) map.flyTo({ center: [a.lon, a.lat], zoom: Math.max(map.getZoom(), 15), duration: MOVE_MS });
  }

  /** Frames a box without turning the map back to north. */
  function fitBox(box: [[number, number], [number, number]], padding = 48) {
    map?.fitBounds(box, { padding, maxZoom: 15, bearing: map.getBearing() });
  }

  /** Frames the camera on a box; resizes first because the map may have been hidden behind another screen. */
  export function frameBox(box: [[number, number], [number, number]]) {
    personMoves();
    if (!map) return;
    map.resize();
    fitBox(box);
  }

  /** One zoom step in or out, for the Publish view's own buttons. */
  export function zoomBy(step: 1 | -1) {
    personMoves();
    if (step > 0) map?.zoomIn();
    else map?.zoomOut();
  }

  /** Frames every photo on the map now. */
  export function fitPoints() {
    personMoves();
    if (points.length > 0) fitBox(dataBounds(points), 24);
  }

  /** Why the map can't be turned now, or null when it can. */
  export function turnWhyNot(): string | null {
    return turnLocked;
  }

  /** Turns the map by `step` degrees, or back to north up when `step` is null. */
  export function turnBy(step: number | null) {
    if (map) turnTo(step === null ? 0 : map.getBearing() + step, true);
  }

  /** Takes the map's new size now, then shows a box in the whole of it at once, turned to `to`. */
  export function fitView(b: Bounds, to = 0) {
    if (!map) return;
    map.resize();
    embedNudged = false;
    if (Math.abs(to) < 1e-9) {
      map.fitBounds([[b.west, b.south], [b.east, b.north]], { padding: 0, duration: 0 });
      return;
    }
    // MapLibre would zoom out to hold the box's corners; the turned page wants the box's own size.
    const box = map.getContainer();
    const f = frameFor(b, box.clientWidth, box.clientHeight);
    map.jumpTo({ center: [f.lng, f.lat], zoom: f.zoom, bearing: to });
  }

  /** Keeps the view as it is now; the returned function puts it back. */
  export function keepView(): () => void {
    if (!map) return () => {};
    const m = map;
    const view = { center: m.getCenter(), zoom: m.getZoom(), bearing: m.getBearing() };
    return () => {
      m.resize();
      m.jumpTo(view);
    };
  }

  /** Takes the map's new size now, rather than at the next look at its box. */
  export function resize() {
    map?.resize();
  }

  /** What the print areas overlay needs from this map; null until the map exists. */
  export function areaHost(): AreaHost | null {
    if (!map) return null;
    const m = map;
    return {
      project: (lon, lat) => {
        const p = m.project([lon, lat]);
        return { x: p.x, y: p.y };
      },
      unproject: (x, y) => {
        const l = m.unproject([x, y]);
        return { lon: l.lng, lat: l.lat };
      },
      centerLon: () => m.getCenter().lng,
      moving: () => m.isMoving(),
      level: () => Math.abs(m.getBearing()) < 1e-9 && Math.abs(m.getPitch()) < 1e-9,
      makeLevel: () => m.easeTo({ bearing: 0, pitch: 0 }),
      onview: (cb) => {
        m.on('move', cb);
        m.on('resize', cb);
        return () => {
          m.off('move', cb);
          m.off('resize', cb);
        };
      },
    };
  }

  /** True once the map has stayed settled for two frames (no motion, nothing loading); false on timeout. */
  export async function settled(timeoutMs = 5000): Promise<boolean> {
    if (!map) return false;
    const m = map;
    const end = performance.now() + timeoutMs;
    let stable = 0;
    while (performance.now() < end) {
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      stable = m.loaded() && !m.isMoving() ? stable + 1 : 0;
      if (stable >= 2) return true;
    }
    return false;
  }

  /** Resolves when the map next settles after a data change, or with false after `timeoutMs`. */
  export function whenIdle(timeoutMs = 5000): Promise<boolean> {
    return new Promise((resolve) => {
      if (!map) return resolve(false);
      const m = map;
      const timer = setTimeout(() => {
        m.off('idle', done);
        resolve(false);
      }, timeoutMs);
      const done = () => {
        clearTimeout(timer);
        resolve(true);
      };
      m.once('idle', done);
    });
  }

  /** Images decoded for the picture timing run, by the address they were decoded from. */
  const decoded = new WeakMap<HTMLImageElement, { src: string; state: 'pending' | 'done' | 'failed' }>();

  /** 'done' once the picture's current image has loaded and decoded; starts the decode if needed. */
  function imageState(img: HTMLImageElement): 'pending' | 'done' | 'failed' {
    const known = decoded.get(img);
    if (known && known.src === img.src) return known.state;
    if (!img.complete) return 'pending';
    if (img.naturalWidth === 0) return 'failed';
    const entry = { src: img.src, state: 'pending' as 'pending' | 'done' | 'failed' };
    decoded.set(img, entry);
    img.decode().then(
      () => (entry.state = 'done'),
      () => (entry.state = 'failed'),
    );
    return 'pending';
  }

  /**
   * A diagnostic: short moves around the current view, timing from each stop the map reports to
   * the first animation frame where every chosen picture is drawn with its image decoded. See
   * pictureTiming.ts for what stops it and what it puts back.
   */
  export async function timePictures(): Promise<PictureTimingOutcome> {
    if (!map) return { ok: false, reason: 'The map is not ready.', byPerson: false };
    if (pictureRun) return { ok: false, reason: 'A timing test is already running.', byPerson: false };
    const m = map;
    const w = container.clientWidth;
    const h = container.clientHeight;
    const home = { center: m.getCenter(), zoom: m.getZoom() };
    const at = (dx: number, dy: number, dz: number) => ({ center: m.unproject([w / 2 + dx, h / 2 + dy]), zoom: home.zoom + dz });
    // A pan right, a pan down and in, a pan up-left and out, and home: every move changes the camera.
    const places = [at(w * 0.25, 0, 0), at(w * 0.25, h * 0.2, 0.5), at(-w * 0.2, -h * 0.15, -0.5), home];
    const timing = startPictureTiming({
      map: m,
      home,
      places,
      now: () => performance.now(),
      lastStopAt: () => lastStopAt,
      pictures: () => {
        let ready = 0;
        let missing = 0;
        const shownPins = pinLayer.shown;
        for (const pin of shownPins) {
          const img = pinLayer.entry(pin.id)!.img;
          const state = img.hidden ? null : imageState(img);
          if (state === 'done') ready++;
          else if (state === 'failed' || markerLoader.isMissing({ id: pin.id, rev: pin.members[0].rev })) missing++;
        }
        return { chosen: shownPins.length, ready, missing };
      },
      reads: () => markerLoader.reads,
      hidden: () => document.hidden || container.clientWidth === 0 || container.clientHeight === 0,
      hoverOpen: () => thumbs.foregroundActive,
      onInput: (fn) => {
        const types = ['pointerdown', 'wheel', 'keydown', 'touchstart'] as const;
        for (const t of types) container.addEventListener(t, fn, { capture: true });
        return () => {
          for (const t of types) container.removeEventListener(t, fn, { capture: true });
        };
      },
      live: () => map === m,
      requestFrame: (fn) => {
        const id = requestAnimationFrame(fn);
        return () => cancelAnimationFrame(id);
      },
      setTimer: (fn, ms) => {
        const id = setTimeout(fn, ms);
        return () => clearTimeout(id);
      },
    });
    pictureRun = timing.run;
    try {
      return await timing.done;
    } finally {
      if (pictureRun === timing.run) pictureRun = null;
    }
  }

  /** Scripted pan/zoom for a fixed time; returns render-to-render frame intervals in ms. */
  export async function runBench(seconds = 5) {
    if (!map) return { frames: 0, p50Ms: 0, p95Ms: 0, maxMs: 0 };
    const m = map;
    const intervals: number[] = [];
    let last = 0;
    const onRender = () => {
      const t = performance.now();
      if (last) intervals.push(t - last);
      last = t;
    };
    const home = { center: m.getCenter(), zoom: m.getZoom() };
    m.on('render', onRender);
    const start = performance.now();
    await new Promise<void>((resolve) => {
      const step = () => {
        const t = (performance.now() - start) / 1000;
        if (t >= seconds) return resolve();
        m.jumpTo({
          center: [10 + 60 * Math.sin(t * 0.8), 30 + 15 * Math.sin(t * 0.5)],
          zoom: 2 + 2.5 * (1 + Math.sin(t * 1.3)),
        });
        requestAnimationFrame(step);
      };
      requestAnimationFrame(step);
    });
    m.off('render', onRender);
    m.jumpTo(home);
    return {
      frames: intervals.length,
      p50Ms: percentile(intervals, 50),
      p95Ms: percentile(intervals, 95),
      maxMs: Math.max(0, ...intervals),
    };
  }
</script>

<svelte:window onmessage={embedMessage} onkeydown={(e) => {
    if (e.key !== 'Escape') return;
    tracker.dismiss();
    clusterTracker.dismiss();
  }} />
{#if embedPages.length > 0}
  <div class="embed" aria-hidden="true" bind:this={embedBox}>
    {#each embedPages as page (page.key)}
      <iframe
        title="Google map under the photos"
        name={page.live ? 'pm-live' : undefined}
        src={page.src}
        class:loading={!page.ready}
        class:ahead={!page.ready && captureNote !== null}
        style="left: -{page.cut}px; top: -{EMBED_TOP_CUT}px; width: calc(100% + {page.cut}px); height: calc(100% + {EMBED_TOP_CUT}px); {!page.ready && captureNote !== null ? '' : pageStyle(page, cameraTick)}"
        sandbox="allow-scripts allow-same-origin"
        referrerpolicy="no-referrer"
        tabindex="-1"
        onload={() => embedLoaded(page.key)}
      ></iframe>
    {/each}
  </div>
{/if}
<div
  class="map"
  bind:this={container}
  bind:clientWidth={mapWidth}
  role="region"
  aria-label={label}
  onpointerovercapture={notePointer}
  onpointermovecapture={notePointer}
  onpointermove={hintPointer}
  onpointerdown={hintPointer}
  onpointerleave={hintPointer}
  use:twist
></div>
<MapControls {bearing} locked={turnLocked} onzoom={zoomBy} onturn={turnTo} />
{#if termsHint(cameraTick)}
  {@const terms = termsHint(cameraTick)!}
  <!-- Above the app's map, so pointing at Google's Terms link shows why it does nothing. -->
  <div class="dead-hints" aria-hidden="true" bind:this={hintsBox}>
    <div
      use:tooltip={TERMS_HINT}
      style="left: {terms.left}px; bottom: {terms.bottom}px; width: {terms.width}px; height: {terms.height}px;"
    ></div>
  </div>
{/if}
{#if captureNote}
  <p class="capture-note" role="status">{captureNote}</p>
{/if}
{#if online}
  <select
    class="basemap"
    aria-label="Online map"
    value={shown}
    onchange={(e) => onbasemap(e.currentTarget.value as Basemap)}
  >
    {#each basemapChoices(custom, keys) as b (b.id)}
      {@const allowed = permits(scope, b.id)}
      <option value={b.id} disabled={!allowed}>{allowed ? b.label : `${b.label} (allow in Settings)`}</option>
    {/each}
  </select>
  <!-- Google's own credit is on its map, so the app adds none of its own over it. -->
  {#if !credit.embed || keyProblem || onlineProblem || noImagery || linkProblem}
  <div class="credit" class:top={credit.embed}>
    {#if keyProblem ?? onlineProblem}
      <p role="status">{keyProblem ?? onlineProblem}</p>
    {:else if noImagery}
      <p role="status">{noImagery}</p>
    {/if}
    {#if linkProblem}
      <p role="status">{linkProblem}</p>
    {/if}
    {#if shown === 'osm'}
      <p class="links">
        ©
        <button type="button" class="credit-link" onclick={openCredit}
          >OpenStreetMap contributors</button
        >
      </p>
    {:else if keyedService(shown) === 'maptiler'}
      <p class="links maptiler">
        <button type="button" class="credit-link" onclick={openMaptiler} aria-label="MapTiler (opens maptiler.com)">
          {#if maptilerLogo}<img src={maptilerLogo} alt="MapTiler" height="18" />{:else}MapTiler{/if}
        </button>
        ©
        <button type="button" class="credit-link" onclick={openMaptiler}>MapTiler</button>
        ©
        <button type="button" class="credit-link" onclick={openCredit}>OpenStreetMap contributors</button>
      </p>
    {:else if !credit.embed}
      {#key shown}<MapCredit full={credit.credit} short={credit.short} />{/key}
    {/if}
  </div>
  {/if}
{/if}
{#if hover && !stack}
  <HoverPreview
    cache={thumbs}
    id={hover.p.id}
    rev={hover.p.rev}
    label={hover.p.label}
    shared={hover.shared}
    x={hover.x}
    y={hover.y}
    below={hover.below}
    aim={hover.aim}
    onshown={(id, cached, at) => hoverTiming.shown(id, cached, at)}
    onnone={(id) => hoverTiming.none(id)}
  />
{/if}
{#if clusterCard && !stack}
  <ClusterPreview
    cache={thumbs}
    items={clusterCard.items}
    count={clusterCard.count}
    x={clusterCard.x}
    y={clusterCard.y}
    below={clusterCard.below}
    aim={clusterCard.aim}
  />
{/if}
{#if stack}
  <StackPopover
    items={stack.items}
    x={stack.x}
    y={stack.y}
    {selectedId}
    below={stack.below}
    aim={stack.aim}
    onpick={(id) => {
      onselect(id);
      closeStack();
    }}
    onclose={closeStack}
  />
{/if}
{#if failure}
  <div class="failure" role="alert">
    <p><strong>The map could not start.</strong></p>
    <p>{failure}</p>
  </div>
{/if}

<style>
  .map {
    position: absolute;
    inset: 0;
  }
  .credit {
    position: absolute;
    right: var(--space-2);
    bottom: var(--space-2);
    padding: 0 var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-credit-bg);
    color: var(--color-text);
    font-size: var(--text-xs);
    text-align: right;
    /* A small corner label of one line: it never comes nearer a side than it is to the bottom. */
    max-width: min(60%, 26rem);
    z-index: 1;
  }
  .credit:has(:global(.open)) {
    max-width: calc(100% - var(--space-2) * 2);
  }
  .credit p {
    margin: 0;
  }
  /* The link credits. MapCredit's line scrolls inside itself, so its button's target is not clipped. */
  .credit p.links {
    font-size: var(--text-credit);
    line-height: 1.3;
    white-space: nowrap;
    overflow-x: auto;
  }
  /* Over the Google page, the app's credit stays clear of Google's own credit along the bottom. */
  .credit.top {
    top: calc(var(--space-2) * 2 + 1.75rem);
    bottom: auto;
  }
  .maptiler img {
    vertical-align: middle;
  }
  .embed {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  .embed iframe {
    position: absolute;
    /* Taller and wider than the map, shifted up and left (sizes set on the element from
       embedCover): the top and left strips are clipped by .embed, and the bottom and right edges
       (with Google's logo and copyright) stay exactly on the map's. */
    border: 0;
    transform-origin: center;
    /* The app's map on top takes every click and gesture; Google's page only shows the imagery. */
    pointer-events: none;
  }
  .dead-hints {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  /* The hints take no pointer events, so a drag that starts on one still pans the map; the map's
     own pointer moves open them (see `hintPointer`). */
  .dead-hints > div {
    position: absolute;
    pointer-events: none;
  }
  .embed iframe.loading {
    visibility: hidden;
  }
  /*
   * While Google's map is captured for a print, the window shows nothing but Google's map and the
   * note above it, so the pictures hold no buttons, panels, photos or drawings.
   */
  :global(html.pm-capturing body *) {
    visibility: hidden !important;
  }
  :global(html.pm-capturing) .embed,
  :global(html.pm-capturing) .embed iframe:not(.loading),
  :global(html.pm-capturing) .capture-note {
    visibility: visible !important;
  }
  /* A page for a later picture: see-through rather than hidden, so the web view keeps drawing it. */
  :global(html.pm-capturing) .embed iframe.ahead {
    visibility: visible !important;
    opacity: 0;
  }
  .capture-note {
    position: absolute;
    top: var(--space-2);
    left: 50%;
    transform: translateX(-50%);
    z-index: 2;
    margin: 0;
    max-width: 80%;
    padding: var(--space-1) var(--space-2);
    background: var(--color-surface);
    border-radius: var(--radius-control);
    font-size: var(--text-xs);
  }
  .basemap {
    position: absolute;
    top: var(--space-2);
    right: var(--space-2);
    z-index: 1;
    font-size: var(--text-xs);
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background-color: var(--color-card);
    color: var(--color-text);
  }
  .credit-link {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
  .failure {
    position: absolute;
    inset: var(--space-card-pad);
    display: grid;
    place-content: center;
    text-align: center;
    color: var(--color-danger);
  }
  /* A photo pin: the picture in a frame, with a pointer down to the place. MapLibre owns the
     element's transform and position, so the look is all on its children. */
  :global(.pm-pin) {
    --pin: calc(3.5rem * var(--pin-scale, 1));
    cursor: pointer;
    width: var(--pin);
    height: calc(var(--pin) + 7px);
    filter: var(--shadow-bubble);
  }
  :global(.pm-pin-frame) {
    position: relative;
    width: var(--pin);
    height: var(--pin);
    padding: 3px;
    border-radius: var(--radius-control);
    background: var(--color-pin-frame);
    animation: pm-pin-in 150ms ease-out;
  }
  :global(.pm-pin-frame::after) {
    content: '';
    position: absolute;
    left: 50%;
    top: 100%;
    transform: translateX(-50%);
    border: 7px solid transparent;
    border-bottom: 0;
    border-top-color: var(--color-pin-frame);
  }
  :global(.pm-pin img) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: 3px;
  }
  :global(.pm-pin.selected .pm-pin-frame) {
    background: var(--color-accent);
  }
  :global(.pm-pin.selected .pm-pin-frame::after) {
    border-top-color: var(--color-accent);
  }
  /* The number of photos, in the picture's lower left corner, as in Photos on a Mac. */
  :global(.pm-pin-count) {
    position: absolute;
    left: 5px;
    bottom: 5px;
    min-width: 1.25rem;
    padding: 0 var(--space-1);
    border-radius: var(--radius-control);
    background: var(--color-accent);
    color: var(--color-on-accent);
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: 1.25rem;
    text-align: center;
  }
  :global(.pm-pin.leaving) {
    pointer-events: none;
    opacity: 0;
    transition: opacity 150ms ease-in;
  }
  @keyframes -global-pm-pin-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.pm-pin-frame) {
      animation: none;
    }
  }
</style>
