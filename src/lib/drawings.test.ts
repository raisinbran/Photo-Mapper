import { describe, expect, it } from 'vitest';
import type { DrawingFeature, DrawingInfo, Registration } from './api';
import {
  confirmationText,
  crsHintText,
  datumChoices,
  datumLabel,
  fitText,
  controlsSnapshot,
  createLatestRun,
  createPlacementGuards,
  settleSuggestion,
  filterCrs,
  groupCrs,
  offeredSystems,
  regionKey,
  isPlaced,
  parseRegion,
  unitsKnown,
  fitSummary,
  needsConfirmation,
  shownPlacement,
  hiddenLayers,
  mapDrawings,
  layersForDrawings,
  type MapDrawing,
  MAP_TOTAL_POINTS,
  TOO_MUCH_TOGETHER,
  drawingBounds,
  drawingFrame,
  zoomableIds,
  shouldFrameDrawings,
  nextFrameState,
  holdsMap,
  parseControl,
  placementKey,
  plottable,
  scaleNote,
  toLines,
  warningText,
  type GeometryCache,
} from './drawings';

const feat = (layer: string, pts: [number, number][], closed = false): DrawingFeature => ({
  layer,
  points: pts,
  closed,
});

describe('toLines', () => {
  it('drops hidden layers, short features and non-places, and closes rings', () => {
    const out = toLines(
      [
        feat('A', [[1, 2], [3, 4]]),
        feat('HIDE', [[1, 2], [3, 4]]),
        feat('A', [[1, 2]]),
        feat('A', [[1, 2], [NaN, 4]]),
        feat('A', [[1, 95], [3, 4]]),
        feat('B', [[0, 0], [1, 0], [1, 1]], true),
      ],
      new Set(['HIDE']),
    );
    expect(out.features.map((f) => f.properties.layer)).toEqual(['A', 'B']);
    // Hidden layers are a choice, not a loss; the three unusable features are reported.
    expect(out.dropped).toBe(3);
    expect(out.features[1].geometry.coordinates).toEqual([[0, 0], [1, 0], [1, 1], [0, 0]]);
  });

  it('draws a line across the antimeridian the short way, in both directions', () => {
    const east = toLines([feat('A', [[179.9, 0], [-179.9, 0], [-179.8, 1]])], new Set());
    expect(east.features[0].geometry.coordinates).toEqual([[179.9, 0], [180.1, 0], [180.2, 1]]);
    const west = toLines([feat('A', [[-179.9, 0], [179.9, 0]])], new Set());
    expect(west.features[0].geometry.coordinates).toEqual([[-179.9, 0], [-180.1, 0]]);
    expect(east.dropped).toBe(0);
  });

  it('does not alter its input', () => {
    const ring = feat('B', [[0, 0], [1, 0], [1, 1]], true);
    toLines([ring], new Set());
    expect(ring.points).toHaveLength(3);
  });

  it('fills each outer ring with its own holes cut out, and keeps the edges as lines', () => {
    const ring = (layer: string, x: number, size: number, fill: 'outer' | 'hole'): DrawingFeature => ({
      ...feat(layer, [[x, x], [x + size, x], [x + size, x + size], [x, x + size]], true),
      fill,
    });
    const out = toLines(
      [ring('A', 0, 10, 'outer'), ring('A', 2, 1, 'hole'), ring('A', 5, 1, 'hole'), ring('B', 20, 1, 'outer')],
      new Set(),
    );
    expect(out.features).toHaveLength(4);
    const areas = out.areas.features.map((f) => f.geometry.coordinates);
    expect(areas).toHaveLength(2);
    expect(areas[0]).toHaveLength(3);
    // The outer ring stays counter-clockwise and each hole is turned clockwise.
    expect(areas[0][0]).toEqual([[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]]);
    expect(areas[0][1]).toEqual([[2, 3], [3, 3], [3, 2], [2, 2], [2, 3]]);
    expect(areas[1]).toHaveLength(1);
    expect(out.areas.features[1].properties.layer).toBe('B');
  });

  it('turns a clockwise outer ring counter-clockwise', () => {
    const outer: DrawingFeature = { ...feat('A', [[0, 0], [0, 1], [1, 1], [1, 0]], true), fill: 'outer' };
    const [area] = toLines([outer], new Set()).areas.features;
    expect(area.geometry.coordinates[0]).toEqual([[1, 0], [1, 1], [0, 1], [0, 0], [1, 0]]);
  });

  it('leaves out a whole area when one of its rings is unusable or its layer is hidden', () => {
    const outer: DrawingFeature = { ...feat('A', [[0, 0], [10, 0], [10, 10]], true), fill: 'outer' };
    const badHole: DrawingFeature = { ...feat('A', [[1, 1], [NaN, 1], [2, 2]], true), fill: 'hole' };
    const broken = toLines([outer, badHole], new Set());
    expect(broken.areas.features).toHaveLength(0);
    expect(broken.dropped).toBe(1);
    expect(toLines([outer], new Set(['A'])).areas.features).toHaveLength(0);
  });

  it('shifts every ring of an area the same way across the antimeridian', () => {
    const outer: DrawingFeature = {
      ...feat('A', [[179.9, 0], [-179.9, 0], [-179.9, 1], [179.9, 1]], true),
      fill: 'outer',
    };
    const hole: DrawingFeature = {
      ...feat('A', [[-179.99, 0.4], [-179.95, 0.4], [-179.95, 0.6]], true),
      fill: 'hole',
    };
    const [area] = toLines([outer, hole], new Set()).areas.features;
    expect(area.geometry.coordinates[0][1]).toEqual([180.1, 0]);
    expect(area.geometry.coordinates[1]).toContainEqual([180.01, 0.4]);
    expect(area.geometry.coordinates[1].every(([lon]) => lon > 180)).toBe(true);
  });
});

