import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
  keyedService,
  labelsUrl,
  printableMap,
  BASEMAPS,
  DEFAULT_BASEMAP,
  basemapChoices,
  basemapGroups,
  basemapInfo,
  layerIsCurrent,
  embedLat,
  embedView,
  EMBED_GRID,
  embedCorner,
  snapEmbedCentre,
  googleEmbedUrl,
  KEY_REFUSED,
  NO_KEYS,
  parseTileUrl,
  readKeys,
  permits,
  readBasemap,
  readScope,
  shownBasemap,
  tileTrouble,
  tileUrl,
  usableBasemap,
} from './online';

describe('parseTileUrl', () => {
  it('reads the source, z, x and y', () => {
    expect(parseTileUrl('pmtile://osm/4/5/6')).toEqual({ source: 'osm', z: 4, x: 5, y: 6 });
    expect(parseTileUrl('pmtile://usgs/16/1/2')).toEqual({ source: 'usgs', z: 16, x: 1, y: 2 });
    expect(parseTileUrl('pmtile://eox2016/0/0/0')).toEqual({ source: 'eox2016', z: 0, x: 0, y: 0 });
  });
  it('rejects other schemes, sources, hosts, extra parts and non-numbers', () => {
    for (const bad of [
      'https://tile.openstreetmap.org/4/5/6.png',
      'pmosm://4/5/6',
      'pmtile://4/5/6',
      'pmtile://eox2018/4/5/6',
      'pmtile://example.com/4/5/6',
      'pmtile://osm/4/5/6.png',
      'pmtile://osm/4/5',
      'pmtile://osm/4/5/6/7',
      'pmtile://osm/a/b/c',
      'pmtile://osm/-1/0/0',
      'pmtile://osm/4/5/6?x=1',
      '',
    ]) {
      expect(parseTileUrl(bad)).toBeNull();
    }
  });
  it('round-trips every tile source through its tile address', () => {
    for (const b of BASEMAPS.filter((m) => !m.embed)) {
      const url = tileUrl(b.id).replace('{z}', '3').replace('{x}', '1').replace('{y}', '2');
      expect(parseTileUrl(url)).toEqual({ source: b.tiles ?? b.id, z: 3, x: 1, y: 2 });
      const labels = labelsUrl(b.id)?.replace('{z}', '3').replace('{x}', '1').replace('{y}', '2');
      if (labels) expect(parseTileUrl(labels)).toEqual({ source: b.labels, z: 3, x: 1, y: 2 });
    }
  });
});

describe('basemap choice', () => {
  it('defaults to the aerial photos and ignores unknown stored values', () => {
    expect(DEFAULT_BASEMAP).toBe('usgs');
    expect(readBasemap(null)).toBe('usgs');
    expect(readBasemap('satellite')).toBe('usgs');
    expect(readBasemap('eox2016')).toBe('eox2016');
    expect(readBasemap('osm')).toBe('osm');
    expect(readBasemap('google')).toBe('google');
    expect(readBasemap('esri')).toBe('esri');
  });
  it('gives each source the credit its terms ask for', () => {
    expect(basemapInfo('usgs').credit).toBe(
      'USDA, USGS The National Map: Orthoimagery. Map services and data available from U.S. Geological Survey, National Geospatial Program.',
    );
    expect(basemapInfo('eox2016').credit).toBe(
      'EOxCloudless https://cloudless.eox.at by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2016 & 2017), CC BY 4.0',
    );
    expect(basemapInfo('osm').credit).toMatch(/OpenStreetMap contributors/);
    expect(basemapInfo('esri').credit).toMatch(/^Powered by Esri \| Esri, Vantor, Earthstar Geographics/);
    expect(basemapInfo('maptiler').credit).toBe('© MapTiler © OpenStreetMap contributors');
  });
  it.each(['esri-streets', 'esri-light-gray', 'esri-dark-gray'] as const)('shows the full Esri item credit for %s', (id) => {
    expect(basemapInfo(id).credit).toBe(
      'Powered by Esri | Sources: Esri, TomTom, Garmin, FAO, NOAA, USGS, © OpenStreetMap contributors, and the GIS User Community',
    );
  });
  it('shortens only the on-map line of the credits whose terms allow it', () => {
    expect(BASEMAPS.flatMap((b) => (b.short ? [[b.id, b.short]] : []))).toEqual([
      ['usgs', 'USDA, USGS The National Map'],
      ['eox2016', 'EOxCloudless by EOX (Copernicus Sentinel data 2016 & 2017), CC BY 4.0'],
      ['usgs-topo', 'USGS The National Map'],
    ]);
  });
  it('matches the native zoom limits', () => {
    expect(BASEMAPS.map((b) => [b.id, b.maxzoom])).toEqual([
      ['usgs', 16],
      ['eox2016', 14],
      ['google', 19],
      ['esri', 19],
      ['esri-hybrid', 19],
      ['maptiler', 19],
      ['maptiler-hybrid', 19],
      ['osm', 19],
      ['google-map', 19],
      ['esri-streets', 19],
      ['esri-light-gray', 19],
      ['esri-dark-gray', 19],
      ['maptiler-streets', 19],
      ['maptiler-dataviz', 19],
      ['esri-outdoor', 19],
      ['usgs-topo', 16],
      ['maptiler-topo', 19],
      ['maptiler-outdoor', 19],
    ]);
  });
});

