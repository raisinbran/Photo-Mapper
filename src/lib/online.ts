/** Scheme of the in-app tile protocol; the renderer never builds a network URL. */
export const TILE_SCHEME = 'pmtile';

/**
 * The online maps the app can show. Native code holds each tile service's host (and any key); the
 * window names it only. The two Google maps are the exception: they are Google's own embedded map
 * page, shown under the app's map, and the window builds that page's address itself.
 */
export type Basemap =
  | 'usgs'
  | 'eox2016'
  | 'osm'
  | 'google'
  | 'google-map'
  | 'google-terrain'
  | 'esri'
  | 'esri-hybrid'
  | 'esri-outdoor'
  | 'esri-streets'
  | 'esri-light-gray'
  | 'esri-dark-gray'
  | 'maptiler-streets'
  | 'maptiler-dataviz'
  | 'usgs-topo'
  | 'maptiler'
  | 'maptiler-hybrid'
  | 'maptiler-streets'
  | 'maptiler-topo'
  | 'maptiler-outdoor'
  | 'custom';

/** Google's embedded maps: satellite, street and terrain. */
export type GoogleMap = 'google' | 'google-map' | 'google-terrain';

/** The tile services that need the person's own key; native code keeps the key. */
export type KeyedService = 'esri' | 'maptiler';

/** The service whose key a map uses (Esri or MapTiler), or null for a map that needs none. */
export function keyedService(id: Basemap | null): KeyedService | null {
  if (id && id.startsWith('esri')) return 'esri';
  if (id && id.startsWith('maptiler')) return 'maptiler';
  return null;
}

/** Which keyed services have a key saved, as native code reports it (never the keys). */
export type MapKeys = { esri: boolean; maptiler: boolean };

export const NO_KEYS: MapKeys = { esri: false, maptiler: false };

export function readKeys(value: unknown): MapKeys {
  const v = (value ?? {}) as Partial<MapKeys>;
  return { esri: v.esri === true, maptiler: v.maptiler === true };
}

/** The person's own imagery source as native code reports it: never the address, which may hold a key. */
export type CustomImagery = { host: string; credit: string; id: string };

export type BasemapInfo = {
  /** Which of the picker's groups it is in; none for the person's own source. */
  kind?: 'aerial' | 'street' | 'terrain';
  id: Basemap;
  /** Shown in the map picker. */
  label: string;
  /** Highest zoom the native side serves; the map enlarges the last level beyond it. */
  maxzoom: number;
  /** The credit the service asks for, shown on the map while it is on. */
  credit: string;
  /**
   * The line shown on the map, with `credit` a click away; only where the terms allow it.
   * Printed pages always carry the full credit.
   */
  short?: string;
  /**
   * Covers only part of the world, so a missing tile can mean "no imagery here". Matches the
   * native side, which reports a 404 as missing for these services only.
   */
  gaps: boolean;
  /**
   * The deepest tile zoom that pictures the whole world, for a service whose deeper tiles are
   * see-through or absent in places. A layer at this zoom shows through from underneath.
   */
  floor?: number;
  /** Google's own map page shown under the app's map, rather than tiles through native code. */
  embed: boolean;
  /** Shown only once the person saved their own key for it in Settings. */
  needsKey: boolean;
  /** Pixel size of the service's tiles, when not 256 (Esri's Static Basemap Tiles are 512). */
  tileSize?: 512;
  /** The native source of the map's tiles, when it is not the map's own id. */
  tiles?: string;
  /** The native source of labels drawn over the map (Esri's imagery labels). */
  labels?: string;
};

/**
 * Deepest app zoom used with the Google embed (Google's step 20). Kept below what Google can
 * serve in many places, so the embed rarely has to stop short of the app's map.
 */
export const GOOGLE_MAXZOOM = 19;