describe('drawing lists', () => {
  const base = {
    id: 1,
    layers: [
      { name: 'ROAD', visible: true },
      { name: 'OLD', visible: false },
    ],
    visible: true,
    registration: null,
  } as unknown as DrawingInfo;

  it('lists hidden layers', () => {
    expect([...hiddenLayers(base)]).toEqual(['OLD']);
  });

  it('plots only registered, switched-on drawings', () => {
    const reg = { ...base, id: 2, registration: {} } as unknown as DrawingInfo;
    const off = { ...reg, id: 3, visible: false };
    expect(plottable([base, reg, off]).map((d) => d.id)).toEqual([2]);
  });
});

describe('parseControl', () => {
  const t = { x: '1200.5', y: '-30', lon: '-73.9', lat: '40.7' };

  it('reads valid text', () => {
    expect(parseControl(t)).toEqual({
      ok: true,
      control: { drawing: [1200.5, -30], lon: -73.9, lat: 40.7 },
    });
  });

  it('accepts zero and exponent forms but not junk', () => {
    expect(parseControl({ ...t, x: '0', lat: '0' }).ok).toBe(true);
    expect(parseControl({ ...t, x: '1e3' }).ok).toBe(true);
    for (const bad of ['', ' ', 'abc', '1,5', '40.7N', 'NaN', 'Infinity', '0x10']) {
      expect(parseControl({ ...t, x: bad }).ok, bad).toBe(false);
      expect(parseControl({ ...t, lat: bad }).ok, bad).toBe(false);
    }
  });

  it('names a swapped latitude and longitude', () => {
    const r = parseControl({ ...t, lon: '40.7', lat: '-73.9' });
    expect(r.ok).toBe(true); // both in range: cannot tell, so accepted
    const swapped = parseControl({ ...t, lon: '40.7', lat: '120' });
    expect(swapped).toEqual({ ok: false, reason: expect.stringContaining('swapped') });
    expect(parseControl({ ...t, lat: '95', lon: '200' })).toEqual({
      ok: false,
      reason: 'Latitude must be between -90 and 90.',
    });
    expect(parseControl({ ...t, lon: '181' }).ok).toBe(false);
  });
});

describe('fitSummary', () => {
  it('says two controls are unchecked, flags large misses and never claims accuracy', () => {
    expect(fitSummary({ maxM: 0, redundant: 0 }).level).toBe('unchecked');
    expect(fitSummary({ maxM: 0.2, redundant: 1 })).toEqual({
      level: 'good',
      text: 'Largest control miss 0.20 m.',
    });
    const bad = fitSummary({ maxM: 11.04, redundant: 2 });
    expect(bad.level).toBe('check');
    expect(bad.text).toContain('11.0 m');
    expect(bad.text).not.toMatch(/accura|survey/i);
  });
});