describe('basemapGroups', () => {
  it('declares each picker ID exactly once in the Basemap union and the catalog', () => {
    // TypeScript silently collapses duplicate union members before type checking.
    const source = readFileSync(new URL('./online.ts', import.meta.url), 'utf8');
    const union = source.match(/export type Basemap\s*=([^;]+);/)![1];
    const declared = Array.from(union.matchAll(/'([^']+)'/g), (m) => m[1]);
    const ids = [...BASEMAPS.map((map) => map.id), 'custom'];
    expect(new Set(ids).size).toBe(ids.length);
    expect(declared.sort()).toEqual(ids.sort());
  });
  it('parts aerial, street and terrain maps, the own source last', () => {
    const own = { host: 'tiles.example.com', credit: 'Synthetic', id: 'x' };
    expect(basemapGroups(own as never).map((g) => g.map((b) => b.id))).toEqual([
      ['usgs', 'eox2016', 'google', 'esri', 'esri-hybrid', 'maptiler', 'maptiler-hybrid'],
      ['osm', 'google-map', 'esri-streets', 'esri-light-gray', 'esri-dark-gray', 'maptiler-streets', 'maptiler-dataviz'],
      ['esri-outdoor', 'usgs-topo', 'maptiler-topo', 'maptiler-outdoor'],
      ['custom'],
    ]);
  });

  it('lists a map without its key or source, saying what to do first', () => {
    const all = basemapGroups(null, { esri: true, maptiler: false }).flat();
    const needs = (id: string) => all.find((b) => b.id === id)!.needs;
    expect(needs('esri')).toBeNull();
    expect(needs('usgs')).toBeNull();
    expect(needs('maptiler')).toBe('Unset: add your MapTiler key in Settings.');
    expect(needs('custom')).toBe('Unset: add your source in Settings.');
  });
});

describe('consent scope', () => {
  it('reads only the three known values; anything else is off', () => {
    expect(readScope('all')).toBe('all');
    expect(readScope('street')).toBe('street');
    for (const v of ['off', 'on', true, false, '', null, undefined, 'ALL']) expect(readScope(v)).toBe('off');
  });
  it('lets earlier street-only consent show the street map and nothing else', () => {
    expect(BASEMAPS.filter((b) => permits('street', b.id)).map((b) => b.id)).toEqual(['osm']);
    expect(BASEMAPS.every((b) => permits('all', b.id))).toBe(true);
    expect(BASEMAPS.some((b) => permits('off', b.id))).toBe(false);
  });
  it('shows the pick when agreed, the street map for street-only consent, nothing when off', () => {
    // A library with no stored pick and full consent gets the aerial photos.
    expect(shownBasemap('all', readBasemap(null))).toBe('usgs');
    expect(shownBasemap('all', 'eox2016')).toBe('eox2016');
    expect(shownBasemap('street', readBasemap(null))).toBe('osm');
    expect(shownBasemap('street', 'eox2016')).toBe('osm');
    expect(shownBasemap('off', 'osm')).toBeNull();
  });
});