/**
 * Deepest app zoom used with Google's terrain map (Google's step 13). In the Windows V1 run (PR 244)
 * Google's terrain page showed relief at app zoom 8 and 10, faintly at 12, and flat land cover with
 * no relief from 13 on, so the map stops where the terrain still shows.
 */
export const GOOGLE_TERRAIN_MAXZOOM = 12;

/** Deepest app zoom used with one of Google's embedded maps. */
export function googleMaxZoom(id: GoogleMap): number {
  return id === 'google-terrain' ? GOOGLE_TERRAIN_MAXZOOM : GOOGLE_MAXZOOM;
}

/** Esri's credit for its Outdoor map and its imagery labels, as its service metadata gives it. */
const ESRI_MAP_SOURCES = 'Esri, TomTom, Garmin, FAO, NOAA, USGS, © OpenStreetMap contributors, and the GIS User Community';
const ESRI_IMAGERY = 'Esri, Vantor, Earthstar Geographics, and the GIS User Community';
const ESRI_STREET_SOURCES = 'Esri, TomTom, Garmin, FAO, NOAA, USGS, © OpenStreetMap contributors, and the GIS User Community';
const MAPTILER_CREDIT = '© MapTiler © OpenStreetMap contributors';

export const BASEMAPS: readonly BasemapInfo[] = [
  {
    id: 'usgs',
    kind: 'aerial',
    label: 'Aerial photos (USGS, detailed in US only)',
    maxzoom: 16,
    // The service's own credit, then the acknowledgement USGS asks for (issue 196). A page prints the first part only.
    credit:
      'USDA, USGS The National Map: Orthoimagery. Map services and data available from U.S. Geological Survey, National Geospatial Program.',
    short: 'USDA, USGS The National Map',
    gaps: true,
    // Offshore and abroad, zoom 9 and deeper come back see-through or not at all (2026-12-25).
    floor: 8,
    embed: false,
    needsKey: false,
  },
  {
    id: 'eox2016',
    kind: 'aerial',
    label: 'Satellite (EOX 2016, worldwide, low detail)',
    maxzoom: 14,
    // The 2016 layer's own credit in EOX's licence table, which names data from both years.
    credit:
      'EOxCloudless https://cloudless.eox.at by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2016 & 2017), CC BY 4.0',
    short: 'EOxCloudless by EOX (Copernicus Sentinel data 2016 & 2017), CC BY 4.0',
    gaps: false,
    embed: false,
    needsKey: false,
  },
  {
    id: 'google',
    kind: 'aerial',
    label: 'Google satellite',
    // In the app's zoom steps; Google's own steps are one higher (see `googleEmbedUrl`).
    maxzoom: GOOGLE_MAXZOOM,
    // Google shows its own logo and copyright inside its map; the app must not cover or crop them.
    credit: 'Google',
    gaps: false,
    embed: true,
    needsKey: false,
  },
  {
    id: 'esri',
    kind: 'aerial',
    label: 'Esri World Imagery (your key)',
    maxzoom: 19,
    // Esri's attribution rules: "Powered by Esri" plus the service's own source credit.
    credit: `Powered by Esri | ${ESRI_IMAGERY}`,
    gaps: false,
    embed: false,
    needsKey: true,
  },
  {
    id: 'esri-hybrid',
    kind: 'aerial',
    label: 'Esri imagery with labels (your key)',
    maxzoom: 19,
    credit: `Powered by Esri | ${ESRI_IMAGERY}; labels: ${ESRI_MAP_SOURCES}`,
    gaps: false,
    embed: false,
    needsKey: true,
    tiles: 'esri',
    labels: 'esri-labels',
  },
  {
    id: 'maptiler',
    kind: 'aerial',
    label: 'MapTiler satellite (your key)',
    maxzoom: 19,
    credit: MAPTILER_CREDIT,
    // MapTiler answers 204 (no content) for a tile it has nothing for.
    gaps: true,
    embed: false,
    needsKey: true,
  },
  {
    id: 'maptiler-hybrid',
    kind: 'aerial',
    label: 'MapTiler hybrid (your key)',
    maxzoom: 19,
    credit: MAPTILER_CREDIT,
    gaps: true,
    embed: false,
    needsKey: true,
  },
  {
    id: 'osm',
    kind: 'street',
    label: 'Street map (OpenStreetMap)',
    maxzoom: 19,
    credit: '© OpenStreetMap contributors',
    gaps: false,
    embed: false,
    needsKey: false,
  },
  {
    id: 'google-map',
    kind: 'street',
    label: 'Google street map',
    maxzoom: GOOGLE_MAXZOOM,
    credit: 'Google',
    gaps: false,
    embed: true,
    needsKey: false,
  },
  {
    id: 'esri-streets',
    kind: 'street',
    label: 'Esri street map (your key)',
    maxzoom: 19,
    credit: `Powered by Esri | Sources: ${ESRI_STREET_SOURCES}`,
    gaps: false,
    embed: false,
    needsKey: true,
    tileSize: 512,
  },
  {
    id: 'esri-light-gray',
    kind: 'street',
    label: 'Esri light gray map (your key)',
    maxzoom: 19,
    credit: `Powered by Esri | Sources: ${ESRI_STREET_SOURCES}`,
    gaps: false,
    embed: false,
    needsKey: true,
    tileSize: 512,
  },
  {
    id: 'esri-dark-gray',
    kind: 'street',
    label: 'Esri dark gray map (your key)',
    maxzoom: 19,
    credit: `Powered by Esri | Sources: ${ESRI_STREET_SOURCES}`,
    gaps: false,
    embed: false,
    needsKey: true,
    tileSize: 512,
  },
  {
    id: 'maptiler-streets',
    kind: 'street',
    label: 'MapTiler street map (your key)',
    maxzoom: 19,
    credit: MAPTILER_CREDIT,
    gaps: true,
    embed: false,
    needsKey: true,
  },
  {
    id: 'maptiler-dataviz',
    kind: 'street',
    label: 'MapTiler light map (your key)',
    maxzoom: 19,
    credit: MAPTILER_CREDIT,
    gaps: true,
    embed: false,
    needsKey: true,
  },
  {
    id: 'google-terrain',
    kind: 'terrain',
    label: 'Google terrain',
    maxzoom: GOOGLE_TERRAIN_MAXZOOM,
    credit: 'Google',
    gaps: false,
    embed: true,
    needsKey: false,
  },
  {
    id: 'esri-outdoor',
    kind: 'terrain',
    label: 'Esri outdoor (your key)',
    maxzoom: 19,
    credit: `Powered by Esri | Sources: ${ESRI_MAP_SOURCES}`,
    gaps: false,
    embed: false,
    needsKey: true,
    tileSize: 512,
  },
  {
    id: 'usgs-topo',
    kind: 'terrain',
    label: 'USGS topographic map (detailed in US only)',
    maxzoom: 16,
    credit: 'USGS The National Map: USGS Topo. Map services and data available from U.S. Geological Survey, National Geospatial Program.',
    short: 'USGS The National Map',
    gaps: true,
    // Abroad, zoom 9 and deeper come back as nothing; to zoom 8 the map shows everywhere.
    floor: 8,
    embed: false,
    needsKey: false,
  },
  {
    id: 'maptiler-topo',
    kind: 'terrain',
    label: 'MapTiler topo (your key)',
    maxzoom: 19,
    credit: MAPTILER_CREDIT,
    gaps: true,
    embed: false,
    needsKey: true,
  },
  {
    id: 'maptiler-outdoor',
    kind: 'terrain',
    label: 'MapTiler outdoor (your key)',
    maxzoom: 19,
    credit: MAPTILER_CREDIT,
    gaps: true,
    embed: false,
    needsKey: true,
  },
];