describe('mapDrawings', () => {
  const info = (id: number, over: Partial<DrawingInfo> = {}) =>
    ({
      id,
      revision: 'r1',
      visible: true,
      opacity: 0.5,
      layers: [{ name: 'OLD', visible: false }, { name: 'ROAD', visible: true }],
      registration: { scale: 1 },
      ...over,
    }) as unknown as DrawingInfo;
  const geom = [feat('ROAD', [[1, 2], [3, 4]]), feat('OLD', [[1, 2], [3, 4]])];

  it('keeps the display key each drawing had when its lines were made', async () => {
    const r = await mapDrawings([info(1, { display: 'shown-1' })], async () => geom, new Map());
    expect(r.drawings[0].display).toBe('shown-1');
  });

  it('fetches once per revision and placement, and applies layer toggles without refetching', async () => {
    let cache: GeometryCache = new Map();
    let calls = 0;
    const fetchGeometry = async () => {
      calls++;
      return geom;
    };
    const a = await mapDrawings([info(1)], fetchGeometry, cache);
    cache = a.cache;
    expect(calls).toBe(1);
    expect(a.drawings).toHaveLength(1);
    expect(a.drawings[0].opacity).toBe(0.5);
    expect(a.drawings[0].lines.features.map((f) => f.properties.layer)).toEqual(['ROAD']);

    const toggled = info(1, { layers: [{ name: 'OLD', visible: true }, { name: 'ROAD', visible: false }] });
    const b = await mapDrawings([toggled], fetchGeometry, cache);
    cache = b.cache;
    expect(calls).toBe(1);
    expect(b.drawings[0].lines.features.map((f) => f.properties.layer)).toEqual(['OLD']);

    const moved = info(1, { registration: { scale: 2 } } as Partial<DrawingInfo>);
    expect(placementKey(moved)).not.toBe(placementKey(info(1)));
    const c = await mapDrawings([moved], fetchGeometry, cache);
    cache = c.cache;
    expect(calls).toBe(2);
    expect(cache.size).toBe(1);

    expect((await mapDrawings([], fetchGeometry, cache)).cache.size).toBe(0);
  });

  it('refetches after a same-size refresh because the revision changed', async () => {
    let calls = 0;
    const fetchGeometry = async () => {
      calls++;
      return geom;
    };
    const a = await mapDrawings([info(1)], fetchGeometry, new Map());
    const b = await mapDrawings([info(1, { revision: 'r2' })], fetchGeometry, a.cache);
    expect(calls).toBe(2);
    expect(b.cache.size).toBe(1);
  });

  it('never changes the cache it is given, so a late answer leaves nothing behind', async () => {
    const cache: GeometryCache = new Map();
    let release: (g: DrawingFeature[]) => void = () => {};
    const slow = new Promise<DrawingFeature[]>((r) => (release = r));
    const pending = mapDrawings([info(1)], () => slow, cache);
    release(geom);
    const r = await pending;
    expect(cache.size).toBe(0);
    expect(r.cache.size).toBe(1);
  });

  it('applies only the newest of out-of-order refreshes when the caller commits by sequence', async () => {
    // The same guard App uses: commit a result only if no newer refresh has started.
    let committed: GeometryCache = new Map();
    let seq = 0;
    async function refresh(list: DrawingInfo[], fetchGeometry: () => Promise<DrawingFeature[]>) {
      const mine = ++seq;
      const r = await mapDrawings(list, fetchGeometry, committed);
      if (mine === seq) committed = r.cache;
      return mine === seq;
    }
    let releaseOld: (g: DrawingFeature[]) => void = () => {};
    const old = new Promise<DrawingFeature[]>((r) => (releaseOld = r));
    const first = refresh([info(1, { revision: 'old' })], () => old);
    const second = refresh([info(1, { revision: 'new' })], async () => geom);
    expect(await second).toBe(true);
    releaseOld(geom);
    expect(await first).toBe(false);
    expect([...committed.keys()].every((k) => k.includes(':new:'))).toBe(true);
  });

  it('counts features that could not be placed', async () => {
    const bad = [feat('ROAD', [[1, 2], [3, 4]]), feat('ROAD', [[1, 2], [Number.NaN, 4]])];
    const r = await mapDrawings([info(1)], async () => bad, new Map());
    expect(r.dropped).toBe(1);
    expect(r.drawings[0].lines.features).toHaveLength(1);
  });

  it('skips unregistered and switched-off drawings and reports one that fails', async () => {
    const cache: GeometryCache = new Map();
    const fetchGeometry = async (id: number) => {
      if (id === 3) throw new Error('boom');
      return geom;
    };
    const r = await mapDrawings(
      [info(1, { registration: null }), info(2, { visible: false }), info(3), info(4)],
      fetchGeometry,
      cache,
    );
    expect(r.drawings.map((d) => d.id)).toEqual([4]);
    expect(r.failed).toEqual([3]);
    expect(r.reasons[3]).toBe('Error: boom');
  });

  it('draws drawings from different places together, each from its own geometry', async () => {
    const ny = [feat('A', [[-74, 40.7], [-73.9, 40.8]])];
    const sea = [feat('B', [[-122.4, 47.5], [-122.3, 47.6]])];
    const r = await mapDrawings([info(1), info(2)], async (id) => (id === 1 ? ny : sea), new Map());
    expect(r.drawings.map((d) => d.id)).toEqual([1, 2]);
    expect(r.drawings[0].lines.features[0].geometry.coordinates[0]).toEqual([-74, 40.7]);
    expect(r.drawings[1].lines.features[0].geometry.coordinates[0]).toEqual([-122.4, 47.5]);
  });

  it('leaves off a drawing that would push the total over the limit and says why', async () => {
    const big = Array.from({ length: MAP_TOTAL_POINTS / 2 - 10 }, (_, i) => [i / 1e6, 0] as [number, number]);
    const g = [feat('A', big)];
    const r = await mapDrawings([info(1), info(2), info(3)], async () => g, new Map());
    // Two fit; the third would be over, and is reported rather than silently missing.
    expect(r.drawings.map((d) => d.id)).toEqual([1, 2]);
    expect(r.failed).toEqual([3]);
    expect(r.reasons[3]).toBe(TOO_MUCH_TOGETHER);
    // It is not kept in the cache, so a later smaller map fetches it afresh.
    expect(r.cache.size).toBe(2);
  });
});