describe('tile trouble', () => {
  const missing = 'no map tile here';

  it('only the aerial photos and MapTiler have gaps', () => {
    expect(BASEMAPS.filter((b) => b.gaps).map((b) => b.id)).toEqual([
      'usgs',
      'maptiler',
      'maptiler-hybrid',
      'maptiler-streets',
      'maptiler-dataviz',
      'usgs-topo',
      'maptiler-topo',
      'maptiler-outdoor',
    ]);
  });
  it('names the service for a gap in MapTiler and for a turned-down key', () => {
    expect(tileTrouble('maptiler', missing)).toEqual({ kind: 'missing', note: 'MapTiler sent no imagery for part of this view.' });
    const esri = tileTrouble('esri', `Error: the map service sent an unusable tile: ${KEY_REFUSED}`);
    expect(esri?.kind).toBe('key');
    if (esri?.kind === 'key') expect(esri.note).toMatch(/^Esri turned down your key/);
    expect(tileTrouble('maptiler', KEY_REFUSED)?.kind).toBe('key');
    expect(tileTrouble('esri', missing)).toEqual({ kind: 'unavailable' });
    expect(tileTrouble('osm', KEY_REFUSED)).toEqual({ kind: 'unavailable' });
  });
  it('says what happened for a missing aerial tile, without claiming the view is outside coverage', () => {
    const t = tileTrouble('usgs', `Error: ${missing}`);
    expect(t?.kind).toBe('missing');
    if (t?.kind !== 'missing') return;
    expect(t.note).toMatch(/No aerial photos came back for part of this view/);
    expect(t.note).toMatch(/cover the US only/);
    expect(t.note).not.toMatch(/No aerial photos here/);
  });
  it('treats every other failure, and a "missing" from a worldwide map, as unavailable', () => {
    expect(tileTrouble('usgs', 'the map service sent an unusable tile: status 500')).toEqual({ kind: 'unavailable' });
    expect(tileTrouble('eox2016', 'the map service sent an unusable tile: status 404')).toEqual({ kind: 'unavailable' });
    expect(tileTrouble('osm', missing)).toEqual({ kind: 'unavailable' });
    expect(tileTrouble('eox2016', missing)).toEqual({ kind: 'unavailable' });
  });
  it('words a missing USGS topo tile as a US-only map and sends an Esri street map key problem to Basemaps', () => {
    expect(tileTrouble('usgs-topo', missing)).toMatchObject({ kind: 'missing', note: expect.stringMatching(/US only/) });
    expect(tileTrouble('esri-light-gray', KEY_REFUSED)).toMatchObject({ kind: 'key', note: expect.stringMatching(/Basemaps/) });
    expect(parseTileUrl('pmtile://esri-dark-gray/3/1/2')).toEqual({ source: 'esri-dark-gray', z: 3, x: 1, y: 2 });
    expect(printableMap('maptiler-streets', null)).toMatchObject({ source: 'maptiler-streets', maptiler: true });
    expect(printableMap('esri-streets', null)).toMatchObject({ maptiler: false });
  });
  it('ignores tiles the map stopped wanting', () => {
    expect(tileTrouble('usgs', 'AbortError: Tile no longer wanted.')).toBeNull();
  });
});

describe('own imagery source', () => {
  it('never explains a missing tile from the own source as a coverage gap', () => {
    expect(tileTrouble('custom', 'Error: no map tile here')).toEqual({ kind: 'unavailable' });
  });
  const own = { host: 'tiles.example.com', credit: 'Example Imagery Co.', id: 'a'.repeat(32) };
  it('is offered only while one is saved, labelled by host, with the credit the person entered', () => {
    expect(basemapChoices(null).map((b) => b.id)).toEqual(['usgs', 'eox2016', 'google', 'osm', 'google-map', 'usgs-topo']);
    const choices = basemapChoices(own);
    expect(choices.map((b) => b.id)).toEqual(['usgs', 'eox2016', 'google', 'osm', 'google-map', 'usgs-topo', 'custom']);
    expect(choices.at(-1)).toMatchObject({ label: 'Own source (tiles.example.com)', maxzoom: 19, credit: own.credit });
    expect(basemapInfo('custom', null).id).toBe('usgs');
  });
  it('addresses tiles by name only, never by a template or host', () => {
    const named = `custom-${own.id}`;
    expect(tileUrl('custom', own)).toBe(`pmtile://${named}/{z}/{x}/{y}`);
    expect(parseTileUrl(`pmtile://${named}/3/1/2`)).toEqual({ source: named, z: 3, x: 1, y: 2 });
    expect(tileUrl('custom', { ...own, id: 'b'.repeat(32) })).not.toBe(tileUrl('custom', own));
    for (const bad of ['pmtile://custom/3/1/2', 'pmtile://custom-xyz/3/1/2', `pmtile://custom-${'A'.repeat(32)}/3/1/2`]) {
      expect(parseTileUrl(bad)).toBeNull();
    }
  });
  it('keeps the stored choice but only shows it while the source exists', () => {
    expect(readBasemap('custom')).toBe('custom');
    expect(usableBasemap('custom', own)).toBe('custom');
    expect(usableBasemap('custom', null)).toBe('usgs');
    expect(usableBasemap('osm', null)).toBe('osm');
  });
});