/** The aerial photos are the default: most work here is drawn over imagery. */
export const DEFAULT_BASEMAP: Basemap = 'usgs';

/** Native code serves the person's own source up to this zoom. */
export const CUSTOM_MAXZOOM = 19;

/** Details of one map; the person's own source shows only its host and the credit they entered. */
export function basemapInfo(id: Basemap, custom: CustomImagery | null = null): BasemapInfo {
  if (id === 'custom' && custom) {
    return {
      id,
      label: `Own source (${custom.host})`,
      maxzoom: CUSTOM_MAXZOOM,
      credit: custom.credit,
      gaps: false,
      embed: false,
      needsKey: false,
    };
  }
  return BASEMAPS.find((b) => b.id === id) ?? BASEMAPS[0];
}

/** Whether a key is saved for `id`; true for maps that need none. */
export function hasKey(id: Basemap, keys: MapKeys): boolean {
  const service = keyedService(id);
  return service ? keys[service] : true;
}

/** A line of the picker: `needs` says what to do first, on a map that can't be picked yet. */
export type PickerMap = BasemapInfo & { needs: string | null };

/**
 * The picker's maps in the groups it divides them into: the kinds in turn, then the person's own.
 * A map that needs a key or a source is listed all the same, greyed out, so that people know it is
 * there (owner, 2026-12-30).
 */
