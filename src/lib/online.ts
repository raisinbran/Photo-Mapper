/** Scheme of the in-app tile protocol; the renderer never builds a network URL. */
export const TILE_SCHEME = 'pmtile';

/** The online maps the app can show. Native code holds each one's host; the window names it only. */
export type Basemap = 'usgs' | 'eox2016' | 'osm' | 'custom';

/** The person's own imagery source as native code reports it: never the address, which may hold a key. */
export type CustomImagery = { host: string; credit: string; id: string };

export type BasemapInfo = {
  id: Basemap;
  /** Shown in the map picker. */
  label: string;
  /** Highest zoom the native side serves; the map enlarges the last level beyond it. */
  maxzoom: number;
  /** The credit the service asks for, shown on the map while it is on. */
  credit: string;
  /**
   * Covers only part of the world, so a missing tile can mean "no imagery here". Matches the
   * native side, which reports a 404 as missing for these services only.
   */
  gaps: boolean;
};

export const BASEMAPS: readonly BasemapInfo[] = [
  {
    id: 'usgs',
    label: 'Aerial photos (US)',
    maxzoom: 16,
    credit: 'USDA, USGS The National Map: Orthoimagery',
    gaps: true,
  },
  {
    id: 'eox2016',
    label: 'Satellite (world, 2016)',
    maxzoom: 14,
    // The 2016 layer's own credit in EOX's licence table, which names data from both years.
    credit:
      'EOxCloudless https://cloudless.eox.at by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2016 & 2017), CC BY 4.0',
    gaps: false,
  },
  { id: 'osm', label: 'Street map', maxzoom: 19, credit: '© OpenStreetMap contributors', gaps: false },
];

/** The aerial photos are the default: most work here is drawn over imagery. */
export const DEFAULT_BASEMAP: Basemap = 'usgs';

/** Native code serves the person's own source up to this zoom. */
export const CUSTOM_MAXZOOM = 19;

/** Details of one map; the person's own source shows only its host and the credit they entered. */
export function basemapInfo(id: Basemap, custom: CustomImagery | null = null): BasemapInfo {
  if (id === 'custom' && custom) {
    return { id, label: `Own source (${custom.host})`, maxzoom: CUSTOM_MAXZOOM, credit: custom.credit, gaps: false };
  }
  return BASEMAPS.find((b) => b.id === id) ?? BASEMAPS[0];
}

/** Every map the picker offers, the person's own last. */
export function basemapChoices(custom: CustomImagery | null): BasemapInfo[] {
  return custom ? [...BASEMAPS, basemapInfo('custom', custom)] : [...BASEMAPS];
}

/** A stored choice, or the default for anything unknown. `custom` is kept: whether it still exists is checked by `usableBasemap`. */
export function readBasemap(saved: string | null): Basemap {
  return saved === 'custom' || BASEMAPS.some((b) => b.id === saved) ? (saved as Basemap) : DEFAULT_BASEMAP;
}

/** The map to show: the person's own source only while one exists. */
export function usableBasemap(choice: Basemap, custom: CustomImagery | null): Basemap {
  return choice === 'custom' && !custom ? DEFAULT_BASEMAP : choice;
}

/**
 * What this library agreed to, as the native side reports it. `street` is consent given before
 * the aerial and satellite services were offered: it covers OpenStreetMap only.
 */
export type OnlineScope = 'off' | 'street' | 'all';

export function readScope(value: unknown): OnlineScope {
  return value === 'street' || value === 'all' ? value : 'off';
}

/** Whether `scope` lets the window ask for `id`. The native side checks this again. */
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
  const name = id === 'custom' && own ? `custom-${own.id}` : id;
  return `${TILE_SCHEME}://${name}/{z}/{x}/{y}`;
}

/** The native refusal for a tile outside a service's coverage; the map just shows nothing there. */
export const MISSING_TILE = 'no map tile here';

/** Source, z, x and y from a `pmtile://source/z/x/y` URL, or null for anything else. */
export function parseTileUrl(url: string): { source: string; z: number; x: number; y: number } | null {
  const m = /^pmtile:\/\/(usgs|eox2016|osm|custom-[0-9a-f]{32})\/(\d{1,2})\/(\d{1,10})\/(\d{1,10})$/.exec(url);
  if (!m) return null;
  return { source: m[1], z: Number(m[2]), x: Number(m[3]), y: Number(m[4]) };
}

/**
 * Which tiles of a partial-coverage service came back with imagery and which were missing, so the
 * map can say "no imagery here" once for a whole view instead of warning per tile. A view counts
 * as empty only when every tile in it that has an answer was missing; tiles not yet answered do
 * not count, so a view that is still loading, or that mixes covered and uncovered ground, is never
 * called empty.
 */
export class Coverage {
  private answers = new Map<string, boolean>();
  private lastZoom = new Map<string, number>();

  constructor(private readonly limit = 4096) {}

  record(source: string, z: number, x: number, y: number, hasImagery: boolean): void {
    if (this.answers.size >= this.limit) this.answers.clear();
    this.answers.set(`${source}/${z}/${x}/${y}`, hasImagery);
    this.lastZoom.set(source, z);
  }

  /** True when `source` answered for this view and every answer was "missing". */
  empty(source: Basemap, view: { west: number; south: number; east: number; north: number }): boolean {
    const z = this.lastZoom.get(source);
    if (z === undefined) return false;
    const [x0, y0] = tileOf(z, view.west, view.north);
    const [x1, y1] = tileOf(z, view.east, view.south);
    if ((x1 - x0 + 1) * (y1 - y0 + 1) > 256) return false;
    let missing = 0;
    for (let x = x0; x <= x1; x++) {
      for (let y = y0; y <= y1; y++) {
        const answer = this.answers.get(`${source}/${z}/${x}/${y}`);
        if (answer === true) return false;
        if (answer === false) missing++;
      }
    }
    return missing > 0;
  }
}

/** The Web Mercator tile holding a point at zoom `z`, clamped to the grid. */
function tileOf(z: number, lon: number, lat: number): [number, number] {
  const n = 2 ** z;
  const clampedLat = Math.max(-85.0511, Math.min(85.0511, lat));
  const r = (clampedLat * Math.PI) / 180;
  const x = Math.floor(((lon + 180) / 360) * n);
  const y = Math.floor(((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * n);
  const clamp = (v: number) => Math.max(0, Math.min(n - 1, v));
  return [clamp(x), clamp(y)];
}

/** One record for the whole window: the tile protocol is registered once for every map. */
export const coverage = new Coverage();

/** Shown once for a view of a partial-coverage map that has no imagery. */
export function noImageryNote(id: Basemap): string {
  return id === 'usgs'
    ? 'No aerial photos here: the USGS service covers the US only. Satellite (world, 2016) covers everywhere.'
    : `${basemapInfo(id).label} has no imagery here.`;
}