describe('services with your own key', () => {
  it('reads only true flags from native code', () => {
    expect(readKeys({ esri: true, maptiler: 'yes' })).toEqual({ esri: true, maptiler: false });
    expect(readKeys(null)).toEqual(NO_KEYS);
  });
  it('are offered only once their key is saved, and a stored pick falls back without one', () => {
    const both = { esri: true, maptiler: true };
    expect(basemapChoices(null, both).map((b) => b.id)).toEqual([
      'usgs',
      'eox2016',
      'google',
      'esri',
      'esri-hybrid',
      'maptiler',
      'maptiler-hybrid',
      'osm',
      'google-map',
      'esri-streets',
      'esri-light-gray',
      'esri-dark-gray',
      'maptiler-streets',
      'maptiler-dataviz',
      'esri-outdoor',
      'usgs-topo',
      'maptiler-topo',
      'maptiler-outdoor',
    ]);
    const maptilerOnly = basemapChoices(null, { esri: false, maptiler: true }).map((b) => b.id);
    expect(maptilerOnly.filter((id) => id.startsWith('esri'))).toEqual([]);
    expect(maptilerOnly).toContain('maptiler-topo');
    expect(usableBasemap('esri-outdoor', null, { esri: false, maptiler: true })).toBe('usgs');
    expect(usableBasemap('maptiler-hybrid', null, { esri: false, maptiler: true })).toBe('maptiler-hybrid');
    expect(usableBasemap('esri', null, both)).toBe('esri');
    expect(usableBasemap('esri', null, NO_KEYS)).toBe('usgs');
    expect(usableBasemap('maptiler', null, { esri: true, maptiler: false })).toBe('usgs');
    expect(BASEMAPS.filter((b) => b.needsKey).map((b) => b.id)).toEqual([
      'esri',
      'esri-hybrid',
      'maptiler',
      'maptiler-hybrid',
      'esri-streets',
      'esri-light-gray',
      'esri-dark-gray',
      'maptiler-streets',
      'maptiler-dataviz',
      'esri-outdoor',
      'maptiler-topo',
      'maptiler-outdoor',
    ]);
    for (const b of BASEMAPS) expect(keyedService(b.id) !== null).toBe(b.needsKey);
  });
  it('round-trip through tile addresses by name only', () => {
    expect(parseTileUrl('pmtile://esri/19/1/2')).toEqual({ source: 'esri', z: 19, x: 1, y: 2 });
    expect(parseTileUrl('pmtile://maptiler/3/1/2')).toEqual({ source: 'maptiler', z: 3, x: 1, y: 2 });
    expect(parseTileUrl('pmtile://google/3/1/2')).toBeNull();
    expect(parseTileUrl('pmtile://esri-hybrid/3/1/2')).toBeNull();
  });
  it("draw Esri's labels over its imagery for the hybrid map, from 512-pixel tiles", () => {
    expect(tileUrl('esri-hybrid')).toBe('pmtile://esri/{z}/{x}/{y}');
    expect(labelsUrl('esri-hybrid')).toBe('pmtile://esri-labels/{z}/{x}/{y}');
    expect(labelsUrl('esri')).toBeNull();
    expect(labelsUrl('custom')).toBeNull();
    expect(basemapInfo('esri-outdoor').tileSize).toBe(512);
    expect(basemapInfo('esri').tileSize).toBeUndefined();
  });
  it("say which Esri maps need Esri's static basemap tiles privilege when the key is turned down", () => {
    for (const id of ['esri-outdoor', 'esri-hybrid'] as const) {
      const t = tileTrouble(id, KEY_REFUSED);
      expect(t?.kind).toBe('key');
      if (t?.kind === 'key') expect(t.note).toMatch(/Basemaps is turned on for the key/);
    }
    const t = tileTrouble('maptiler-topo', KEY_REFUSED);
    if (t?.kind === 'key') expect(t.note).toMatch(/^MapTiler turned down your key/);
    expect(tileTrouble('maptiler-hybrid', 'no map tile here')?.kind).toBe('missing');
  });
});