describe('layers and the project filter', () => {
  it('drops a layer the moment its drawing is filtered out, before any reload', () => {
    const layer = (id: number) => ({ id, key: `k${id}`, display: `d${id}`, opacity: 1 }) as unknown as MapDrawing;
    const loaded = [layer(1), layer(2), layer(3)];
    expect(layersForDrawings(loaded, [{ id: 1 }, { id: 3 }]).map((l) => l.id)).toEqual([1, 3]);
    expect(layersForDrawings(loaded, [])).toEqual([]);
    // A drawing the filter now allows but that is not loaded yet is simply not there until loaded.
    expect(layersForDrawings(loaded, [{ id: 9 }])).toEqual([]);
  });
});

describe('warning and scale text', () => {
  it('words every warning code and pluralises', () => {
    expect(warningText({ code: 'unsupported', subject: 'SPLINE', count: 1 })).toBe('1 item of type SPLINE not drawn.');
    expect(warningText({ code: 'unsupported', subject: 'HATCH', count: 3 })).toBe('3 items of type HATCH not drawn.');
    expect(warningText({ code: 'malformed', subject: 'HATCH with an unclear boundary', count: 1 })).toBe(
      '1 damaged item skipped (HATCH with an unclear boundary).',
    );
    expect(warningText({ code: 'malformed', subject: '', count: 2 })).toBe('2 damaged items skipped.');
    expect(warningText({ code: 'discontinuous', subject: 'alignment', count: 2 })).toBe(
      '2 gaps between segments of one alignment; the pieces are drawn separately, not joined.',
    );
    for (const code of ['paper_space', 'tilted_plane', 'bad_block_reference', 'malformed', 'truncated', 'new_code']) {
      expect(warningText({ code, subject: 'X', count: 2 }).length).toBeGreaterThan(10);
    }
  });

  it('flags a scale that disagrees with the declared unit', () => {
    expect(scaleNote('feet', 0.3048)).toBeNull();
    expect(scaleNote('feet', 0.3048 * 1.019)).toBeNull();
    expect(scaleNote('feet', 1)).toContain('3.28');
    expect(scaleNote('unitless', 5)).toBeNull();
    expect(scaleNote('meters', NaN)).toBeNull();
  });
});

