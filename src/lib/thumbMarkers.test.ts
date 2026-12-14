import { describe, expect, it, vi } from 'vitest';
import { chooseMarkers, markerAction, MarkerLoader, ThumbLayer, type Wanted } from './thumbMarkers';
import { stackedIds } from './geo';
import { nearestCopy } from './thumbMarkers';
import type { PreviewResult } from './thumbCache';

const at = (id: number, x: number, y: number) => ({ id, x, y });

describe('chooseMarkers', () => {
  it('puts the selected photo first, then the nearest to the centre', () => {
    const c = [at(1, 300, 0), at(2, 100, 0), at(3, 200, 0)];
    expect(chooseMarkers(c, { x: 0, y: 0 }, 1)).toEqual([1, 2, 3]);
    expect(chooseMarkers(c, { x: 0, y: 0 }, null)).toEqual([2, 3, 1]);
  });

  it('skips a photo too close to one already chosen', () => {
    const c = [at(1, 0, 0), at(2, 30, 0), at(3, 60, 0)];
    expect(chooseMarkers(c, { x: 0, y: 0 }, null, 24, 56)).toEqual([1, 3]);
  });

  it('keeps square pictures apart on a diagonal too', () => {
    // 40 px across and 40 px down is 56.6 px away, but two 48 px squares there still overlap.
    const c = [at(1, 0, 0), at(2, 40, 40), at(3, 60, 40)];
    expect(chooseMarkers(c, { x: 0, y: 0 }, null, 24, 56)).toEqual([1, 3]);
  });

  it('keeps the selected photo even when a nearer one overlaps it', () => {
    const c = [at(1, 0, 0), at(2, 30, 0)];
    expect(chooseMarkers(c, { x: 0, y: 0 }, 2, 24, 56)).toEqual([2]);
  });

  it('stops at the limit, breaks ties by id and ignores repeated ids', () => {
    const c = [at(5, 100, 0), at(4, -100, 0), at(4, 999, 999), at(6, 0, 100)];
    expect(chooseMarkers(c, { x: 0, y: 0 }, null, 2, 10)).toEqual([4, 5]);
  });

  it('returns nothing for nothing', () => {
    expect(chooseMarkers([], { x: 0, y: 0 }, null)).toEqual([]);
  });
});

describe('MarkerLoader', () => {
  const flush = () => new Promise((r) => setTimeout(r, 0));
  const w = (...ids: number[]): Wanted[] => ids.map((id) => ({ id, rev: null }));

  function setup(results: Record<number, PreviewResult['kind']> = {}) {
    const cached = new Set<number>();
    const gates: { id: number; stale: () => boolean; resolve: () => void }[] = [];
    const changed = vi.fn();
    const load = vi.fn(
      (id: number, _rev: string | null, stale: () => boolean) =>
        new Promise<PreviewResult>((resolve) => {
          gates.push({
            id,
            stale,
            resolve: () => {
              const kind = results[id] ?? 'ok';
              if (kind === 'ok') cached.add(id);
              resolve(kind === 'ok' ? { kind, url: 'u' } : ({ kind } as PreviewResult));
            },
          });
        }),
    );
    const loader = new MarkerLoader({ peek: (id) => (cached.has(id) ? 'u' : undefined) }, load, changed);
    return { loader, gates, load, changed, cached };
  }

  it('loads one at a time, in order, and reports each picture', async () => {
    const { loader, gates, load, changed } = setup();
    loader.want(w(1, 2, 3));
    await flush();
    expect(load).toHaveBeenCalledTimes(1);
    gates[0].resolve();
    await flush();
    gates[1].resolve();
    await flush();
    gates[2].resolve();
    await flush();
    expect(gates.map((g) => g.id)).toEqual([1, 2, 3]);
    expect(changed).toHaveBeenCalledTimes(3);
  });

  it('skips pictures already in the cache', async () => {
    const { loader, gates, cached } = setup();
    cached.add(1);
    loader.want(w(1, 2));
    await flush();
    expect(gates.map((g) => g.id)).toEqual([2]);
  });

  it('a newer list replaces the old one after the read in progress', async () => {
    const { loader, gates, changed } = setup();
    loader.want(w(1, 2));
    await flush();
    loader.want(w(3));
    await flush();
    expect(gates[0].stale()).toBe(true);
    gates[0].resolve();
    await flush();
    expect(changed).not.toHaveBeenCalled();
    gates[1].resolve();
    await flush();
    expect(gates.map((g) => g.id)).toEqual([1, 3]);
    expect(changed).toHaveBeenCalledTimes(1);
  });

  it('remembers a missing preview but asks again after a late one', async () => {
    const { loader, gates, load } = setup({ 1: 'missing', 2: 'late' });
    loader.want(w(1, 2));
    await flush();
    gates[0].resolve();
    await flush();
    gates[1].resolve();
    await flush();
    loader.want(w(1, 2));
    await flush();
    expect(load.mock.calls.map((c) => c[0])).toEqual([1, 2, 2]);
  });

  it('does not report a picture that finishes after stop', async () => {
    const { loader, gates, changed } = setup();
    loader.want(w(1));
    await flush();
    loader.stop();
    gates[0].resolve();
    await flush();
    expect(changed).not.toHaveBeenCalled();
  });

  it('asks again after the catalog is refreshed for a preview that was missing', async () => {
    const { loader, gates, load } = setup({ 1: 'missing' });
    loader.want(w(1));
    await flush();
    gates[0].resolve();
    await flush();
    loader.want(w(1));
    await flush();
    expect(load).toHaveBeenCalledTimes(1);
    loader.forgetMissing();
    loader.want(w(1));
    await flush();
    expect(load).toHaveBeenCalledTimes(2);
  });

  it('requests nothing more after stop', async () => {
    const { loader, gates } = setup();
    loader.want(w(1, 2));
    await flush();
    loader.stop();
    gates[0].resolve();
    await flush();
    expect(gates).toHaveLength(1);
  });
});

