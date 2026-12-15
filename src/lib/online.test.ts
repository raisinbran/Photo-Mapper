import { describe, expect, it } from 'vitest';
import {
  BASEMAPS,
  DEFAULT_BASEMAP,
  basemapInfo,
  parseTileUrl,
  permits,
  readBasemap,
  readScope,
  shownBasemap,
  tileTrouble,
  tileUrl,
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
  it('round-trips every source through its tile address', () => {
    for (const b of BASEMAPS) {
      const url = tileUrl(b.id).replace('{z}', '3').replace('{x}', '1').replace('{y}', '2');
      expect(parseTileUrl(url)).toEqual({ source: b.id, z: 3, x: 1, y: 2 });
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
  });
  it('gives each source the credit its terms ask for', () => {
    expect(basemapInfo('usgs').credit).toMatch(/USGS The National Map/);
    expect(basemapInfo('eox2016').credit).toBe(
      'EOxCloudless https://cloudless.eox.at by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2016 & 2017), CC BY 4.0',
    );
    expect(basemapInfo('osm').credit).toMatch(/OpenStreetMap contributors/);
  });
  it('matches the native zoom limits', () => {
    expect(BASEMAPS.map((b) => [b.id, b.maxzoom])).toEqual([
      ['usgs', 16],
      ['eox2016', 14],
      ['osm', 19],
    ]);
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

  it('only the aerial photos have gaps', () => {
    expect(BASEMAPS.filter((b) => b.gaps).map((b) => b.id)).toEqual(['usgs']);
  });
  it('says what happened for a missing aerial tile, without claiming the view is outside coverage', () => {
    const t = tileTrouble('usgs', `Error: ${missing}`);
    expect(t?.kind).toBe('missing');
    if (t?.kind !== 'missing') return;
    expect(t.note).toMatch(/sent no imagery for part of this view/);
    expect(t.note).toMatch(/covers the US only/);
    expect(t.note).not.toMatch(/No aerial photos here/);
  });
  it('treats every other failure, and a "missing" from a worldwide map, as unavailable', () => {
    expect(tileTrouble('usgs', 'the map service sent an unusable tile: status 500')).toEqual({ kind: 'unavailable' });
    expect(tileTrouble('eox2016', 'the map service sent an unusable tile: status 404')).toEqual({ kind: 'unavailable' });
    expect(tileTrouble('osm', missing)).toEqual({ kind: 'unavailable' });
    expect(tileTrouble('eox2016', missing)).toEqual({ kind: 'unavailable' });
  });
  it('ignores tiles the map stopped wanting', () => {
    expect(tileTrouble('usgs', 'AbortError: Tile no longer wanted.')).toBeNull();
  });
});