export function basemapGroups(custom: CustomImagery | null, keys: MapKeys = NO_KEYS): PickerMap[][] {
  const list: PickerMap[] = BASEMAPS.map((b) => {
    const service = keyedService(b.id);
    const name = service === 'esri' ? 'Esri' : 'MapTiler';
    return { ...b, needs: hasKey(b.id, keys) ? null : `Unset: add your ${name} key in Settings.` };
  });
  list.push(
    custom
      ? { ...basemapInfo('custom', custom), needs: null }
      : { ...basemapInfo('usgs'), id: 'custom', kind: undefined, label: 'Own source', needs: 'Unset: add your source in Settings.' },
  );
  return (['aerial', 'street', 'terrain', undefined] as const)
    .map((kind) => list.filter((b) => b.kind === kind))
    .filter((group) => group.length > 0);
}

/** Every map that can be shown: keyed services only once their key is saved, the person's own last. */
export function basemapChoices(custom: CustomImagery | null, keys: MapKeys = NO_KEYS): BasemapInfo[] {
  const list = BASEMAPS.filter((b) => hasKey(b.id, keys));
  return custom ? [...list, basemapInfo('custom', custom)] : list;
}

/**
 * A stored choice, or the default for anything unknown. `custom` and the keyed services are kept:
 * whether they can still be shown is checked by `usableBasemap`.
 */
export function readBasemap(saved: string | null): Basemap {
  return saved === 'custom' || BASEMAPS.some((b) => b.id === saved) ? (saved as Basemap) : DEFAULT_BASEMAP;
}

/** The map to show: the person's own source only while one exists, a keyed service only while its key does. */
export function usableBasemap(choice: Basemap, custom: CustomImagery | null, keys: MapKeys = NO_KEYS): Basemap {
  if (choice === 'custom' && !custom) return DEFAULT_BASEMAP;
  return hasKey(choice, keys) ? choice : DEFAULT_BASEMAP;
}

/**
 * What this library agreed to, as the native side reports it. `street` is consent given before
 * the aerial and satellite services were offered: it covers OpenStreetMap only.
 */
export type OnlineScope = 'off' | 'street' | 'all';

export function readScope(value: unknown): OnlineScope {
  return value === 'street' || value === 'all' ? value : 'off';
}

/**
 * Whether `scope` lets the window ask for `id`. The native side checks this again for every tile;
 * the Google embed is loaded by the window itself, so this check is the only one it gets.
 */
export function permits(scope: OnlineScope, id: Basemap): boolean {
  return scope === 'all' || (scope === 'street' && id === 'osm');
}

/** The map actually shown for a choice: the street map while only it is agreed to. */
export function shownBasemap(scope: OnlineScope, chosen: Basemap): Basemap | null {
  if (scope === 'off') return null;
  return permits(scope, chosen) ? chosen : 'osm';
}

