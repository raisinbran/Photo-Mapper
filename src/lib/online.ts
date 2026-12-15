/** Scheme of the in-app tile protocol; the renderer never builds a network URL. */
export const TILE_SCHEME = 'pmtile';

/** The online maps the app can show. Native code holds each one's host; the window names it only. */
export type Basemap = 'usgs' | 'eox2016' | 'osm';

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

export function basemapInfo(id: Basemap): BasemapInfo {
  return BASEMAPS.find((b) => b.id === id) ?? BASEMAPS[0];
}

/** A stored choice, or the default for anything unknown. */
export function readBasemap(saved: string | null): Basemap {
  return BASEMAPS.some((b) => b.id === saved) ? (saved as Basemap) : DEFAULT_BASEMAP;
}

export function tileUrl(id: Basemap): string {
  return `${TILE_SCHEME}://${id}/{z}/{x}/{y}`;
}

/** The native refusal for a tile outside a service's coverage; the map just shows nothing there. */
export const MISSING_TILE = 'no map tile here';

/** Source, z, x and y from a `pmtile://source/z/x/y` URL, or null for anything else. */
export function parseTileUrl(url: string): { source: Basemap; z: number; x: number; y: number } | null {
  const m = /^pmtile:\/\/(usgs|eox2016|osm)\/(\d{1,2})\/(\d{1,10})\/(\d{1,10})$/.exec(url);
  if (!m) return null;
  return { source: m[1] as Basemap, z: Number(m[2]), x: Number(m[3]), y: Number(m[4]) };
}
