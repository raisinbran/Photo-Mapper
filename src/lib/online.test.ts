import { describe, expect, it } from 'vitest';
import {
  BASEMAPS,
  DEFAULT_BASEMAP,
  basemapChoices,
  basemapInfo,
  parseTileUrl,
  readBasemap,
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
    expect(basemapInfo('eox2016').credit).toMatch(/EOX IT Services GmbH.*Sentinel data 2016/);
    expect(basemapInfo('osm').credit).toMatch(/OpenStreetMap contributors/);
  });
  it('matches the native zoom limits', () => {
    expect(BASEMAPS.map((b) => [b.id, b.maxzoom])).toEqual([
      ['usgs', 16],
      ['eox2016', 15],
      ['osm', 19],
    ]);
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
