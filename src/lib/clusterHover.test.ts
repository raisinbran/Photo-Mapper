import { describe, expect, it, vi } from 'vitest';
import { CLUSTER_PREVIEW_MAX, ClusterHover, clampCardX, leafIds, type ClusterTarget } from './clusterHover';

const target = (clusterId: number, over: Partial<ClusterTarget> = {}): ClusterTarget => ({
  clusterId,
  count: 5,
  lon: 10,
  lat: 20,
  shift: 0,
  ...over,
});

function setup() {
  const pending: { t: ClusterTarget; resolve: (ids: number[]) => void; reject: (e: unknown) => void }[] = [];
  const show = vi.fn();
  const hide = vi.fn();
  const load = vi.fn(
    (t: ClusterTarget) =>
      new Promise<number[]>((resolve, reject) => {
        pending.push({ t, resolve, reject });
      }),
  );
  const hover = new ClusterHover(load, show, hide);
  const flush = () => new Promise((r) => setTimeout(r, 0));
  return { hover, pending, show, hide, load, flush };
}

describe('ClusterHover', () => {
  it('shows the card once the photos are read, and asks only once while the pointer stays', async () => {
    const { hover, pending, show, load, flush } = setup();
    hover.move(target(1));
    hover.move(target(1));
    expect(load).toHaveBeenCalledTimes(1);
    pending[0].resolve([4, 5]);
    await flush();
    expect(show).toHaveBeenCalledWith(target(1), [4, 5]);
  });

  it('ignores a late answer for a cluster the pointer has left', async () => {
    const { hover, pending, show, flush } = setup();
    hover.move(target(1));
    hover.move(target(2));
    pending[0].resolve([1]);
    pending[1].resolve([2]);
    await flush();
    expect(show).toHaveBeenCalledTimes(1);
    expect(show).toHaveBeenCalledWith(target(2), [2]);
  });

  it('hides a shown card when the pointer moves to another cluster or leaves', async () => {
    const { hover, pending, hide, flush } = setup();
    hover.move(target(1));
    pending[0].resolve([1]);
    await flush();
    hover.move(target(2));
    expect(hide).toHaveBeenCalledTimes(1);
    hover.leave();
    expect(hide).toHaveBeenCalledTimes(1);
    pending[1].resolve([2]);
    await flush();
    hover.leave();
    expect(hide).toHaveBeenCalledTimes(1);
  });

  it('treats a changed count or world copy as a new cluster', () => {
    const { hover, load } = setup();
    hover.move(target(1));
    hover.move(target(1, { count: 6 }));
    hover.move(target(1, { count: 6, shift: 360 }));
    expect(load).toHaveBeenCalledTimes(3);
  });

  it('keeps Escape hidden until another cluster is reached', async () => {
    const { hover, pending, show, hide, flush } = setup();
    hover.move(target(1));
    pending[0].resolve([1]);
    await flush();
    hover.dismiss();
    expect(hide).toHaveBeenCalledTimes(1);
    hover.move(target(1));
    expect(pending).toHaveLength(1);
    hover.move(target(2));
    pending[1].resolve([2]);
    await flush();
    expect(show).toHaveBeenCalledTimes(2);
  });

  it('shows nothing when the read fails or finds no photos', async () => {
    const { hover, pending, show, flush } = setup();
    hover.move(target(1));
    pending[0].reject(new Error('gone'));
    hover.move(target(2));
    pending[1].resolve([]);
    await flush();
    expect(show).not.toHaveBeenCalled();
  });

  it('does not show an answer that arrives after Escape', async () => {
    const { hover, pending, show, flush } = setup();
    hover.move(target(1));
    hover.dismiss();
    pending[0].resolve([1]);
    await flush();
    expect(show).not.toHaveBeenCalled();
  });
});

describe('leafIds', () => {
  it('keeps the first few distinct numeric ids', () => {
    const leaves = [{ properties: { id: 3 } }, { properties: { id: 3 } }, { properties: {} }, { properties: null }, {}]
      .concat([4, 5, 6, 7].map((id) => ({ properties: { id } })));
    expect(leafIds(leaves)).toEqual([3, 4, 5].slice(0, CLUSTER_PREVIEW_MAX));
  });
});

describe('clampCardX', () => {
  it('keeps the card inside the map and centres it on a map narrower than the card', () => {
    expect(clampCardX(5, 100, 600)).toBe(100);
    expect(clampCardX(590, 100, 600)).toBe(500);
    expect(clampCardX(300, 100, 600)).toBe(300);
    expect(clampCardX(50, 100, 150)).toBe(75);
  });
});

import { pickHover } from './clusterHover';

describe('pickHover', () => {
  const cluster = { layer: { id: 'clusters' }, properties: { cluster_id: 7, point_count: 12 }, geometry: { coordinates: [1, 2] } };
  const point = { layer: { id: 'points' }, properties: { id: 3 }, geometry: { coordinates: [1, 2] } };

  it('gives the topmost marker to one owner when circles overlap', () => {
    expect(pickHover([point, cluster])).toEqual({ kind: 'point', id: 3 });
    expect(pickHover([cluster, point])).toEqual({ kind: 'cluster', clusterId: 7, count: 12, lon: 1, lat: 2 });
  });

  it('skips features that cannot be hovered and reports nothing over empty map', () => {
    expect(pickHover([{ layer: { id: 'points' }, properties: {} }, point])).toEqual({ kind: 'point', id: 3 });
    expect(pickHover([{ layer: { id: 'clusters' }, properties: { cluster_id: 1 } }])).toBeNull();
    expect(pickHover([])).toBeNull();
  });
});