/**
 * The tile address template of a map layer. The person's own source is named by its configuration
 * id, which is new on every save, so a late answer for a replaced source can never be taken for
 * the current one: native code refuses an id that is no longer current.
 */
export function tileUrl(id: Basemap, own: CustomImagery | null = null): string {
  const name = id === 'custom' && own ? `custom-${own.id}` : (basemapInfo(id).tiles ?? id);
  return `${TILE_SCHEME}://${name}/{z}/{x}/{y}`;
}

/** The tile address template of the labels drawn over a map, or null for a map without them. */
export function labelsUrl(id: Basemap): string | null {
  const labels = id === 'custom' ? undefined : basemapInfo(id).labels;
  return labels ? `${TILE_SCHEME}://${labels}/{z}/{x}/{y}` : null;
}

/**
 * A map a page can be printed over: the name its map layer uses for its tiles, what the print
 * panel calls it, whether it is MapTiler, whose plans differ on printing, and whether it is
 * Google's embedded map, which is captured from the window instead of downloaded.
 */
export type PrintableMap = { source: string; label: string; maptiler: boolean; google: boolean };

/**
 * The map shown now as a page can print it, or null when nothing online is shown. Native code
 * fetches the same tiles for the page; Google's embedded map is captured from the window.
 */
export function printableMap(shown: Basemap | null, custom: CustomImagery | null): PrintableMap | null {
  if (!shown) return null;
  const info = basemapInfo(shown, custom);
  if (shown === 'custom' && !custom) return null;
  const source = shown === 'custom' && custom ? `custom-${custom.id}` : shown;
  return { source, label: info.label, maptiler: keyedService(shown) === 'maptiler', google: info.embed };
}

/** What the map's online layer was built from: the map, the own source and the key version. */
export type LayerBuild = { id: Basemap | null; own: CustomImagery | null; keyVersion: number };

/**
 * Whether the layer on the map still matches what should be shown. A replaced own source, or a
 * new key for a keyed service, needs a fresh layer: the old one keeps tiles (refused ones too)
 * that MapLibre would not ask for again.
 */
export function layerIsCurrent(shown: LayerBuild, want: LayerBuild): boolean {
  if (shown.id !== want.id) return false;
  if (want.id === 'custom' && shown.own !== want.own) return false;
  if (keyedService(want.id) && shown.keyVersion !== want.keyVersion) return false;
  return true;
}

/** The native refusal for a tile outside a service's coverage; the map just shows nothing there. */
export const MISSING_TILE = 'no map tile here';

/** The native refusal when a keyed service turned the key down (native `tiles::KEY_REFUSED`). */
export const KEY_REFUSED = 'the service refused the key, or its free allowance is used up';

/** Source, z, x and y from a `pmtile://source/z/x/y` URL, or null for anything else. */
export function parseTileUrl(url: string): { source: string; z: number; x: number; y: number } | null {
  const m =
    /^pmtile:\/\/(usgs|eox2016|osm|usgs-topo|esri|esri-outdoor|esri-streets|esri-light-gray|esri-dark-gray|esri-labels|maptiler|maptiler-hybrid|maptiler-topo|maptiler-outdoor|maptiler-streets|maptiler-dataviz|custom-[0-9a-f]{32})\/(\d{1,2})\/(\d{1,10})\/(\d{1,10})$/.exec(url);
  if (!m) return null;
  return { source: m[1], z: Number(m[2]), x: Number(m[3]), y: Number(m[4]) };
}

/**
 * What the map says about a failed online tile, for the map now shown. A missing tile from a
 * partial-coverage service (USGS answering 404) gets a neutral note: the service sent nothing for
 * part of the view. That is all it proves: a 404 may be a coverage gap or a fault, so the note
 * states what happened plus the service's known coverage, and never claims the whole view is
 * outside it. Anything else is "unavailable". Null for a tile the map no longer wants.
 */
