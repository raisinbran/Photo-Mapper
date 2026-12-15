import { describe, expect, it } from 'vitest';
import {
  BASEMAPS,
  Coverage,
  DEFAULT_BASEMAP,
  basemapChoices,
  basemapInfo,
  noImageryNote,
  parseTileUrl,
  permits,
  readBasemap,
  readScope,
  shownBasemap,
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

describe('coverage', () => {
  // A view over four zoom 2 tiles: x 0..1, y 0..1.
  const view = { west: -179, south: 1, east: -1, north: 84 };

  it('only the aerial photos have gaps', () => {
    expect(BASEMAPS.filter((b) => b.gaps).map((b) => b.id)).toEqual(['usgs']);
    expect(noImageryNote('usgs')).toMatch(/covers the US only/);
  });
  it('calls a view empty only when every answered tile was missing', () => {
    const c = new Coverage();
    expect(c.empty('usgs', view)).toBe(false); // nothing answered yet
    c.record('usgs', 2, 0, 0, false);
    expect(c.empty('usgs', view)).toBe(true); // others still loading do not count
    c.record('usgs', 2, 1, 1, false);
    expect(c.empty('usgs', view)).toBe(true);
    c.record('usgs', 2, 1, 0, true); // mixed coverage is not empty
    expect(c.empty('usgs', view)).toBe(false);
  });
  it('ignores answers outside the view and from other maps', () => {
    const c = new Coverage();
    c.record('usgs', 2, 0, 0, false);
    c.record('usgs', 2, 3, 3, true); // far away
    c.record('eox2016', 2, 0, 1, true); // another map
    expect(c.empty('usgs', view)).toBe(true);
    expect(c.empty('eox2016', view)).toBe(false);
    expect(c.empty('osm', view)).toBe(false);
  });
  it('judges the zoom last asked for, so a later answer at a new zoom decides', () => {
    const c = new Coverage();
    c.record('usgs', 2, 0, 0, false);
    c.record('usgs', 3, 1, 1, true);
    expect(c.empty('usgs', view)).toBe(false);
  });
  it('forgets everything when full rather than grow without end', () => {
    const c = new Coverage(2);
    c.record('usgs', 2, 0, 0, false);
    c.record('usgs', 2, 0, 1, false);
    c.record('usgs', 2, 1, 1, true); // full: earlier answers dropped first
    expect(c.empty('usgs', view)).toBe(false);
    c.record('usgs', 2, 1, 0, false);
    expect(c.empty('usgs', view)).toBe(false); // the true answer for 1,1 is still held
  });
});

describe('own imagery source', () => {
  const own = { host: 'tiles.example.com', credit: 'Example Imagery Co.', id: 'a'.repeat(32) };
  it('is offered only while one is saved, labelled by host, with the credit the person entered', () => {
    expect(basemapChoices(null).map((b) => b.id)).toEqual(['usgs', 'eox2016', 'osm']);
    const choices = basemapChoices(own);
    expect(choices.map((b) => b.id)).toEqual(['usgs', 'eox2016', 'osm', 'custom']);
    expect(choices[3]).toMatchObject({ label: 'Own source (tiles.example.com)', maxzoom: 19, credit: own.credit });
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