describe('Google embed', () => {
  it('is the only map the window loads itself, and only with consent to every service', () => {
    expect(BASEMAPS.filter((b) => b.embed).map((b) => b.id)).toEqual(['google', 'google-map']);
    expect(permits('street', 'google')).toBe(false);
    expect(permits('off', 'google')).toBe(false);
    expect(permits('all', 'google')).toBe(true);
  });
  it('builds the plain embed page address, one Google step above the app zoom', () => {
    // The centre is rounded to the grid (see snapEmbedCentre); a grid corner is sent as it is.
    expect(googleEmbedUrl('google', 37.5, -122.25, 15)).toMatch(
      /^https:\/\/www\.google\.com\/maps\?ll=37\.50\d{4},-122\.25\d{4}&z=16&t=k&output=embed$/,
    );
    expect(googleEmbedUrl('google-map', 0, 0, 3)).toBe('https://www.google.com/maps?ll=0.000000,0.000000&z=4&t=m&output=embed');
  });
  it('keeps the address inside the page the security policy allows, with numbers only', () => {
    const url = googleEmbedUrl('google', 89, 540, 30);
    // At 85° the latitude is the nearest corner south of it, or kept when that corner is past 85°.
    expect(url).toMatch(/^https:\/\/www\.google\.com\/maps\?ll=(85\.000000|84\.99\d{4}),-180\.000000&z=20&t=k&output=embed$/);
    expect(new URL(url).origin + new URL(url).pathname).toBe('https://www.google.com/maps');
    expect(googleEmbedUrl('google', Number.NaN, Infinity, -3)).toBe(
      'https://www.google.com/maps?ll=0.000000,0.000000&z=1&t=k&output=embed',
    );
  });
});

describe('printableMap', () => {
  const own = { host: 'tiles.example.org', credit: 'Example', id: 'a'.repeat(32) };
  it('names the shown tile map the way its layer fetches tiles', () => {
    expect(printableMap('usgs', null)).toEqual({ source: 'usgs', label: 'Aerial photos (USGS, detailed in US only)', maptiler: false, google: false });
    expect(printableMap('esri', null)?.source).toBe('esri');
    for (const source of ['maptiler', 'maptiler-streets'] as const) {
      expect(printableMap(source, null)).toMatchObject({ source, maptiler: true, google: false });
      expect(parseTileUrl(`pmtile://${source}/3/1/2`)).toEqual({ source, z: 3, x: 1, y: 2 });
    }
    expect(printableMap('maptiler-topo', null)).toMatchObject({ source: 'maptiler-topo', maptiler: true });
    expect(printableMap('esri-hybrid', null)).toMatchObject({ source: 'esri-hybrid', maptiler: false, google: false });
    expect(printableMap('google-map', null)).toMatchObject({ source: 'google-map', google: true });
    expect(printableMap('custom', own)).toEqual({ source: `custom-${own.id}`, label: 'Own source (tiles.example.org)', maptiler: false, google: false });
  });
  it("marks Google's embedded maps, which are captured from the window", () => {
    expect(printableMap('google', null)).toMatchObject({ source: 'google', maptiler: false, google: true });
    expect(printableMap('google-map', null)?.google).toBe(true);
    expect(printableMap('usgs', null)?.google).toBe(false);
  });
  it('offers nothing when no map is shown, or for an own source that is gone', () => {
    expect(printableMap(null, null)).toBeNull();
    expect(printableMap('custom', null)).toBeNull();
  });
});