export function tileTrouble(
  shown: Basemap,
  message: string,
): { kind: 'missing'; note: string } | { kind: 'key'; note: string } | { kind: 'unavailable' } | null {
  if (message.includes('AbortError') || message.includes('no longer wanted')) return null;
  if (message.includes(MISSING_TILE) && shown === 'usgs-topo') {
    return { kind: 'missing', note: 'No topographic map came back for part of this view. It covers the US only.' };
  }
  if (message.includes(MISSING_TILE) && shown === 'usgs') {
    return {
      kind: 'missing',
      note: 'No aerial photos came back for part of this view. They cover the US only; the EOX satellite map covers everywhere.',
    };
  }
  const service = keyedService(shown);
  if (message.includes(MISSING_TILE) && service === 'maptiler') {
    return { kind: 'missing', note: 'MapTiler sent no imagery for part of this view.' };
  }
  if (message.includes(KEY_REFUSED) && service) {
    // Esri's outdoor map and its labels come from its Static Basemap Tiles service, which the key
    // must be allowed to use as well.
    if (service === 'esri' && shown !== 'esri') {
      return {
        kind: 'key',
        note: 'Esri turned down your key, or its free allowance is used up. Check that Basemaps is turned on for the key in your Esri account.',
      };
    }
    const name = service === 'esri' ? 'Esri' : 'MapTiler';
    return {
      kind: 'key',
      note: `${name} turned down your key, or its free allowance is used up. Check the key in Settings, or pick another map.`,
    };
  }
  return { kind: 'unavailable' };
}

/** The furthest latitude north or south that Google's embedded page is centred on. */
export const GOOGLE_MAX_LAT = 85;

/**
 * The latitude Google's page is centred on for a map centred on `lat`. The app's map can be centred
 * a little nearer the poles (about 85.05°); there the map is moved back to this latitude, so the
 * page and the photos and drawings over it are placed for the same centre.
 */
export function embedLat(lat: number): number {
  return Math.max(-GOOGLE_MAX_LAT, Math.min(GOOGLE_MAX_LAT, lat));
}

/** Google's page for one view: its address, the centre that address names and the app's zoom. */
export type EmbedView = { src: string; lat: number; lng: number; zoom: number };

/**
 * The grid, in the app's map pixels at the page's zoom, that the centre sent to Google is rounded
 * to (owner decision, 2026-12-19). At zoom 19 a cell is about 19 m at the equator, and twice that
 * for each step out. The app's map stays where the person put it; the frame with Google's map is
 * shifted to match, outside Google's page, and the page is told nothing of the shift and has a size
 * that never depends on where in the cell the view is.
 */
export const EMBED_GRID = 128;

const worldSize = (zoom: number) => 512 * 2 ** zoom;
const toWorld = (lat: number, lng: number, size: number): [number, number] => {
  const rad = (lat * Math.PI) / 180;
  return [((lng + 180) / 360) * size, ((1 - Math.log(Math.tan(rad) + 1 / Math.cos(rad)) / Math.PI) / 2) * size];
};
const fromWorld = (x: number, y: number, size: number) => ({
  lng: (x / size) * 360 - 180,
  lat: (Math.atan(Math.sinh(Math.PI * (1 - (2 * y) / size))) * 180) / Math.PI,
});

/**
 * The `EMBED_GRID` corner nearest `lat`, `lng` at the app's zoom `zoom` (512-pixel steps, Web
 * Mercator), at most half a cell away on each axis. Where the nearest corner is past
 * `GOOGLE_MAX_LAT` (the place is within half a cell of 85°), the latitude is rounded to 85° itself
 * instead: the map cannot go past 85° to reach that corner, the next corner towards the equator
 * would be up to a whole cell away, and 85° lies between the place and the corner, so it is nearer
 * than half a cell and still tells Google nothing finer than which cell the place is in.
 */
