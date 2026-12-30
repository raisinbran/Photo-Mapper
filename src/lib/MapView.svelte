<script lang="ts">
  import {
    Map as MapLibreMap,
    Marker,
    addProtocol,
    setWorkerUrl,
    type GeoJSONSource,
    type MapLayerMouseEvent,
    type MapMouseEvent,
  } from 'maplibre-gl';
  import 'maplibre-gl/dist/maplibre-gl.css';
  import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url';
  import { onMount, untrack } from 'svelte';
  import { EMBED_TOP_CUT, TERMS_HINT, leftCut, termsLink, termsPlace, type TermsPlace } from './embedCover';
  import { tooltip } from './tooltip';
  import MapControls from './MapControls.svelte';
  import { wrapBearing } from './turn';
  import { percentile, pointBounds, type Bounds, type Located } from './geo';
  import MapCredit from './MapCredit.svelte';
  import { api } from './api';
  import { ThumbCache } from './thumbCache';
  import type { PictureRun, PictureTimingOutcome } from './pictureBench';
  import { startPictureTiming } from './pictureTiming';
  import { loadForMarker, MarkerLoader, nearestCopy } from './thumbMarkers';
  import { coversSpot, newLayout, pinOrder, pinStep, restack, splitZoom, type Layout, type Pin } from './pins';
  import { buildPinElement, fillPinElement, PinLayer, type PinEntry } from './pinLayer';
  import { drawingBounds, drawingsKey, shouldFrameDrawings,
    nextFrameState, type FrameState, type MapDrawing } from './drawings';
  import { createStartGuard } from './mapStart';
  import { basemapGroups, basemapInfo, embedLat, embedCorner, EMBED_GRID, embedView, embedViewAt, googleMaxZoom, keyedService, labelsUrl, layerIsCurrent, parseTileUrl, permits, shownBasemap as shownFor,
    tileTrouble, TILE_SCHEME, tileUrl, type Basemap, type CustomImagery, type GoogleMap, type MapKeys, type OnlineScope } from './online';
  import type { CameraState } from './printJob';
  import { frameFor, uprightBounds } from './printJob';
  import type { AreaHost } from './printAreas';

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
    /** A click on a pin: all the photos it stands for, and the one in front. */
    onpin: (ids: number[], lead: number) => void;
    /** A click on the map beside every pin. */
    onbaremap: () => void;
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
  let { points, frame, selectedId, onselect, onpin, onbaremap, onbounds, onmoving, onready, onstart, scope, basemap, onbasemap, custom, keys, keyVersion = 0, drawings, label, pinScale = 1, active = true, turnable = true }: Props =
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
   * picked. Each view is built for one corner of a privacy grid (`embedCorner`) and one whole zoom
   * step, at or below the map's, and loaded twice (`src-tauri/google-frame.js`). The frame with
   * Google's map alone is shifted and magnified here, to lie under the app's map, so the app's map
   * never moves or zooms by itself (owner, 2026-12-29) and Google is told nothing about where
   * inside the grid cell the view is. The frame with Google's logo and credit lies still on top,
   * its bottom and right edges on the map's, so both stay where and as large as Google drew them.
   * The pages are larger than the map at the top and left, by the strips that hide the "Open in
   * Maps" card and layers button (see `leftCut`) and one grid cell for the shift; their size never
   * depends on where the view is. A view whose two pages do not say they were split is not shown.
   * A print pictures pages of its own (`src/googleView.ts`).
   */
  type EmbedPage = { key: number; src: string; lng: number; lat: number; zoom: number; cut: number; top: number; size: string; ready: boolean; answered?: ('map' | 'credit')[]; terms?: TermsPlace | null };
  let embedPages = $state<EmbedPage[]>([]);
  let embedKey = 0;
  /** Waits for a window resize to settle before Google's page is reloaded for the new size. */
  let embedResizeTimer: ReturnType<typeof setTimeout> | undefined;
  /** The map's width, for the hint over Google's Terms link. */
  let mapWidth = $state(0);
  let embedTimer: ReturnType<typeof setTimeout> | undefined;
  /** Google's page could not be lined up with the app's map. */
  let embedProblem = $state<string | null>(null);
  /** How long a loaded page has to say it can be lined up. */
  const EMBED_ANSWER_MS = 8000;
  /** Zoom steps past Google's deepest page that its map is magnified, as Google's own site does. */
  const EMBED_MAGNIFY = 3;
  /** The deepest zoom MapLibre allows by default; restored when Google is no longer shown. */
  const DEFAULT_MAX_ZOOM = 22;

  /**
   * The map pixel under the centre of a page cut by `cut` on its left and `top` at its top: the page
   * is wider and taller than the map by those strips, so it sits half of each left and high.
   */
  function embedCentrePx(cut: number, top: number): [number, number] {
    return [container.clientWidth / 2 - cut / 2, container.clientHeight / 2 - top / 2];
  }

  /** Shifts and magnifies each frame of Google's map to lie under the app's map. */
  function placePages() {
    if (!map || !embedBox) return;
    for (const page of embedPages) {
      const frame = embedBox.querySelector<HTMLIFrameElement>(`[data-page="${page.key}"].under`);
      if (!frame) continue;
      // The copy of the page's centre nearest the camera, so panning across the 180° meridian
      // does not throw the page a whole world away.
      const lng = page.lng + 360 * Math.round((map.getCenter().lng - page.lng) / 360);
      const p = map.project([lng, page.lat]);
      const [cx, cy] = embedCentrePx(page.cut, page.top);
      frame.style.transform = `translate(${p.x - cx}px, ${p.y - cy}px) scale(${2 ** (map.getZoom() - page.zoom)})`;
    }
  }

  $effect(() => {
    void embedPages;
    untrack(placePages);
  });

  /** The frames of Google's pages, two for each of `embedPages`. */
  let embedBox = $state<HTMLDivElement | null>(null);

  /** Google's page says it was split, and where its Terms link sits; other windows are ignored. */
  function embedMessage(e: MessageEvent) {
    if (e.origin !== 'https://www.google.com' || !embedBox) return;
    const frame = [...embedBox.querySelectorAll('iframe')].find((f) => f.contentWindow === e.source);
    const page = embedPages.find((p) => String(p.key) === frame?.dataset.page);
    if (!frame || !page) return;
    if ((e.data as { pmReady?: unknown } | null)?.pmReady === true) pageAnswered(page.key, frame.classList.contains('under') ? 'map' : 'credit');
    else if (!frame.classList.contains('under')) page.terms = termsPlace(e.data);
  }

  /** Where the hint over Google's Terms link goes, or null until a page has said. */
  function termsHint() {
    const at = embedPages.find((p) => p.ready)?.terms;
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

  /** After a move while Google is shown: load the page for this view. The map is left where it is. */
  function embedAfterMove() {
    // A resize's delayed call can land while the camera is still travelling; its end calls this again.
    if (!map || !embedShown || map.isMoving()) return;
    // Google's page is centred no nearer the poles than GOOGLE_MAX_LAT; the map follows it there,
    // so the page and everything drawn over it share one centre.
    const centre = map.getCenter();
    if (Math.abs(centre.lat - embedLat(centre.lat)) > 1e-6) {
      map.jumpTo({ center: [centre.lng, embedLat(centre.lat)] });
      return;
    }
    clearTimeout(embedTimer);
    embedTimer = setTimeout(loadEmbedPage, 250);
  }

  /** Google's page for the view the map shows now, and the centre and zoom it was made for. */
  function embedFor(which: GoogleMap, m: MapLibreMap) {
    const zoom = Math.max(0, Math.min(googleMaxZoom(which), Math.floor(m.getZoom() + 1e-6)));
    const cut = leftCut(container.clientWidth) + EMBED_GRID;
    const top = EMBED_TOP_CUT + EMBED_GRID;
    const under = m.unproject(embedCentrePx(cut, top)).wrap();
    const c = embedCorner(under.lat, under.lng, zoom);
    return { ...embedView(which, c.lat, c.lng, zoom), cut, top, size: mapSize() };
  }

  function mapSize(): string {
    return `${container.clientWidth}x${container.clientHeight}`;
  }

  /**
   * Whether a page was made for this view. A resize can leave the address unchanged, so the page
   * also has to match the strip cut off it and the map it is drawn for.
   */
  function samePage(p: EmbedPage, want: Pick<EmbedPage, 'src' | 'cut' | 'top' | 'size'>): boolean {
    return p.src === want.src && p.cut === want.cut && p.top === want.top && p.size === want.size;
  }

  function loadEmbedPage() {
    if (!map || !embedShown) return;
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

  /** A loaded page that has not answered in time is dropped, and the person is told. */
  function embedLoaded(key: number, part: 'map' | 'credit', frame: HTMLIFrameElement) {
    const cutLeft = embedPages.find((p) => p.key === key)?.cut;
    // Where Google mirrors its links row, the strip cut off the left has to be kept clear of it.
    if (part === 'credit') frame.contentWindow?.postMessage({ pmCut: cutLeft }, 'https://www.google.com');
    setTimeout(() => {
      const page = embedPages.find((p) => p.key === key);
      if (!page || page.answered?.includes(part)) return;
      embedPages = embedPages.filter((p) => p.key !== key);
      embedProblem = "Google's map can't be lined up with your photos right now. Pick another map.";
    }, EMBED_ANSWER_MS);
  }

  /** A view whose two pages answered waits a moment for its imagery to draw, then replaces the one on screen. */
  function pageAnswered(key: number, part: 'map' | 'credit') {
    let both = false;
    embedPages = embedPages.map((p) => {
      if (p.key !== key) return p;
      const answered = [...new Set([...(p.answered ?? []), part])];
      both = answered.length === 2;
      return { ...p, answered };
    });
    if (!both) return;
    embedProblem = null;
    setTimeout(() => {
      const page = embedPages.find((p) => p.key === key);
      // A newer page may be loading by now; it stays.
      if (page) embedPages = [{ ...page, ready: true }, ...embedPages.filter((p) => !p.ready && p.key > key)];
    }, 400);
  }

  /** Which Google map is shown under the app's map, or null. */
  let embedShown: GoogleMap | null = null;
  /** Degrees the map is turned, for the compass. */
  let bearing = $state(0);
  const GOOGLE_NO_TURN = "Nonfunctional: to turn the map, pick one that isn't Google's.";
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
    embedProblem = null;
    if (which && map.getBearing() !== 0) map.jumpTo({ bearing: 0 });
    clearTimeout(embedTimer);
    embedPages = [];
    // The app's own background would hide the page underneath; the map's camera keeps whole
    // zoom steps so the page lines up with the photos and drawings drawn over it.
    map.setPaintProperty('background', 'background-opacity', which ? 0 : 1);
    map.setMaxZoom(which ? googleMaxZoom(which) + EMBED_MAGNIFY : DEFAULT_MAX_ZOOM);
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
  /** How long a move to a photo or a group takes. */
  const MOVE_MS = 500;
  // Room for a picture on every pin in sight.
  const thumbs = new ThumbCache((id) => api.thumbnail(id), 600);
  /** A pin's picture with its frame, in rem at size 1, and the pointer under it in px. */
  const PIN_REM = 3.5;
  /** How long a pin takes to fade away, as its CSS transition does; timed from Photos on a Mac. */
  const PIN_FADE_OUT_MS = 250;
  /** The pointer under a pin, as `--pin-tail` sizes it. */
  const pinTail = (size: number) => Math.max(9, size * 0.18);
  const pinSize = () => {
    const root = parseFloat(getComputedStyle(document.documentElement).fontSize);
    return (Number.isFinite(root) && root > 0 ? root : 16) * PIN_REM * pinScale;
  };
  const pinHeight = () => pinSize() + pinTail(pinSize());

  /** Where the pointer went down, to tell a click on a pin from a drag that starts on one. */
  let pressedAt: { x: number; y: number } | null = null;

  /** A click picks the pin and hands over its photos; the map stays where it is (owner, 2026-12-29). */
  function openPin(id: number) {
    const pin = pinLayer.pin(id);
    if (!map || !pin) return;
    spotDismissed = false;
    onpin(pin.members.map((p) => p.id), id);
  }

  /** A double click zooms in: far enough to part a pin's photos, where zooming can. */
  function zoomToPin(id: number) {
    const pin = pinLayer.pin(id);
    if (!map || !pin) return;
    const split = pin.members.length > 1
      ? splitZoom(pin.members, { zoom: map.getZoom(), bearing: map.getBearing(), size: pinSize() }, map.getMaxZoom())
      : null;
    const lons = pin.members.map((p) => nearestCopy(p.lon, pin.lon));
    const lats = pin.members.map((p) => p.lat);
    personMoves();
    map.easeTo({
      center: [(Math.min(...lons) + Math.max(...lons)) / 2, (Math.min(...lats) + Math.max(...lats)) / 2],
      // A hair past the split, so a move that ends a rounding short of it still parts the pins.
      zoom: split === null ? Math.min(map.getMaxZoom(), Math.max(map.getZoom() + 2, 17)) : Math.min(map.getMaxZoom(), split + 1e-6),
      duration: MOVE_MS,
    });
  }

  type MapPin = PinEntry & { marker: Marker };
  const pinLayer = new PinLayer<MapPin>({
    create(pin) {
      const entry = buildPinElement() as MapPin;
      const id = pin.id;
      entry.el.addEventListener('pointerenter', () => {
        pointedPin = id;
        clearSpot();
      });
      entry.el.addEventListener('pointerleave', () => {
        if (pointedPin === id) pointedPin = null;
        clearSpot();
      });
      entry.el.addEventListener('focus', () => {
        pointedPin = id;
        holdTabStop(id);
        clearSpot();
      });
      entry.el.addEventListener('blur', () => {
        if (pointedPin === id) pointedPin = null;
        clearSpot();
      });
      // Arrows move among the pins, Enter does what a click does and Shift+Enter a double click.
      entry.el.addEventListener('keydown', (e) => {
        const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
        if (step === 0 && e.key !== 'Enter' && e.key !== ' ') return;
        // Kept from the map, whose arrows would pan it.
        e.preventDefault();
        e.stopPropagation();
        if (step !== 0) {
          const order = pinsInOrder();
          const next = order[(order.findIndex((p) => p.id === id) + step + order.length) % order.length];
          if (next) pinLayer.entry(next.id)!.el.focus({ preventScroll: true });
          return;
        }
        openPin(id);
        if (e.shiftKey && e.key === 'Enter') zoomToPin(id);
      });
      entry.el.addEventListener('pointerdown', (e) => (pressedAt = { x: e.clientX, y: e.clientY }));
      entry.el.addEventListener('click', (e) => {
        // The map's own click handling must not also run for this click.
        e.stopPropagation();
        if (pressedAt && Math.hypot(e.clientX - pressedAt.x, e.clientY - pressedAt.y) > 4) return;
        // The second click of a double click: the first has picked the pin already.
        if (e.detail > 1) zoomToPin(id);
        else openPin(id);
      });
      // Kept from the map, whose own double click would zoom a second time.
      entry.el.addEventListener('dblclick', (e) => e.stopPropagation());
      entry.marker = new Marker({ element: entry.el, anchor: 'bottom' }).setLngLat([pin.lon, pin.lat]).addTo(map!);
      fill(entry, pin);
      return entry;
    },
    update(e, pin) {
      e.marker.setLngLat([pin.lon, pin.lat]);
      fill(e, pin);
    },
    remove(e) {
      // Fades where it stands, under the pins that stay; it takes no pointer meanwhile.
      e.el.classList.add('leaving');
      // A pin that goes takes no focus; the one that replaces it gets it (`settleTabStop`).
      if (document.activeElement === e.el) refocus = true;
      e.el.tabIndex = -1;
      e.el.setAttribute('aria-hidden', 'true');
      e.el.style.zIndex = '0';
      const marker = e.marker;
      setTimeout(() => marker.remove(), PIN_FADE_OUT_MS);
    },
  });

  /** The pin Tab reaches, and whether the focused one has just gone. */
  let tabStop: number | null = null;
  let refocus = false;

  /** The pins in sight, top to bottom and then left to right. */
  function pinsInOrder(): Pin[] {
    if (!map) return [];
    const centreLon = map.getCenter().lng;
    const w = container.clientWidth;
    const h = container.clientHeight;
    return pinLayer.shown
      .map((pin) => ({ pin, at: map!.project([nearestCopy(pin.lon, centreLon), pin.lat]) }))
      .filter(({ at }) => at.x >= 0 && at.x <= w && at.y >= 0 && at.y <= h)
      .sort((a, b) => a.at.y - b.at.y || a.at.x - b.at.x)
      .map(({ pin }) => pin);
  }

  function holdTabStop(id: number) {
    tabStop = id;
    for (const pin of pinLayer.shown) pinLayer.entry(pin.id)!.el.tabIndex = pin.id === id ? 0 : -1;
  }

  /** Leaves exactly one pin in sight for Tab: the last one focused, else the selected photo's. */
  function settleTabStop() {
    const order = pinsInOrder();
    const next =
      order.find((p) => p.id === tabStop) ??
      order.find((p) => p.members.some((m) => m.id === selectedId)) ??
      order[0];
    // Settled now or not at all: focus must not be taken back once the user is elsewhere.
    // A focused pin can leave the viewport while still drawn in the layout margin.
    const takeFocus =
      refocus ||
      (tabStop !== null && tabStop !== next?.id && pinLayer.entry(tabStop)?.el === document.activeElement);
    refocus = false;
    if (!next) {
      // Every pin still drawn is off screen, so Tab reaches none, and a pin that has gone lets go.
      for (const pin of pinLayer.shown) pinLayer.entry(pin.id)!.el.tabIndex = -1;
      if (takeFocus) (document.activeElement as HTMLElement | null)?.blur();
      return;
    }
    holdTabStop(next.id);
    if (takeFocus) pinLayer.entry(next.id)!.el.focus({ preventScroll: true });
  }

  /** The pin the pointer is on. */
  let pointedPin: number | null = null;
  /** True after a click on the bare map: the selected photo's spot is no longer held clear. */
  let spotDismissed = false;

  /**
   * Turns see-through every pin that covers the ground at one pin's pointer tip, so the place shows:
   * the pin under the pointer, or else the selected photo's (owner, 2026-12-29).
   */
  function clearSpot() {
    if (!map) return;
    const shown = pinLayer.shown;
    const target =
      shown.find((p) => p.id === pointedPin) ??
      (spotDismissed ? undefined : shown.find((p) => p.members.some((m) => m.id === selectedId)));
    const size = pinSize();
    const centreLon = map.getCenter().lng;
    const tipOf = (p: Pin) => map!.project([nearestCopy(p.lon, centreLon), p.lat]);
    const spot = target && tipOf(target);
    for (const pin of shown) {
      const el = pinLayer.entry(pin.id)!.el;
      el.classList.toggle('target', pin === target);
      el.classList.toggle(
        'faded',
        spot !== undefined && pin !== target && coversSpot(tipOf(pin), spot, size, pinTail(size), Math.max(24, size / 2)),
      );
    }
  }

  function fill(e: MapPin, pin: Pin) {
    const p = pin.members[0];
    fillPinElement(e, pin, thumbs.peek(p.id, p.rev), selectedId);
    e.el.style.zIndex = String(pin.front);
  }

  /** Every pin for the view's zoom and turn; only those in sight get an element. */
  let laid: (Layout & { key: string }) | null = null;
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
      laid = null;
    }
    const step = pinStep(map.getZoom(), map.getBearing());
    const size = pinSize();
    const key = `${step.zoom} ${step.bearing} ${size}`;
    const relaid = laid?.key !== key;
    if (!laid || relaid) laid = { key, ...newLayout(ordered, { ...step, size }) };
    const margin = size * 2;
    const centreLon = map.getCenter().lng;
    const w = container.clientWidth;
    const h = container.clientHeight;
    const inSight = laid.pins.filter((pin) => {
      const at = map!.project([nearestCopy(pin.lon, centreLon), pin.lat]);
      return at.x > -margin && at.x < w + margin && at.y > -margin && at.y < h + margin;
    });
    // On a turned map, which pin is lower depends on which copy of the world each is drawn on.
    const restacked = restack(laid, inSight, centreLon);
    // Panning within the same pins changes nothing: MapLibre moves the markers itself.
    const before = pinLayer.shown;
    const same = !relaid && before.length === inSight.length && inSight.every((p) => pinLayer.pin(p.id) === p);
    if (same) {
      if (restacked) renderPins();
    } else {
      pinLayer.show(inSight);
      loadPinPictures();
    }
    clearSpot();
    settleTabStop();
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
        bounds: frame.length > 0 ? pointBounds(frame) : (drawingBounds(drawings) ?? undefined),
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
      if (embedShown) placePages();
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
    m.on('movestart', () => onmoving?.());
    m.on('moveend', () => {
      // First, before any picture is put back: the picture timing test measures from here.
      lastStopAt = performance.now();
      embedAfterMove();
      emitBounds();
      updatePins();
      loadPinPictures();
    });
    // A pin's own click stops before it gets here.
    m.on('click', () => {
      onbaremap();
      spotDismissed = true;
      clearSpot();
    });
    m.on('resize', () => {
      if (loaded) {
        updatePins();
        loadPinPictures();
      }
      // Google's page was made for the old size, and a wider map can show a strip it never drew.
      // Once the size settles, load the page for the new size (Mac V1 run, PR 245), as after a move.
      if (embedShown) {
        placePages();
        clearTimeout(embedResizeTimer);
        embedResizeTimer = setTimeout(embedAfterMove, 200);
      }
    });
    const themeWatch = new MutationObserver(applyPalette);
    themeWatch.observe(document.documentElement, { attributeFilter: ['data-theme'] });
    return () => {
      startGuard.dispose();
      themeWatch.disconnect();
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
    pictureRun?.stop('The photos changed while the test was running.');
    markerLoader.forgetMissing();
    void points;
    untrack(updatePins);
  });
  $effect(() => {
    const list = frame;
    if (!loaded || !map || list === initialFrame) return;
    if (list.length > 0) fitBox(pointBounds(list));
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

  // A new size lays the pins out again.
  $effect(() => {
    void pinScale;
    untrack(() => {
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

  // The selected photo leads the layout, so it has a pin of its own at its own place.
  $effect(() => {
    void selectedId;
    spotDismissed = false;
    if (loaded) untrack(() => {
      laid = null;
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
      moving: map.isMoving(),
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
    if (points.length > 0) fitBox(pointBounds(points), 24);
  }

  /** Why the map can't be turned now, or null when it can. */
  export function turnWhyNot(): string | null {
    return turnLocked;
  }

  /** Whether only the published page can turn: Publish shows Google's map, which stays north up. */
  export function turnsPageOnly(): boolean {
    return turnLocked === GOOGLE_NO_TURN && turnable;
  }

  /** Turns the map by `step` degrees, or back to north up when `step` is null. */
  export function turnBy(step: number | null) {
    if (map) turnTo(step === null ? 0 : map.getBearing() + step, true);
  }

  /** Takes the map's new size now, then shows a box in the whole of it at once, turned to `to`. */
  export function fitView(b: Bounds, to = 0) {
    if (!map) return;
    map.resize();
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

<svelte:window onmessage={embedMessage} />
{#if embedPages.length > 0}
  <div class="embed" aria-hidden="true" bind:this={embedBox}>
    {#each embedPages as page (page.key)}
      {#each ['map', 'credit'] as const as part (part)}
        <iframe
          title={part === 'map' ? 'Google map under the photos' : "Google's credit"}
          name={part === 'map' ? 'pm-live-map' : 'pm-live'}
          data-page={page.key}
          src={page.src}
          class:under={part === 'map'}
          class:loading={!page.ready}
          style="left: -{page.cut}px; top: -{page.top}px; width: calc(100% + {page.cut}px); height: calc(100% + {page.top}px);"
          sandbox="allow-scripts allow-same-origin"
          referrerpolicy="no-referrer"
          tabindex="-1"
          onload={(e) => embedLoaded(page.key, part, e.currentTarget as HTMLIFrameElement)}
        ></iframe>
      {/each}
    {/each}
  </div>
{/if}
<div
  class="map"
  bind:this={container}
  bind:clientWidth={mapWidth}
  role="region"
  aria-label={label}
  onpointermove={hintPointer}
  onpointerdown={hintPointer}
  onpointerleave={hintPointer}
  use:twist
></div>
<MapControls {bearing} locked={turnLocked} onzoom={zoomBy} onturn={turnTo} />
{#if termsHint()}
  {@const terms = termsHint()!}
  <!-- Above the app's map, so pointing at Google's Terms link shows why it does nothing. -->
  <div class="dead-hints" aria-hidden="true" bind:this={hintsBox}>
    <div
      use:tooltip={TERMS_HINT}
      style="left: {terms.left}px; bottom: {terms.bottom}px; width: {terms.width}px; height: {terms.height}px;"
    ></div>
  </div>
{/if}
{#if online}
  <select
    class="basemap"
    aria-label="Online map"
    value={shown}
    onchange={(e) => onbasemap(e.currentTarget.value as Basemap)}
  >
    {#each basemapGroups(custom, keys) as group, i (group[0].id)}
      {#if i}<hr />{/if}
      {#each group as b (b.id)}
        {@const allowed = permits(scope, b.id)}
        <option value={b.id} disabled={!allowed}>{allowed ? b.label : `${b.label} (allow in Settings)`}</option>
      {/each}
    {/each}
  </select>
  <!-- Google's own credit is on its map, so the app adds none of its own over it. -->
  {#if !credit.embed || keyProblem || onlineProblem || embedProblem || noImagery || linkProblem}
  <div class="credit" class:top={credit.embed}>
    {#if keyProblem ?? onlineProblem ?? embedProblem}
      <p role="status">{keyProblem ?? onlineProblem ?? embedProblem}</p>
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
    /* Google's page is light. Under the dark theme a frame of a light page is painted on an opaque
       white backing, which hides the map frame under the clear credit frame. */
    color-scheme: light;
    /* Taller and wider than the map (sizes set on the element from embedCover): the top and left
       strips are clipped by .embed. The credit frame keeps the bottom and right edges exactly on
       the map's; the frame under it is moved and magnified (`placePages`). */
    border: 0;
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
  /* The pins stack among themselves here, under the map's cards and controls. */
  :global(.maplibregl-canvas-container) {
    isolation: isolate;
  }
  /* A photo pin: the picture in a frame, with a pointer down to the place. MapLibre owns the
     element's transform and position, so the look is all on its children. */
  /* Pointing at a pin brings it in front of the pins over it and deepens its shadow, so the person
     sees what a click will pick. MapView sets each pin's order inline, hence `!important`. Only the
     frame and its pointer take the mouse: the empty corners beside the pointer belong to whatever
     is under. */
  :global(.pm-pin:not(.leaving):hover) {
    z-index: 100000 !important;
    filter: var(--shadow-pin-hover);
  }
  :global(.pm-pin) {
    --pin: calc(3.5rem * var(--pin-scale, 1));
    --pin-tail: max(9px, calc(var(--pin) * 0.18));
    cursor: pointer;
    width: var(--pin);
    height: calc(var(--pin) + var(--pin-tail));
    filter: var(--shadow-pin);
    transition: filter 120ms ease-out;
    pointer-events: none;
  }
  :global(.pm-pin:focus-visible) {
    outline: none;
    z-index: 100000 !important;
  }
  :global(.pm-pin:focus-visible .pm-pin-frame) {
    outline: 3px solid var(--color-accent);
    outline-offset: 2px;
  }
  :global(.pm-pin-frame) {
    pointer-events: auto;
    transition: opacity 150ms ease-out;
    position: relative;
    width: var(--pin);
    height: var(--pin);
    padding: 3px;
    border-radius: calc(var(--pin) * 0.13);
    background: var(--color-pin-frame);
    animation: pm-pin-in 200ms ease-out;
  }
  :global(.pm-pin-frame::after) {
    content: '';
    position: absolute;
    left: 50%;
    /* A pixel under the frame, so no seam shows between the two. */
    top: calc(100% - 1px);
    transform: translateX(-50%);
    border: calc(var(--pin-tail) + 1px) solid transparent;
    border-bottom: 0;
    border-top-color: var(--color-pin-frame);
  }
  :global(.pm-pin img) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: calc(var(--pin) * 0.13 - 3px);
    animation: pm-pin-in 200ms ease-out;
  }
  :global(.pm-pin.selected .pm-pin-frame) {
    background: var(--color-accent);
  }
  :global(.pm-pin.selected .pm-pin-frame::after) {
    border-top-color: var(--color-accent);
  }
  /* The number of photos, in the picture's lower left corner, as in Photos on a Mac. */
  :global(.pm-pin-count),
  :global(.pm-pin-count-going) {
    position: absolute;
    left: 7px;
    bottom: 5px;
    color: var(--color-pin-count);
    font-size: var(--text-sm);
    font-weight: 700;
    line-height: 1;
    text-shadow: var(--shadow-pin-count);
    animation: pm-pin-in 250ms ease-in-out;
  }
  :global(.pm-pin-count-going) {
    opacity: 0;
    animation: pm-pin-out 250ms ease-in-out;
  }
  /* Pins over the pointed-at or selected pin's place turn see-through, to show the ground there. */
  :global(.pm-pin.target) {
    z-index: 99999 !important;
  }
  :global(.pm-pin.faded .pm-pin-frame) {
    opacity: 0.18;
  }
  /* The fade is on the child: MapLibre sets the marker element's own opacity inline. */
  :global(.pm-pin.leaving .pm-pin-frame) {
    pointer-events: none;
  }
  :global(.pm-pin.leaving .pm-pin-frame) {
    opacity: 0;
    transition: opacity 250ms ease-in-out;
  }
  @keyframes -global-pm-pin-in {
    from {
      opacity: 0;
    }
  }
  @keyframes -global-pm-pin-out {
    from {
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.pm-pin),
    :global(.pm-pin-frame),
    :global(.pm-pin.leaving .pm-pin-frame),
    :global(.pm-pin img),
    :global(.pm-pin-count),
    :global(.pm-pin-count-going) {
      animation: none;
      transition: none;
    }
  }
</style>
