import { describe, expect, it, vi } from 'vitest';
import { chooseMarkers, markerAction, MarkerLoader, type Wanted } from './thumbMarkers';
import { stackedIds } from './geo';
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
