<script lang="ts">
  import {
    Map as MapLibreMap,
    Marker,
    NavigationControl,
    addProtocol,
    setWorkerUrl,
    type GeoJSONSource,
    type MapLayerMouseEvent,
    type MapMouseEvent,
  } from 'maplibre-gl';
  import 'maplibre-gl/dist/maplibre-gl.css';
  import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url';
  import { onMount, untrack } from 'svelte';
  import type { Located } from './geo';
  import { stackedIds, coLocated, percentile, shareOneSpot, toFeatureCollection, type Bounds } from './geo';
  import StackPopover from './StackPopover.svelte';
  import { api } from './api';
  import HoverPreview from './HoverPreview.svelte';
  import { ThumbCache } from './thumbCache';
  import { HoverTracker, hoverCardAnchor, worldShift } from './hover';
  import ClusterPreview from './ClusterPreview.svelte';
  import { buildThumbElement, overThumbnail, routeMove, ThumbHoverOwner, thumbShift } from './thumbElement';
  import { PictureBenchStopped, PictureRun, runPictureBench, type PictureTimingOutcome } from './pictureBench';
  import { chooseMarkers, loadForMarker, MarkerLoader, nearestCopy, THUMB_SPACING_PX, ThumbLayer } from './thumbMarkers';
  import { CLUSTER_PREVIEW_MAX, ClusterHover, clampCardX, leafIds, pickHover, type ClusterTarget } from './clusterHover';
  import { drawingBounds, drawingsKey, shouldFrameDrawings,
    nextFrameState, type FrameState, type MapDrawing } from './drawings';
  import { createStartGuard } from './mapStart';
  import { ATTRIBUTION, parseTileUrl, TILE_SCHEME, TILE_URL } from './online';
  import type { CameraState } from './printJob';

  // The default worker lookup only works on http(s) pages; Tauri serves from its own scheme.
  setWorkerUrl(workerUrl);
  // Tiles for the online layer come from native code through this protocol; MapLibre never opens
  // a network connection itself. The native side refuses the request while online maps are off.
  addProtocol(TILE_SCHEME, async (params, abort) => {
    // MapLibre cancels tiles that scrolled out of view; don't ask the service for those.
    if (abort.signal.aborted) throw new DOMException('Tile no longer wanted.', 'AbortError');
    const t = parseTileUrl(params.url);
    if (!t) throw new Error('Unsupported tile address.');
    return { data: await api.onlineTile(t.z, t.x, t.y) };
  });

  type Props = {
    points: Located[];
    /** The points to frame the camera on; filters change `points` but not this, so the view stays put. */
    frame: Located[];
    selectedId: number | null;
    onselect: (id: number) => void;
    onbounds: (b: Bounds) => void;
    /** `rendered` counts drawn points and clusters; it is zero if the worker never built tiles. */
    onready: (ms: number, rendered: number) => void;
    /** Show the OpenStreetMap layer under the photos. Off unless the person turned it on. */
    online: boolean;
    /** Registered CAD drawings, drawn as lines under the photos. */
    drawings: MapDrawing[];
    /** Accessible name, such as "Map of photos". */
    label: string;
  };
  let { points, frame, selectedId, onselect, onbounds, onready, online, drawings, label }: Props = $props();

  /** Share of a drawing's opacity used for its filled areas. */
  const FILL_OPACITY = 0.25;

  let container: HTMLDivElement;
  let map: MapLibreMap | undefined;
  let loaded = $state(false);
  const startGuard = createStartGuard((m) => (failure = m));
  let failure = $state<string | null>(null);
  /** The online layer could not load tiles; the blank map stays usable underneath. */
  let onlineProblem = $state<string | null>(null);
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
  let stack = $state<{ items: Located[]; x: number; y: number; below: boolean } | null>(null);
  const CLUSTER_MAX_ZOOM = 14;
  const HOVER_HALF = 76;
  const HOVER_HEIGHT = 170;
  const thumbs = new ThumbCache((id) => api.thumbnail(id));
  let hover = $state<{ p: Located; shared: number; x: number; y: number; below: boolean } | null>(null);

  function hideHover() {
    hover = null;
  }

  /** Shows the card for the photo under the pointer, on the world copy under the pointer. */
  function showHover({ id, shift, lift }: { id: number; shift: number; lift: number }) {
    const p = points.find((x) => x.id === id);
    if (!map || !p || stack) return;
    const { x, y: dotY } = map.project([p.lon + shift, p.lat]);
    const { y, below } = hoverCardAnchor(dotY, lift, HOVER_HEIGHT);
    const w = container.clientWidth;
    hover = {
      p,
      shared: coLocated(points, p.lon, p.lat).length,
      x: Math.min(Math.max(x, HOVER_HALF), w - HOVER_HALF),
      y,
      below,
    };
  }

  const tracker = new HoverTracker(showHover, hideHover);

  const CLUSTER_HALF = 110;
  const CLUSTER_HEIGHT = 130;
  let clusterCard = $state<{
    items: { id: number; rev: string | null; label: string }[];
    count: number;
    x: number;
    y: number;
    below: boolean;
  } | null>(null);

  async function loadClusterIds(t: ClusterTarget): Promise<number[]> {
    const source = map?.getSource('items') as GeoJSONSource | undefined;
    if (!source) return [];
    return leafIds(await source.getClusterLeaves(t.clusterId, CLUSTER_PREVIEW_MAX, 0));
  }

  function showCluster(t: ClusterTarget, ids: number[]) {
    if (!map || stack) return;
    const items = ids.flatMap((id) => {
      const p = points.find((x) => x.id === id);
      return p ? [{ id: p.id, rev: p.rev, label: p.label }] : [];
    });
    if (items.length === 0) return;
    const { x, y } = map.project([t.lon + t.shift, t.lat]);
    clusterCard = {
      items,
      count: t.count,
      x: clampCardX(x, CLUSTER_HALF, container.clientWidth),
      y,
      below: y < CLUSTER_HEIGHT,
    };
  }

  const clusterTracker = new ClusterHover(loadClusterIds, showCluster, () => (clusterCard = null));
  const leaveHover = () => {
    tracker.leave();
    clusterTracker.leave();
  };

  const POPOVER_HALF = 150;
  const POPOVER_HEIGHT = 240;
  const countMarkers = new Map<number, Marker>();
  const thumbOwner = new ThumbHoverOwner();
  type ThumbEntry = { id: number; marker: Marker; el: HTMLDivElement; img: HTMLImageElement; drawnLon: number };
  const thumbLayer = new ThumbLayer<ThumbEntry>({
    create(p) {
      const entry = { id: p.id, drawnLon: p.lon } as ThumbEntry;
      const { el, img } = buildThumbElement(p.url, {
        // The card opens above the picture, on the world copy the picture is drawn on.
        enter: () => {
          const stored = points.find((x) => x.id === entry.id);
          if (!stored) return;
          clusterTracker.leave();
          thumbOwner.enter(entry.id);
          tracker.move(entry.id, thumbShift(stored.lon, entry.drawnLon), (el.offsetHeight || 48) + 8);
        },
        leave: () => {
          thumbOwner.release();
          tracker.leave();
        },
        select: () => onselect(entry.id),
      });
      entry.el = el;
      entry.img = img;
      entry.marker = new Marker({ element: el, anchor: 'bottom', offset: [0, -8] })
        .setLngLat([p.lon, p.lat])
        .addTo(map!);
      return entry;
    },
    update(e, p) {
      e.img.src = p.url;
      e.drawnLon = p.lon;
      e.marker.setLngLat([p.lon, p.lat]);
    },
    setSelected: (e, selected) => e.el.classList.toggle('selected', selected),
    remove: (e) => {
      // A picture that goes away under the pointer never sends a leave.
      if (thumbOwner.dropped(e.id)) tracker.leave();
      e.marker.remove();
    },
  });
  /** Photos sharing an exact spot with another one: they get no picture, only their cluster or stack. */
  const stacked = $derived(stackedIds(points));
  /** A picture's width in pixels, from the page's real root size, plus a gap for its border. */
  const thumbSpacing = () => {
    const root = parseFloat(getComputedStyle(document.documentElement).fontSize);
    return Number.isFinite(root) && root > 0 ? root * 3 + 12 : THUMB_SPACING_PX;
  };
  /** When the map last reported that the camera stopped, before it put any picture back. */
  let lastStopAt = 0;
  /** The picture timing run in progress, if any; it is stopped by data changes and unmounting. */
  let pictureRun: PictureRun | null = null;
  const markerLoader = new MarkerLoader(thumbs, loadForMarker(thumbs), () => renderThumbs());
  /** Stops picture loading and drops every picture and wish; the next update starts again. */
  function retireThumbs() {
    markerLoader.stop();
    thumbLayer.retire();
  }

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
    const accent = cssVar('--color-accent');
    const ring = cssVar('--color-card');
    map.setPaintProperty('background', 'background-color', cssVar('--color-card-inset'));
    map.setPaintProperty('graticule', 'line-color', cssVar('--color-border'));
    for (const id of ['clusters', 'points']) {
      map.setPaintProperty(id, 'circle-color', accent);
      map.setPaintProperty(id, 'circle-stroke-color', ring);
    }
    map.setPaintProperty('selected', 'circle-stroke-color', cssVar('--color-text'));
    for (const l of map.getStyle().layers) {
      if (l.id.startsWith('drawing-')) map.setPaintProperty(l.id, 'line-color', cssVar('--color-drawing'));
      if (l.id.startsWith('drawingfill-')) map.setPaintProperty(l.id, 'fill-color', cssVar('--color-drawing'));
    }
  }

  /**
   * Adds, updates and removes one line layer and one fill layer per drawing, below the photo
   * clusters and points. Each layer has its own source of the same id.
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
        map.addLayer(
          {
            id: fillId,
            type: 'fill',
            source: fillId,
            paint: { 'fill-color': cssVar('--color-drawing'), 'fill-opacity': fillOpacity },
          },
          'clusters',
        );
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
        map.addLayer(
          {
            id,
            type: 'line',
            source: id,
            layout: { 'line-join': 'round', 'line-cap': 'round' },
            paint: { 'line-width': 1.5, 'line-color': cssVar('--color-drawing'), 'line-opacity': d.opacity },
          },
          'clusters',
        );
      }
    }
  }

  function applyOnline(on: boolean) {
    if (!map) return;
    const present = map.getSource('osm') !== undefined;
    if (on && !present) {
      map.addSource('osm', {
        type: 'raster',
        tiles: [TILE_URL],
        tileSize: 256,
        maxzoom: 19,
        attribution: ATTRIBUTION,
      });
      map.addLayer({ id: 'osm', type: 'raster', source: 'osm' }, 'graticule');
    } else if (!on && present) {
      map.removeLayer('osm');
      map.removeSource('osm');
      onlineProblem = null;
    }
  }

  function emitBounds() {
    if (!map) return;
    const b = map.getBounds();
    onbounds({ west: b.getWest(), south: b.getSouth(), east: b.getEast(), north: b.getNorth() });
  }

  // Cluster counts as DOM labels, because the blank basemap ships no glyph server.
  function updateCounts() {
    // Before the style loads there is no 'items' source, and asking MapLibre about it reports an
    // error that would surface as a failed start.
    if (!map || !loaded || !map.getSource('items') || !map.isSourceLoaded('items')) return;
    const seen = new Set<number>();
    // Rendered features only: source queries also return clusters from tiles kept for fading.
    for (const f of map.queryRenderedFeatures({ layers: ['clusters'] })) {
      const id = f.properties.cluster_id as number;
      if (seen.has(id)) continue;
      seen.add(id);
      if (!countMarkers.has(id)) {
        const el = document.createElement('div');
        el.className = 'pm-cluster-count';
        el.textContent = String(f.properties.point_count_abbreviated);
        const [lon, lat] = (f.geometry as GeoJSON.Point).coordinates;
        countMarkers.set(id, new Marker({ element: el }).setLngLat([lon, lat]).addTo(map));
      }
    }
    for (const [id, marker] of countMarkers) {
      if (!seen.has(id)) {
        marker.remove();
        countMarkers.delete(id);
      }
    }
  }

  /** Pictures above the single photo dots in view; clusters and crowded dots keep just their dots. */
  function updateThumbs() {
    if (!map || !loaded || map.isMoving() || !map.getSource('items') || !map.isSourceLoaded('items')) return;
    const byId = new Map(points.map((p) => [p.id, p]));
    const centreLon = map.getCenter().lng;
    const candidates = [];
    for (const f of map.queryRenderedFeatures({ layers: ['points'] })) {
      const p = byId.get(f.properties.id as number);
      if (!p || stacked.has(p.id)) continue;
      // The picture is drawn on the world copy nearest the view's centre, so spacing uses that copy.
      const { x, y } = map.project([nearestCopy(p.lon, centreLon), p.lat]);
      candidates.push({ id: p.id, x, y });
    }
    const ids = chooseMarkers(
      candidates,
      { x: container.clientWidth / 2, y: container.clientHeight / 2 },
      selectedId,
      undefined,
      thumbSpacing(),
    );
    const list = ids.map((id) => ({ id, rev: byId.get(id)?.rev ?? null }));
    if (!thumbLayer.choose(list)) return;
    markerLoader.want(list);
    renderThumbs();
  }

  /** Shows a picture for each chosen photo whose preview is already loaded, and removes the rest. */
  function renderThumbs() {
    if (!map) return;
    const byId = new Map(points.map((p) => [p.id, p]));
    const centreLon = map.getCenter().lng;
    thumbLayer.render(
      (w) => thumbs.peek(w.id, w.rev),
      (id) => {
        const p = byId.get(id);
        return p && { lon: nearestCopy(p.lon, centreLon), lat: p.lat };
      },
      selectedId,
    );
  }

  /** Opens the stack for a spot holding several photos; false when it holds only one. */
  function openStack(lon: number, lat: number): boolean {
    const items = coLocated(points, lon, lat);
    if (!map || items.length < 2) return false;
    const { x, y } = map.project([lon, lat]);
    const w = container.clientWidth;
    // Keep the popover inside the map: nudge it sideways, and open below a marker near the top.
    stack = { items, x: Math.min(Math.max(x, POPOVER_HALF), w - POPOVER_HALF), y, below: y < POPOVER_HEIGHT };
    return true;
  }

  /** Closes the stack and returns focus to the map, so keyboard users are not left behind. */
  function closeStack() {
    if (!stack) return;
    stack = null;
    map?.getCanvas().focus();
  }

  onMount(() => {
    try {
      map = new MapLibreMap({
        container,
        bounds: frame.length > 0 ? dataBounds(frame) : (drawingBounds(drawings) ?? undefined),
        fitBoundsOptions: { padding: 48, maxZoom: 15 },
        attributionControl: false,
        // North-up and flat, so the list's bounding-box In view check matches what is visible.
        maxPitch: 0,
        dragRotate: false,
        pitchWithRotate: false,
        touchPitch: false,
        style: {
          version: 8,
          sources: {
            graticule: { type: 'geojson', data: graticule() },
            items: {
              type: 'geojson',
              data: toFeatureCollection(points),
              cluster: true,
              clusterRadius: 48,
              clusterMaxZoom: CLUSTER_MAX_ZOOM,
            },
          },
          layers: [
            { id: 'background', type: 'background' },
            { id: 'graticule', type: 'line', source: 'graticule', paint: { 'line-width': 1 } },
            {
              id: 'clusters',
              type: 'circle',
              source: 'items',
              filter: ['has', 'point_count'],
              paint: {
                'circle-radius': ['step', ['get', 'point_count'], 14, 25, 18, 100, 24],
                'circle-stroke-width': 2,
              },
            },
            {
              id: 'points',
              type: 'circle',
              source: 'items',
              filter: ['!', ['has', 'point_count']],
              paint: { 'circle-radius': 6, 'circle-stroke-width': 2 },
            },
            {
              id: 'selected',
              type: 'circle',
              source: 'items',
              filter: ['==', ['get', 'id'], -1],
              paint: { 'circle-radius': 10, 'circle-opacity': 0, 'circle-stroke-width': 3 },
            },
          ],
        },
      });
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
      return;
    }
    const m = map;
    m.touchZoomRotate.disableRotation();
    m.keyboard.disableRotation();
    m.addControl(new NavigationControl({ showCompass: false }), 'top-left');
    m.on('error', (e: { error?: { message?: string }; sourceId?: string }) => {
      if (e.sourceId === 'osm') onlineProblem = e.error?.message ?? 'Online map tiles are unavailable.';
      else if (!loaded) startGuard.error(e.error?.message ?? 'The map failed to load.');
    });
    m.on('sourcedata', (e: { sourceId?: string; isSourceLoaded?: boolean; tile?: unknown }) => {
      if (e.sourceId === 'osm' && e.tile) onlineProblem = null;
    });
    m.on('load', () => {
      applyPalette();
      applyOnline(online);
      syncDrawings(drawings);
      loaded = true;
      startGuard.loaded();
      emitBounds();
      m.once('idle', () =>
        onready(performance.now(), m.queryRenderedFeatures({ layers: ['clusters', 'points'] }).length),
      );
    });
    m.on('movestart', () => {
      thumbLayer.begin();
      markerLoader.stop();
      stack = null;
      tracker.leave();
      clusterTracker.leave();
    });
    m.on('moveend', () => {
      // First, before any picture is put back: the picture timing test measures from here.
      lastStopAt = performance.now();
      thumbLayer.end();
      emitBounds();
      updateCounts();
      updateThumbs();
    });
    m.on('idle', () => {
      updateCounts();
      updateThumbs();
    });
    m.on('click', 'clusters', async (e: MapLayerMouseEvent) => {
      const f = e.features?.[0];
      if (!f) return;
      const source = m.getSource('items') as GeoJSONSource;
      const [lon, lat] = (f.geometry as GeoJSON.Point).coordinates;
      const zoom = await source.getClusterExpansionZoom(f.properties.cluster_id);
      // Only a cluster that outlives clustering can hold photos at one spot; reading its
      // members costs time in proportion to its size, so ordinary clusters just zoom.
      if (zoom > CLUSTER_MAX_ZOOM) {
        const leaves = await source.getClusterLeaves(f.properties.cluster_id, f.properties.point_count, 0);
        const coords = leaves.map((l) => (l.geometry as GeoJSON.Point).coordinates);
        if (shareOneSpot(coords)) {
          openStack(coords[0][0], coords[0][1]);
          return;
        }
      }
      m.easeTo({ center: [lon, lat], zoom });
    });
    m.on('click', 'points', (e: MapLayerMouseEvent) => {
      const id = e.features?.[0]?.properties.id;
      if (typeof id !== 'number') return;
      // Rendered features are rebuilt from tiles and their coordinates are rounded, so find the
      // photo's stored position by id before looking for others at the same spot.
      const p = points.find((x) => x.id === id);
      if (!p || !openStack(p.lon, p.lat)) onselect(id);
    });
    m.on('click', (e: MapMouseEvent) => {
      if (!loaded) return;
      if (m.queryRenderedFeatures(e.point, { layers: ['clusters', 'points'] }).length === 0) {
        closeStack();
      }
    });
    m.on('resize', () => {
      closeStack();
      tracker.leave();
      clusterTracker.leave();
    });
    for (const layer of ['clusters', 'points']) {
      m.on('mouseenter', layer, () => (m.getCanvas().style.cursor = 'pointer'));
      m.on('mouseleave', layer, () => (m.getCanvas().style.cursor = ''));
    }
    // Transitions between markers belong to the combined hit test above; only leaving the map
    // clears both cards.
    m.getCanvas().addEventListener('mouseleave', leaveHover);
    // One owner for the hover card: the topmost marker under the pointer, whichever layer it is on.
    m.on('mousemove', (e: MapMouseEvent) => {
      if (!loaded) return;
      const over = overThumbnail(e.originalEvent.target);
      // A picture sits above the map's canvas, but its moves bubble here: the picture's own enter and
      // leave own the card then, so the dot and cluster tests below are skipped.
      const hit = over ? null : pickHover(m.queryRenderedFeatures(e.point, { layers: ['clusters', 'points'] }));
      routeMove(over, hit, {
        overPicture: () => {},
        cluster: ({ clusterId, count, lon, lat }) => {
          thumbOwner.release();
          tracker.leave();
          clusterTracker.move({ clusterId, count, lon, lat, shift: worldShift(e.lngLat.lng, lon) });
        },
        point: (id) => {
          thumbOwner.release();
          clusterTracker.leave();
          const p = points.find((x) => x.id === id);
          if (p) tracker.move(id, worldShift(e.lngLat.lng, p.lon));
        },
        nothing: () => {
          thumbOwner.release();
          tracker.leave();
          clusterTracker.leave();
        },
      });
    });
    m.on('mousedown', () => {
      tracker.leave();
      clusterTracker.leave();
    });
    const themeWatch = new MutationObserver(applyPalette);
    themeWatch.observe(document.documentElement, { attributeFilter: ['data-theme'] });
    // Picture loading that gave way to a hover card starts again shortly after the last card goes,
    // not between two cards the pointer is sliding across.
    let resume: ReturnType<typeof setTimeout> | undefined;
    const stopWatchingCards = thumbs.onForegroundIdle(() => {
      clearTimeout(resume);
      resume = setTimeout(() => {
        if (!thumbs.foregroundActive) updateThumbs();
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
      retireThumbs();
      thumbs.clear();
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
    retireThumbs();
    markerLoader.forgetMissing();
    (map?.getSource('items') as GeoJSONSource | undefined)?.setData(toFeatureCollection(points));
  });
  $effect(() => {
    const list = frame;
    if (!loaded || !map || list === initialFrame) return;
    if (list.length > 0) map.fitBounds(dataBounds(list), { padding: 48, maxZoom: 15 });
  });

  $effect(() => {
    const on = online;
    if (loaded) applyOnline(on);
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
    if (box && map) map.fitBounds(box, { padding: 48, maxZoom: 15 });
  });

  // A selection made elsewhere (the list) leaves the popover describing stale content.
  $effect(() => {
    void selectedId;
    untrack(() => (stack = null));
  });

  $effect(() => {
    const id = selectedId ?? -1;
    if (loaded) map?.setFilter('selected', ['==', ['get', 'id'], id]);
    if (loaded) untrack(updateThumbs);
  });

  /** Only located points are here, so an unlocated photo's id leaves the camera where it is. */
  /**
   * The camera this moment, read from the map rather than from the last reported view, so a
   * print never uses a view the map has already left. Null until this map has loaded.
   */
  export function camera(): CameraState | null {
    if (!map || !loaded) return null;
    const b = map.getBounds();
    return {
      moving: map.isMoving(),
      bearing: map.getBearing(),
      pitch: map.getPitch(),
      bounds: { west: b.getWest(), south: b.getSouth(), east: b.getEast(), north: b.getNorth() },
    };
  }

  export function flyTo(id: number) {
    const a = points.find((x) => x.id === id);
    if (a && map) map.flyTo({ center: [a.lon, a.lat], zoom: Math.max(map.getZoom(), 15) });
  }

  /** Frames the camera on a box; resizes first because the map may have been hidden behind another screen. */
  export function frameBox(box: [[number, number], [number, number]]) {
    if (!map) return;
    map.resize();
    map.fitBounds(box, { padding: 48, maxZoom: 15 });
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
   * the first animation frame where every chosen picture is drawn with its image decoded. Frame
   * intervals are taken during the moves only. Touching the map, a data change, a hover card, a
   * hidden map or unmounting stops it with no result. The view is put back afterwards unless the
   * person moved the map themselves.
   */
  export async function timePictures(): Promise<PictureTimingOutcome> {
    if (!map) return { ok: false, reason: 'The map is not ready.', byPerson: false };
    if (pictureRun) return { ok: false, reason: 'A timing test is already running.', byPerson: false };
    const m = map;
    const run = new PictureRun();
    pictureRun = run;
    const home = { center: m.getCenter(), zoom: m.getZoom() };
    const w = container.clientWidth;
    const h = container.clientHeight;
    const at = (dx: number, dy: number, dz: number) => ({ center: m.unproject([w / 2 + dx, h / 2 + dy]), zoom: home.zoom + dz });
    // Home, a pan right, a pan down and in, and a pan up-left and out, all within about a screen.
    const places = [at(0, 0, 0), at(w * 0.25, 0, 0), at(w * 0.25, h * 0.2, 0.5), at(-w * 0.2, -h * 0.15, -0.5)];
    const intervals: number[] = [];
    let last = 0;
    const onRender = () => {
      const t = performance.now();
      if (last) intervals.push(t - last);
      last = t;
    };
    // Any input on the map, or a move the person started, ends the run without moving the map back.
    const byPerson = () => run.stop('You used the map while the test was running.', true);
    for (const type of ['pointerdown', 'wheel', 'keydown', 'touchstart'] as const) {
      container.addEventListener(type, byPerson, { capture: true });
      run.own(() => container.removeEventListener(type, byPerson, { capture: true }));
    }
    const onMoveStart = (e: { originalEvent?: unknown }) => {
      if (e.originalEvent) byPerson();
    };
    const onIdle = () => {
      if (!m.isMoving()) run.idle();
    };
    m.on('movestart', onMoveStart);
    m.on('idle', onIdle);
    run.own(() => {
      m.off('movestart', onMoveStart);
      m.off('idle', onIdle);
      m.off('render', onRender);
    });
    const hidden = () => document.hidden || container.clientWidth === 0 || container.clientHeight === 0;
    try {
      const result = await runPictureBench({
        now: () => performance.now(),
        move: (place) =>
          run.move((ended, failed) => {
            last = 0;
            m.on('render', onRender);
            const onEnd = (e: { originalEvent?: unknown }) => {
              if (e.originalEvent) return;
              stopListening();
              // Written by the map's own stop handler before it puts pictures back.
              ended(lastStopAt);
            };
            // A move to where the camera already is may end without a moveend event.
            const fallback = setTimeout(() => {
              stopListening();
              if (m.isMoving()) failed('The map did not stop moving.');
              else ended(performance.now());
            }, 2000);
            const stopListening = () => {
              clearTimeout(fallback);
              m.off('moveend', onEnd);
              m.off('render', onRender);
            };
            run.own(stopListening);
            m.on('moveend', onEnd);
            try {
              m.easeTo({ ...places[place], duration: 400 });
            } catch (e) {
              stopListening();
              failed(`The map could not move: ${e}`);
            }
          }),
        look: () => {
          let ready = 0;
          let missing = 0;
          for (const wanted of thumbLayer.wanted) {
            const e = thumbLayer.entry(wanted.id);
            const state = e ? imageState(e.img) : null;
            if (state === 'done') ready++;
            else if (state === 'failed' || markerLoader.isMissing(wanted)) missing++;
          }
          return {
            moving: m.isMoving(),
            settled: m.loaded() || run.idleSinceStop,
            chosen: thumbLayer.wanted.length,
            ready,
            missing,
          };
        },
        reads: () => markerLoader.reads,
        nextFrame: () =>
          run.wait((done) => {
            const frame = requestAnimationFrame(done);
            // A hidden page sends no frames; the run notices it is hidden and stops.
            const timer = setTimeout(done, 250);
            return () => {
              cancelAnimationFrame(frame);
              clearTimeout(timer);
            };
          }),
        stopped: () => {
          if (!run.stopped && hidden()) run.stop('The map was hidden while the test was running.');
          if (!run.stopped && thumbs.foregroundActive) run.stop('A preview card opened while the test was running.');
          // The test's own moves have ended by the time it looks; any other movement is not its own.
          if (!run.stopped && m.isMoving()) run.stop('The map moved while the test was running.');
          return run.stopped;
        },
      });
      return {
        ok: true,
        ...result,
        frames: intervals.length,
        frameP50Ms: percentile(intervals, 50),
        frameP95Ms: percentile(intervals, 95),
      };
    } catch (e) {
      if (e instanceof PictureBenchStopped) return { ok: false, reason: e.reason, byPerson: e.byPerson };
      return { ok: false, reason: `The test failed: ${e}`, byPerson: false };
    } finally {
      run.dispose();
      if (pictureRun === run) pictureRun = null;
      // Only on the same live map, and never over a move the person made.
      if (map === m && !run.stopped?.byPerson) m.jumpTo(home);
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

<svelte:window onkeydown={(e) => {
    if (e.key !== 'Escape') return;
    tracker.dismiss();
    clusterTracker.dismiss();
  }} />
<div class="map" bind:this={container} role="region" aria-label={label}></div>
{#if online}
  <div class="credit">
    {#if onlineProblem}
      <p role="status">Online map tiles unavailable right now. Photos still show.</p>
    {/if}
    {#if linkProblem}
      <p role="status">{linkProblem}</p>
    {/if}
    <p>
      ©
      <button type="button" class="credit-link" onclick={openCredit}
        >OpenStreetMap contributors</button
      >
    </p>
  </div>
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
  />
{/if}
{#if stack}
  <StackPopover
    items={stack.items}
    x={stack.x}
    y={stack.y}
    {selectedId}
    below={stack.below}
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
    background: var(--color-card);
    color: var(--color-text);
    font-size: var(--text-xs);
    text-align: right;
    z-index: 1;
  }
  .credit p {
    margin: 0;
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
  :global(.pm-thumb) {
    cursor: pointer;
    width: 3rem;
    height: 3rem;
    padding: 2px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card);
  }
  :global(.pm-thumb.selected) {
    border-color: var(--color-accent);
    border-width: 2px;
  }
  :global(.pm-thumb img) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: var(--radius-control);
  }
  :global(.pm-cluster-count) {
    pointer-events: none;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--color-on-accent);
  }
</style>