describe('placement view', () => {
  const row = (x: string, y: string, lon: string, lat: string) => ({ x, y, lon, lat });
  const rowsA = [row('0', '0', '-73.9', '40.7'), row('1000', '0', '-73.888', '40.7'), row('', '', '', '')];
  const edited = [row('0', '0', '-73.9', '40.7'), row('1000', '0', '-73.5', '40.7')];
  const fit = (scale: number) => ({ scale }) as unknown as Registration;
  const local = (saved: boolean, revision = 'r1') => ({
    snapshot: controlsSnapshot(rowsA),
    revision,
    fit: fit(1),
    saved,
  });

  it('ignores blank rows and spaces when comparing control text', () => {
    const spaced = [row(' 0', '0 ', '-73.9', '40.7'), row('1000', '0', '-73.888', '40.7')];
    expect(controlsSnapshot(spaced)).toBe(controlsSnapshot(rowsA));
    expect(controlsSnapshot([...rowsA, row('', '', '', '5')])).not.toBe(controlsSnapshot(rowsA));
  });

  it('labels a check as a preview and a save as the saved placement', () => {
    expect(shownPlacement(local(false), rowsA, null, 'r1')).toEqual({
      fit: fit(1),
      label: 'Preview',
      edited: false,
      reloaded: false,
    });
    expect(shownPlacement(local(true), rowsA, fit(1), 'r1').label).toBe('Saved placement');
  });

  it('hides a preview once the text is edited and asks for a new check', () => {
    expect(shownPlacement(local(false), edited, null, 'r1')).toEqual({
      fit: null,
      label: null,
      edited: true,
      reloaded: false,
    });
  });

  it('keeps showing the stored placement, labelled as saved, after an edit', () => {
    const v = shownPlacement(local(true), edited, fit(1), 'r1');
    expect(v.fit).toEqual(fit(1));
    expect(v.label).toBe('Saved placement');
    expect(v.edited).toBe(true);
  });

  it('drops a saved fit when the stored placement is gone after a changed-file reload', () => {
    // Same id, new revision, registration cleared by the store: no "Saved placement".
    const v = shownPlacement(local(true, 'r1'), rowsA, null, 'r2');
    expect(v).toEqual({ fit: null, label: null, edited: false, reloaded: true });
  });

  it('drops a preview from an older revision', () => {
    const v = shownPlacement(local(false, 'r1'), rowsA, null, 'r2');
    expect(v.fit).toBeNull();
    expect(v.reloaded).toBe(true);
  });

  it('does not call a fit saved unless a stored placement exists', () => {
    const v = shownPlacement(local(true), rowsA, null, 'r1');
    expect(v.fit).toBeNull();
    expect(v.label).toBeNull();
  });

  it('shows nothing before any check on an unplaced drawing', () => {
    expect(shownPlacement(null, rowsA, null, 'r1')).toEqual({
      fit: null,
      label: null,
      edited: false,
      reloaded: false,
    });
  });

  it('asks for confirmation when controls survive a file change that dropped the placement', () => {
    const c = [{ drawing: [0, 0], lon: 1, lat: 1 }] as DrawingInfo['controls'];
    expect(needsConfirmation({ controls: c, registration: null, knownCrs: null })).toBe(true);
    expect(needsConfirmation({ controls: c, registration: fit(1), knownCrs: null })).toBe(false);
    expect(needsConfirmation({ controls: [], registration: null, knownCrs: null })).toBe(false);
  });
});