describe('layerIsCurrent', () => {
  const own = { host: 'tiles.example', credit: 'Example', id: 'a'.repeat(32) };
  it('loads Esri or MapTiler again after a new key, in the same view and without switching maps', () => {
    // Refused under the first key, then the person saves a working one.
    const refused = { id: 'esri' as const, own: null, keyVersion: 1 };
    expect(layerIsCurrent(refused, { id: 'esri', own: null, keyVersion: 1 })).toBe(true);
    expect(layerIsCurrent(refused, { id: 'esri', own: null, keyVersion: 2 })).toBe(false);
    expect(layerIsCurrent({ ...refused, id: 'maptiler' }, { id: 'maptiler', own: null, keyVersion: 2 })).toBe(false);
  });
  it('leaves other maps alone when a key changes', () => {
    expect(layerIsCurrent({ id: 'usgs', own: null, keyVersion: 1 }, { id: 'usgs', own: null, keyVersion: 2 })).toBe(true);
    expect(layerIsCurrent({ id: null, own: null, keyVersion: 1 }, { id: null, own: null, keyVersion: 2 })).toBe(true);
  });
  it('reloads for another map or a replaced own source', () => {
    expect(layerIsCurrent({ id: 'osm', own: null, keyVersion: 0 }, { id: 'usgs', own: null, keyVersion: 0 })).toBe(false);
    expect(layerIsCurrent({ id: 'custom', own, keyVersion: 0 }, { id: 'custom', own: { ...own }, keyVersion: 0 })).toBe(false);
    expect(layerIsCurrent({ id: 'custom', own, keyVersion: 0 }, { id: 'custom', own, keyVersion: 0 })).toBe(true);
  });
});

describe('embedLat', () => {
  it("keeps the map's centre within Google's range near both poles, so the page and the map share it (review M7)", () => {
    expect(embedLat(85.02)).toBe(85);
    expect(embedLat(-85.05)).toBe(-85);
    expect(embedLat(40.5)).toBe(40.5);
    // The address is built for the same latitude the map is moved back to.
    expect(googleEmbedUrl('google', embedLat(85.02), 10, 19)).toMatch(/ll=(85\.000000|84\.99\d{4}),(9\.9999|10\.0000)\d{2}&/);
    expect(googleEmbedUrl('google', embedLat(-85.02), 10, 19)).toMatch(/ll=(-85\.000000|-84\.99\d{4}),(9\.9999|10\.0000)\d{2}&/);
  });
});

describe('embedView', () => {
  it("gives the centre Google's address sends, within Google's range and to the digit written (review G6)", () => {
    const v = embedView('google', 85.02, 190.123456789, 19.2);
    // Past 85° the latitude is moved back to 85° and kept there; the longitude is rounded; both are written to six decimals.
    expect(v.zoom).toBe(19);
    expect(v.lat).toBeLessThanOrEqual(85);
    expect(v.lat).toBeGreaterThan(84.999);
    expect(Math.abs(v.lng - -169.876543)).toBeLessThan(0.0002);
    expect(v.lng).toBe(Number(v.lng.toFixed(6)));
    expect(v.src).toBe(`https://www.google.com/maps?ll=${v.lat.toFixed(6)},${v.lng.toFixed(6)}&z=20&t=k&output=embed`);
    // South of -85° the map is moved back to -85°, and the centre rounded north of it.
    const south = embedView('google-map', -86, 0, 3);
    expect(south.lat).toBeGreaterThanOrEqual(-85);
    expect(south.lat).toBeLessThan(-83);
  });

  it('does not send Google the exact place (owner decision, 2026-12-19)', () => {
    // A photo's own position, as Show on map would centre it.
    const v = embedView('google', 47.12345678, 8.1234567, 19);
    expect(v.lat).not.toBe(47.123457);
    expect(v.lng).not.toBe(8.123457);
    // Another place in the same grid cell sends the same centre.
    expect(embedView('google', v.lat - 0.00001, v.lng + 0.00001, 19).src).toBe(v.src);
  });
});