describe('stackedIds', () => {
  const p = (id: number, lon: number, lat: number) => ({ id, lon, lat }) as never;

  it('finds every member of a stack, at equivalent wrapped longitudes too', () => {
    expect(stackedIds([p(1, 10, 20), p(2, 10, 20), p(3, 11, 20), p(4, 180, 5), p(5, -180, 5)])).toEqual(
      new Set([1, 2, 4, 5]),
    );
  });

  it('forgets a stack that a filter reduced to one photo', () => {
    expect(stackedIds([p(1, 10, 20)])).toEqual(new Set());
  });

  it('chooses no picture for stack members, selected or not', () => {
    const stacked = stackedIds([p(1, 10, 20), p(2, 10, 20), p(3, 50, 20)]);
    const cands = [at(1, 0, 0), at(2, 0, 0), at(3, 200, 0)].filter((c) => !stacked.has(c.id));
    expect(chooseMarkers(cands, { x: 0, y: 0 }, 1)).toEqual([3]);
  });
});

describe('markerAction', () => {
  const d = { url: 'u1', lon: 1, lat: 2 };
  it('creates, keeps or updates', () => {
    expect(markerAction(undefined, d)).toBe('create');
    expect(markerAction(d, { ...d })).toBe('keep');
    expect(markerAction(d, { ...d, url: 'u2' })).toBe('update');
    expect(markerAction(d, { ...d, lat: 3 })).toBe('update');
  });
});

describe('ThumbLayer', () => {
  function setup() {
    const log: string[] = [];
    const layer = new ThumbLayer<{ id: number; selected: boolean }>({
      create: (p) => {
        log.push(`create ${p.id} ${p.url}`);
        return { id: p.id, selected: false };
      },
      update: (e, p) => log.push(`update ${e.id} ${p.url}`),
      setSelected: (e, on) => {
        e.selected = on;
      },
      remove: (e) => log.push(`remove ${e.id}`),
    });
    const pos = () => ({ lon: 1, lat: 2 });
    const url = (w: Wanted) => `u${w.id}`;
    return { layer, log, pos, url };
  }
  const want = (...ids: number[]): Wanted[] => ids.map((id) => ({ id, rev: null }));

  it('draws loaded pictures only, and removes ones no longer chosen', () => {
    const { layer, log, pos } = setup();
    layer.choose(want(1, 2));
    layer.render((w) => (w.id === 1 ? 'u1' : undefined), pos, null);
    expect(log).toEqual(['create 1 u1']);
    layer.choose(want(2));
    layer.render((w) => `u${w.id}`, pos, null);
    expect(log).toEqual(['create 1 u1', 'create 2 u2', 'remove 1']);
  });

  it('removes every drawn picture when the map starts moving and draws none until it stops', () => {
    const { layer, log, pos, url } = setup();
    layer.choose(want(1, 2));
    layer.render(url, pos, null);
    log.length = 0;
    layer.begin();
    expect(log).toEqual(['remove 1', 'remove 2']);
    expect(layer.wanted).toEqual([]);
    // A selection change or a late preview during motion cannot bring a set back.
    expect(layer.choose(want(1, 2))).toBe(false);
    layer.render(url, pos, 1);
    expect(log).toEqual(['remove 1', 'remove 2']);
    layer.end();
    expect(layer.choose(want(3))).toBe(true);
    layer.render(url, pos, null);
    expect(log.slice(2)).toEqual(['create 3 u3']);
  });

  it('removes everything when data is replaced', () => {
    const { layer, log, pos, url } = setup();
    layer.choose(want(1));
    layer.render(url, pos, null);
    layer.retire();
    layer.render(url, pos, null);
    expect(log).toEqual(['create 1 u1', 'remove 1']);
  });

  it('updates a reused picture whose preview changed and leaves an unchanged one alone', () => {
    const { layer, log, pos } = setup();
    layer.choose(want(1));
    layer.render(() => 'a', pos, null);
    layer.render(() => 'a', pos, null);
    layer.render(() => 'b', pos, null);
    expect(log).toEqual(['create 1 a', 'update 1 b']);
  });
});

describe('nearestCopy and spacing across the antimeridian', () => {
  it('picks the world copy nearest the centre', () => {
    expect(nearestCopy(-179.9999, 179.99)).toBeCloseTo(180.0001, 6);
    expect(nearestCopy(179.9999, 179.99)).toBeCloseTo(179.9999, 6);
    expect(nearestCopy(10, 10 + 720)).toBe(730);
  });

  it('spaces photos on either side of the meridian by where they are drawn', () => {
    const centre = 179.99;
    const px = (lon: number) => (nearestCopy(lon, centre) - centre) * 40000; // about 9 px apart
    const c = [
      { id: 1, x: px(179.9999), y: 0 },
      { id: 2, x: px(-179.9999), y: 0 },
      { id: 3, x: px(179.9999), y: 500 },
    ];
    expect(c[1].x - c[0].x).toBeLessThan(60);
    expect(chooseMarkers(c, { x: 0, y: 0 }, null, 24, 60)).toEqual([1, 3]);
    expect(chooseMarkers(c, { x: 0, y: 0 }, 2, 24, 60)).toEqual([2, 3]);
  });
});