export function snapEmbedCentre(lat: number, lng: number, zoom: number): { lat: number; lng: number } {
  const size = worldSize(zoom);
  const [x, y] = toWorld(lat, lng, size);
  const snapped = fromWorld(Math.round(x / EMBED_GRID) * EMBED_GRID, Math.round(y / EMBED_GRID) * EMBED_GRID, size);
  return Math.abs(snapped.lat) > GOOGLE_MAX_LAT ? { lat: Math.sign(snapped.lat) * GOOGLE_MAX_LAT, lng: snapped.lng } : snapped;
}

/**
 * The `EMBED_GRID` corner at or south and east of `lat`, `lng` at the app's zoom `zoom`: the centre
 * Google's page is made for. The app then shifts the map inside the page by the difference, less
 * than a cell each way, always towards the south and east, where the page has a spare cell on its
 * other side to cover the gap (see `MapView`).
 */
export function embedCorner(lat: number, lng: number, zoom: number): { lat: number; lng: number } {
  const size = worldSize(zoom);
  const [x, y] = toWorld(lat, lng, size);
  // A place on a corner, give or take rounding, stays there.
  const up = (v: number) => Math.ceil((v - 1e-3) / EMBED_GRID) * EMBED_GRID;
  return fromWorld(up(x), up(y), size);
}

/**
 * Google's embedded map page centred on `lat`, `lng`, at the app's zoom `zoom`. Google's map pages
 * use 256-pixel steps and the app's map 512-pixel ones, so Google's step is the app's plus one; the
 * app keeps a whole zoom step while Google is shown, so the two line up. `t=k` is satellite,
 * `t=m` the street map and `t=p` the terrain map. This is Google's plain embed page, which needs no key; its address format
 * is not documented by Google. The centre is rounded to the grid first (`snapEmbedCentre`), so
 * Google is not sent the exact place, such as a photo's position after Show on map. The centre returned is the
 * one the address sends, kept within Google's range and to the six decimals written, so photos,
 * drawings and printed pictures are placed where Google drew rather than where the map was asked
 * to go.
 */
export function embedView(id: GoogleMap, lat: number, lng: number, zoom: number): EmbedView {
  const finite = (n: number) => (Number.isFinite(n) ? n : 0);
  const app = Math.max(0, Math.min(googleMaxZoom(id), Math.round(finite(zoom))));
  const wrapped = ((((finite(lng) + 180) % 360) + 360) % 360) - 180;
  const snapped = snapEmbedCentre(embedLat(finite(lat)), wrapped, app);
  const la = embedLat(snapped.lat).toFixed(6);
  const ln = (snapped.lng >= 180 ? snapped.lng - 360 : snapped.lng).toFixed(6);
  const t = id === 'google' ? 'k' : id === 'google-terrain' ? 'p' : 'm';
  return {
    src: `https://www.google.com/maps?ll=${la},${ln}&z=${Math.max(1, app + 1)}&t=${t}&output=embed`,
    lat: Number(la),
    lng: Number(ln),
    zoom: app,
  };
}

/**
 * Google's page for the app's map centred on `lat`, `lng`, for a page `cutX` px wider than the map
 * on its left and `cutY` px taller at its top, so its centre sits half of each left of and above the
 * map's centre. The same page `embedView` gives for the place under the page's centre, worked out
 * without moving the map there.
 */
export function embedViewAt(id: GoogleMap, lat: number, lng: number, zoom: number, cutX: number, cutY: number): EmbedView {
  const size = worldSize(zoom);
  const [x, y] = toWorld(lat, lng, size);
  const c = fromWorld(x - cutX / 2, y - cutY / 2, size);
  return embedView(id, c.lat, c.lng, zoom);
}

/** The address of Google's embedded map page for a view (see `embedView`). */
export function googleEmbedUrl(id: GoogleMap, lat: number, lng: number, zoom: number): string {
  return embedView(id, lat, lng, zoom).src;
}
