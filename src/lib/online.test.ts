import { describe, expect, it } from 'vitest';
import { parseTileUrl } from './online';

describe('parseTileUrl', () => {
  it('reads z, x and y', () => {
    expect(parseTileUrl('pmosm://4/5/6')).toEqual({ z: 4, x: 5, y: 6 });
  });
  it('rejects other schemes, hosts, extra parts and non-numbers', () => {
    for (const bad of [
      'https://tile.openstreetmap.org/4/5/6.png',
      'pmosm://4/5/6.png',
      'pmosm://4/5',
      'pmosm://4/5/6/7',
      'pmosm://a/b/c',
      'pmosm://-1/0/0',
      'pmosm://4/5/6?x=1',
      '',
    ]) {
      expect(parseTileUrl(bad)).toBeNull();
    }
  });
});
