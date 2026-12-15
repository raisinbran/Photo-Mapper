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

export function basemapInfo(id: Basemap): BasemapInfo {
  return BASEMAPS.find((b) => b.id === id) ?? BASEMAPS[0];
}

/** A stored choice, or the default for anything unknown. */
export function readBasemap(saved: string | null): Basemap {
  return BASEMAPS.some((b) => b.id === saved) ? (saved as Basemap) : DEFAULT_BASEMAP;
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
): { kind: 'missing'; note: string } | { kind: 'unavailable' } | null {
  if (message.includes('AbortError') || message.includes('no longer wanted')) return null;
  if (message.includes(MISSING_TILE) && basemapInfo(shown).gaps) {
    return {
      kind: 'missing',
      note: 'The aerial photo service sent no imagery for part of this view. It covers the US only; Satellite (world, 2016) covers everywhere.',
    };
  }
  return { kind: 'unavailable' };
}