describe('snapEmbedCentre', () => {
  // App map pixels of a place at zoom z, as MapLibre counts them (512-pixel steps).
  const px = (lat: number, lng: number, z: number) => {
    const size = 512 * 2 ** z;
    const r = (lat * Math.PI) / 180;
    return [((lng + 180) / 360) * size, ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * size];
  };

  it('rounds to the nearest grid corner, at most half a cell away, at every zoom', () => {
    const places = [
      [47.12345678, 8.1234567],
      [-33.86, 151.21],
      [0.0001, -0.0001],
      [-16.8, 179.95],
      [-16.8, -179.95],
      [64.1, -21.9],
    ];
    for (const z of [0, 3, 10, 15, 19]) {
      for (const [lat, lng] of places) {
        const s = snapEmbedCentre(lat, lng, z);
        const [x, y] = px(lat, lng, z);
        const [sx, sy] = px(s.lat, s.lng, z);
        expect(Math.abs(x - sx)).toBeLessThanOrEqual(EMBED_GRID / 2 + 1e-6);
        expect(Math.abs(y - sy)).toBeLessThanOrEqual(EMBED_GRID / 2 + 1e-6);
        expect(Math.abs((sx / EMBED_GRID) - Math.round(sx / EMBED_GRID))).toBeLessThan(1e-6);
        expect(s.lng).toBeGreaterThanOrEqual(-180);
      }
    }
  });

  it('has cells about 19 m wide at the closest zoom at the equator', () => {
    const cell = (EMBED_GRID / (512 * 2 ** 19)) * 360 * 111_320;
    expect(cell).toBeGreaterThan(18);
    expect(cell).toBeLessThan(20);
  });

  it('sends Google a rounded latitude near both limits too: 85° itself (review P229-PRIVACY-2)', () => {
    for (const z of [0, 5, 12, 19]) {
      const near = [84.99999, 84.9999, 84.999];
      const urls = near.map((lat) => embedView('google', lat, 10.123, z).src);
      const south = near.map((lat) => embedView('google', -lat, 10.123, z).src);
      for (const [i, lat] of near.entries()) {
        if (Math.abs(snapEmbedCentre(lat, 10.123, z).lat) === 85) {
          expect(urls[i]).toContain('ll=85.000000,');
          expect(south[i]).toContain('ll=-85.000000,');
        } else {
          // Not within half a cell of the limit at this zoom: an ordinary grid corner.
          expect(Math.abs(snapEmbedCentre(lat, 10.123, z).lat)).toBeLessThan(85);
        }
      }
    }
    // At zoom 5 all three are within half a cell of the limit, and Google is sent the same page.
    const z5 = [84.99999, 84.9999, 84.999].map((lat) => embedView('google', lat, 10.123, 5).src);
    expect(z5[0]).toContain('ll=85.000000,');
    expect(new Set(z5).size).toBe(1);
  });

  it('never gives a corner past 85°', () => {
    for (const lat of [84.9999, 85, -85]) {
      expect(Math.abs(snapEmbedCentre(lat, 10, 19).lat)).toBeLessThanOrEqual(85);
    }
  });
});

describe('embedCorner', () => {
  const px = (lat: number, lng: number, z: number) => {
    const size = 512 * 2 ** z;
    const r = (lat * Math.PI) / 180;
    return [((lng + 180) / 360) * size, ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * size];
  };

  it('is the grid corner south and east of the place, less than a cell away', () => {
    for (const z of [3, 12, 19]) {
      for (const [lat, lng] of [[47.12345678, 8.1234567], [-33.86, 151.21], [0.0001, -0.0001]]) {
        const c = embedCorner(lat, lng, z);
        const [x, y] = px(lat, lng, z);
        for (const [at, over] of px(c.lat, c.lng, z).map((v, i) => [v, v - [x, y][i]])) {
          expect(over).toBeGreaterThanOrEqual(-1e-2);
          expect(over).toBeLessThan(EMBED_GRID);
          expect(Math.abs(at - Math.round(at / EMBED_GRID) * EMBED_GRID)).toBeLessThan(1e-2);
        }
        const again = embedCorner(c.lat, c.lng, z);
        expect(again.lat).toBeCloseTo(c.lat, 7);
        expect(again.lng).toBeCloseTo(c.lng, 7);
      }
    }
  });

  it('sends Google the same page for every view in a cell (review P229-PRIVACY-1)', () => {
    const corner = snapEmbedCentre(47.12345678, 8.1234567, 19);
    const src = embedView('google', corner.lat, corner.lng, 19).src;
    // Places up to a cell north and west of the corner all ask for it.
    for (const [dlat, dlng] of [[0.00001, -0.00001], [0.00005, -0.00008], [0.00009, -0.00015]]) {
      const c = embedCorner(corner.lat + dlat, corner.lng + dlng, 19);
      expect(embedView('google', c.lat, c.lng, 19).src).toBe(src);
    }
  });
});
