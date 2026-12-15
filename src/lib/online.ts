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
};

export const BASEMAPS: readonly BasemapInfo[] = [
  {
    id: 'usgs',
    label: 'Aerial photos (US)',
    maxzoom: 16,
    credit: 'USDA, USGS The National Map: Orthoimagery',
  },
  {
    id: 'eox2016',
    label: 'Satellite (world, 2016)',
    maxzoom: 15,
    credit:
      'EOxCloudless https://cloudless.eox.at by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2016)',
  },
  { id: 'osm', label: 'Street map', maxzoom: 19, credit: '© OpenStreetMap contributors' },
];

/** The aerial photos are the default: most work here is drawn over imagery. */
export const DEFAULT_BASEMAP: Basemap = 'usgs';

/** Native code serves the person's own source up to this zoom. */
export const CUSTOM_MAXZOOM = 19;

/** Details of one map; the person's own source shows only its host and the credit they entered. */
export function basemapInfo(id: Basemap, custom: CustomImagery | null = null): BasemapInfo {
  if (id === 'custom' && custom) {
    return { id, label: `Own source (${custom.host})`, maxzoom: CUSTOM_MAXZOOM, credit: custom.credit };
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