describe('known coordinate systems', () => {
  const crs = (code: string, name: string) =>
    ({ code, name, unit: 'meters', area: [0, 0, 1, 1], datumNote: null }) as import('./api').CrsDef;

  it('counts a known system as placed, and puts it in the placement key', () => {
    const base = { id: 1, revision: 'r', visible: true, registration: null, knownCrs: null } as unknown as DrawingInfo;
    const known = { ...base, knownCrs: { code: 'EPSG:32618' } } as unknown as DrawingInfo;
    expect(isPlaced(base)).toBe(false);
    expect(isPlaced(known)).toBe(true);
    expect(plottable([base, known])).toEqual([known]);
    expect(placementKey(base)).not.toBe(placementKey(known));
    expect(needsConfirmation({ controls: [{ drawing: [0, 0], lon: 1, lat: 1 }], registration: null, knownCrs: known.knownCrs })).toBe(false);
  });

  it('parses a region and refuses one too wide, backwards or out of range', () => {
    const t = (w: string, s: string, e: string, n: string) => parseRegion({ west: w, south: s, east: e, north: n });
    expect(t('-74.1', '40.6', '-73.8', '40.9')).toEqual({ ok: true, region: [-74.1, 40.6, -73.8, 40.9] });
    for (const bad of [
      t('-76', '40', '-73', '41'),
      t('-73.8', '40.6', '-74.1', '40.9'),
      t('-74', '40.9', '-73', '40.6'),
      t('-74', '40', '-73', '91'),
      t('', '40', '-73', '41'),
      t('x', '40', '-73', '41'),
    ]) {
      expect(bad.ok).toBe(false);
    }
  });

  it('groups the list with US state systems first and nothing dropped', () => {
    const us = (code: string, name: string) => ({ ...crs(code, name), area: [-124, 46, -117, 49] as [number, number, number, number] });
    const list = [crs('EPSG:32618', 'WGS 84 / UTM zone 18N'), us('EPSG:2926', 'NAD83(HARN) / Washington North (ftUS)'), us('EPSG:2927', 'NAD83(HARN) / Washington South (ftUS)'), crs('EPSG:2056', 'CH1903+ / LV95'), { ...us('EPSG:5070', 'NAD83 / Conus Albers'), area: [-124.79, 24.41, -66.91, 49.38] as [number, number, number, number] }];
    const g = groupCrs(list);
    expect(g.map((x) => x.label)).toEqual(['US systems (NAD83)', 'UTM zones', 'Other systems']);
    // A national grid is honestly labelled as a US NAD83 system, not as State Plane.
    expect(g[0].items.map((c) => c.code)).toEqual(['EPSG:5070', 'EPSG:2926', 'EPSG:2927']);
    expect(g.flatMap((x) => x.items).length).toBe(5);
  });

  it('filters the catalog by code or name words', () => {
    const list = [crs('EPSG:32618', 'WGS 84 / UTM zone 18N'), crs('EPSG:26918', 'NAD83 / UTM zone 18N'), crs('EPSG:2227', 'NAD83 / California zone 3')];
    expect(filterCrs(list, '').length).toBe(3);
    expect(filterCrs(list, 'nad83 utm').map((c) => c.code)).toEqual(['EPSG:26918']);
    expect(filterCrs(list, '2227').map((c) => c.code)).toEqual(['EPSG:2227']);
    expect(filterCrs(list, 'zzz')).toEqual([]);
  });

  it('knows whether a unit is usable and describes the confirmation', () => {
    expect(unitsKnown('meters')).toBe(true);
    expect(unitsKnown('unitless')).toBe(false);
    expect(unitsKnown('other')).toBe(false);
    expect(confirmationText({ confirmation: { kind: 'region' }, maxErrorM: null })).toMatch(/region/);
    expect(confirmationText({ confirmation: { kind: 'controls' }, maxErrorM: 3.456 })).toMatch(/3\.46 m/);
  });
});

