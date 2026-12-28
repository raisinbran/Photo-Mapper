import { describe, expect, it, vi } from 'vitest';
import { MarkerLoader, type Wanted } from './thumbMarkers';
import { nearestCopy } from './thumbMarkers';
import type { PreviewResult } from './thumbCache';

const at = (id: number, x: number, y: number) => ({ id, x, y });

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

  it('reports a picture that arrived after its loop was stopped, when it is wanted again', async () => {
    const { loader, gates, load, changed } = setup();
    loader.want(w(1));
    await flush();
    loader.stop();
    gates[0].resolve();
    await flush();
    expect(changed).not.toHaveBeenCalled();
    loader.want(w(1));
    expect(changed).toHaveBeenCalledTimes(1);
    expect(load).toHaveBeenCalledTimes(1);
  });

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

describe('nearestCopy', () => {
  it('picks the world copy nearest the centre', () => {
    expect(nearestCopy(-179.9999, 179.99)).toBeCloseTo(180.0001, 6);
    expect(nearestCopy(179.9999, 179.99)).toBeCloseTo(179.9999, 6);
    expect(nearestCopy(10, 10 + 720)).toBe(730);
  });

});