describe('suggestions and the placement guard', () => {
  const sys = (code: string) => ({ code, name: code, unit: 'meters', area: [0, 0, 1, 1], datumNote: null }) as import('./api').CrsDef;
  const all = [sys('A'), sys('B'), sys('C')];
  const rt = (w: string) => ({ west: w, south: '40', east: '-73', north: '41' });

  it('ties a suggestion to the exact region and to region mode', () => {
    const k1 = regionKey(rt('-74'));
    const s = { key: k1, list: [sys('A')] };
    expect(offeredSystems(all, s, 'region', k1)).toEqual([sys('A')]);
    // Region edited: the old suggestion no longer applies.
    expect(offeredSystems(all, s, 'region', regionKey(rt('-74.5')))).toBe(all);
    // Places-I-know mode shows everything even though a suggestion is kept.
    expect(offeredSystems(all, s, 'controls', k1)).toBe(all);
    expect(offeredSystems(all, null, 'region', k1)).toBe(all);
    expect(regionKey(rt(' -74 '))).toBe(k1);
  });

  it('drops a late answer after the region changed or region mode was left', () => {
    const k = regionKey(rt('-74'));
    const list = [sys('A')];
    const ok = settleSuggestion({ key: k, how: 'region' }, { key: k, how: 'region' }, list, 'B');
    // Kept, and the chosen system is cleared because it is not among the suggestions.
    expect(ok).toEqual({ suggestion: { key: k, list }, chosen: '' });
    expect(settleSuggestion({ key: k, how: 'region' }, { key: k, how: 'region' }, list, 'A')?.chosen).toBe('A');
    // Region edited meanwhile.
    expect(settleSuggestion({ key: k, how: 'region' }, { key: regionKey(rt('-70')), how: 'region' }, list, 'B')).toBeNull();
    // Switched to places I know meanwhile: nothing, including the selection, changes.
    expect(settleSuggestion({ key: k, how: 'region' }, { key: k, how: 'controls' }, list, 'B')).toBeNull();
  });

  it('keeps one placement write per drawing across a screen remount', async () => {
    const seen: number[][] = [];
    // The guards live above the screen; a remounted screen is handed the same object.
    const guards = createPlacementGuards((ids) => seen.push(ids));
    let release!: () => void;
    const first = guards.run(7, () => new Promise<string>((r) => (release = () => r('first'))));
    expect(guards.isBusy(7)).toBe(true);
    // "Remount": a new screen uses the same guards and is refused for that drawing only.
    await expect(guards.run(7, async () => 'second')).rejects.toMatch(/still running/);
    await expect(guards.run(8, async () => 'other')).resolves.toBe('other');
    release();
    await expect(first).resolves.toBe('first');
    expect(guards.isBusy(7)).toBe(false);
    expect(seen[0]).toEqual([7]);
    // A failing write frees the drawing too.
    await expect(guards.run(7, async () => { throw 'boom'; })).rejects.toBe('boom');
    await expect(guards.run(7, async () => 'third')).resolves.toBe('third');
  });

  it('a clear that abandons a running check cannot leave the controls disabled', () => {
    const states: boolean[] = [];
    const run = createLatestRun((w) => states.push(w));
    const preview = run.begin();
    expect(states).toEqual([true]);
    // Clear finishes first and abandons the preview.
    run.invalidate();
    expect(states).toEqual([true, false]);
    // The preview then finishes late: it must not apply, and must not flip anything back.
    expect(run.isCurrent(preview)).toBe(false);
    run.end(preview);
    expect(states).toEqual([true, false]);
    // A newer request is unaffected by an older one ending.
    const a = run.begin();
    const b = run.begin();
    run.end(a);
    expect(states).toEqual([true, false, true]);
    run.end(b);
    expect(states).toEqual([true, false, true, false]);
  });
});

describe('drawingBounds', () => {
  const layer = (id: number, pts: [number, number][]) => ({
    id,
    key: `k${id}`,
    display: `d${id}`,
    opacity: 1,
    lines: toLines([feat('A', pts)], new Set()),
  });
  it('covers every line of every drawing', () => {
    expect(drawingBounds([layer(1, [[10, 20], [11, 21]]), layer(2, [[9, 22], [10, 19]])])).toEqual([
      [9, 19],
      [11, 22],
    ]);
  });
  it('is null when nothing is drawn', () => {
    expect(drawingBounds([])).toBeNull();
    expect(drawingBounds([{ id: 1, key: 'k1', display: 'd1', opacity: 1, lines: toLines([], new Set()) }])).toBeNull();
  });
});

describe('shouldFrameDrawings', () => {
  const st = (key: string, hasPhotos: boolean) => ({ key, hasPhotos });
  it('frames a drawing that appears or is re-placed while no photo is framed', () => {
    expect(shouldFrameDrawings(st('', false), st('a', false))).toBe(true);
    expect(shouldFrameDrawings(st('a', false), st('a2', false))).toBe(true);
  });
  it('frames when the last located photo goes away and a drawing remains', () => {
    expect(shouldFrameDrawings(st('a', true), st('a', false))).toBe(true);
  });
  it('leaves the camera alone for unchanged drawings, photos present or nothing drawn', () => {
    expect(shouldFrameDrawings(st('a', false), st('a', false))).toBe(false);
    expect(shouldFrameDrawings(st('', false), st('a', true))).toBe(false);
    expect(shouldFrameDrawings(st('a', true), st('', false))).toBe(false);
  });
});

describe('nextFrameState', () => {
  const st = (key: string, hasPhotos: boolean) => ({ key, hasPhotos });
  it('keeps the camera when the only drawing is hidden and shown again', () => {
    const hidden = nextFrameState(st('a', false), st('', false));
    expect(hidden).toEqual(st('a', false));
    expect(shouldFrameDrawings(hidden, st('a', false))).toBe(false);
  });
  it('still frames a different drawing shown after the old one was hidden', () => {
    const hidden = nextFrameState(st('a', false), st('', false));
    expect(shouldFrameDrawings(hidden, st('b', false))).toBe(true);
  });
  it('adopts the new state when something is drawn', () => {
    expect(nextFrameState(st('a', true), st('b', false))).toEqual(st('b', false));
  });
});

describe('holdsMap', () => {
  const d = (visible: boolean, placed: boolean) =>
    ({ visible, registration: placed ? {} : null, knownCrs: null }) as unknown as DrawingInfo;
  it('keeps the map for a placed drawing even when it is switched off', () => {
    expect(holdsMap([d(false, true)])).toBe(true);
    expect(holdsMap([d(true, true)])).toBe(true);
  });
  it('lets go when nothing is placed', () => {
    expect(holdsMap([])).toBe(false);
    expect(holdsMap([d(true, false)])).toBe(false);
  });
});

describe('drawingFrame', () => {
  const layer = (id: number, pts: [number, number][]) => ({
    id,
    key: `k${id}`,
    display: `d${id}`,
    opacity: 1,
    lines: toLines([feat('A', pts)], new Set()),
  });
  const list = [layer(1, [[10, 20], [11, 21]]), layer(2, [[-5, 40], [-4, 41]])];
  it('frames only the chosen drawing', () => {
    expect(drawingFrame(list, 2)).toEqual([[-5, 40], [-4, 41]]);
  });
  it('is null for a drawing that is not drawn', () => {
    expect(drawingFrame(list, 3)).toBeNull();
    expect(drawingFrame([], 1)).toBeNull();
  });
});

describe('zoomableIds', () => {
  it('leaves out drawings whose layers are all hidden', () => {
    const mk = (id: number, hide: boolean) => ({
      id,
      key: `k${id}`,
      display: `d${id}`,
      opacity: 1,
      lines: toLines([feat('A', [[1, 2], [3, 4]])], new Set(hide ? ['A'] : [])),
    });
    expect(zoomableIds([mk(1, false), mk(2, true)])).toEqual([1]);
  });
});

describe('crsHintText', () => {
  it('names what the file says, and nothing when it says nothing', () => {
    expect(crsHintText({ name: 'Synthetic grid', epsg: 32633 })).toBe('Synthetic grid (EPSG:32633)');
    expect(crsHintText({ name: null, epsg: 32633 })).toBe('EPSG:32633');
    expect(crsHintText({ name: '  Local  ', epsg: null })).toBe('Local');
    expect(crsHintText({ name: ' ', epsg: null })).toBeNull();
    expect(crsHintText(null)).toBeNull();
  });
});

describe('suggestion helpers', () => {
  it('names the datum and keeps the suggested code first', () => {
    expect(datumLabel('NAD83(HARN) / Florida East (US survey feet)')).toBe('NAD83(HARN)');
    expect(datumLabel('Plain')).toBe('Plain');
    const s = {
      code: 'EPSG:2236',
      name: 'NAD83 / Florida East (US survey feet)',
      also: [{ code: 'EPSG:2881', name: 'NAD83(HARN) / Florida East (US survey feet)' }],
    };
    expect(datumChoices(s)).toEqual([
      { code: 'EPSG:2236', label: 'NAD83' },
      { code: 'EPSG:2881', label: 'NAD83(HARN)' },
    ]);
  });

  it('shows the full name and code when differently named systems share a grid', () => {
    const s = {
      code: 'EPSG:2260',
      name: 'NAD83 / New York East (ftUS)',
      also: [{ code: 'EPSG:3424', name: 'NAD83 / New Jersey (ftUS)' }],
    };
    expect(datumChoices(s)).toEqual([
      { code: 'EPSG:2260', label: 'NAD83 / New York East (ftUS) (EPSG:2260)' },
      { code: 'EPSG:3424', label: 'NAD83 / New Jersey (ftUS) (EPSG:3424)' },
    ]);
  });

  it('labels the fit without calling it proof', () => {
    expect(fitText({ close: true })).toBe('Close fit');
    expect(fitText({ close: false })).toBe('Possible fit');
  });
});
