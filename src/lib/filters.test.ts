import { describe, expect, it } from 'vitest';
import type { PhotoGroup, Point } from './api';
import { applyFilters, areaFromCamera, cameras, drawingsForProject, indexGroups, isActive, nameMatcher, noFilters, pruneGroups } from './filters';

const pt = (id: number, camera: string | null, taken: string | null): Point => ({
  id, label: `p${id}`, lon: 0, lat: 0, flagged: false, missing: false, rev: null, camera, taken,
});
const all = [
  pt(1, 'Canon R5', '2024-06-01'),
  pt(2, 'Canon R5', '2024-06-15'),
  pt(3, 'Pixel 8', '2024-06-15'),
  pt(4, null, null),
];
const ids = (l: Point[]) => l.map((p) => p.id);

describe('applyFilters', () => {
  it('passes everything, undated included, when nothing is set', () => {
    expect(isActive(noFilters)).toBe(false);
    expect(applyFilters(all, noFilters)).toBe(all);
  });
  it('filters by camera', () => {
    expect(ids(applyFilters(all, { ...noFilters, camera: 'Canon R5' }))).toEqual([1, 2]);
  });
  it('treats date bounds as inclusive calendar dates', () => {
    expect(ids(applyFilters(all, { ...noFilters, from: '2024-06-15' }))).toEqual([2, 3]);
    expect(ids(applyFilters(all, { ...noFilters, to: '2024-06-01' }))).toEqual([1]);
    expect(ids(applyFilters(all, { ...noFilters, from: '2024-06-01', to: '2024-06-15' }))).toEqual([1, 2, 3]);
  });
  it('drops undated photos while a date bound is set', () => {
    expect(ids(applyFilters(all, { ...noFilters, to: '2099-01-01' }))).toEqual([1, 2, 3]);
  });
  it('can include undated photos with a date range, or show only them', () => {
    const range = { ...noFilters, from: '2024-06-15', undated: 'include' as const };
    expect(ids(applyFilters(all, range))).toEqual([2, 3, 4]);
    expect(ids(applyFilters(all, { ...noFilters, undated: 'only' }))).toEqual([4]);
    // "only" ignores the date bounds but still honours the camera.
    expect(ids(applyFilters(all, { ...noFilters, from: '2030-01-01', undated: 'only' }))).toEqual([4]);
    expect(applyFilters(all, { ...noFilters, camera: 'Canon R5', undated: 'only' })).toEqual([]);
    // Without a date bound, including is the same as showing everything.
    expect(ids(applyFilters(all, { ...noFilters, undated: 'include' }))).toEqual([1, 2, 3, 4]);
  });
  it('combines camera and date', () => {
    expect(ids(applyFilters(all, { ...noFilters, camera: 'Canon R5', from: '2024-06-10' }))).toEqual([2]);
  });
  it('matches nothing for a reversed range and ignores half-typed dates', () => {
    expect(applyFilters(all, { ...noFilters, from: '2024-06-15', to: '2024-06-01' })).toEqual([]);
    expect(ids(applyFilters(all, { ...noFilters, from: '2024-06' }))).toEqual([1, 2, 3, 4]);
  });
});

const groups: PhotoGroup[] = [
  { id: 10, kind: 'project', name: 'Site A', photoIds: [1, 2], drawingIds: [] },
  { id: 11, kind: 'project', name: 'Site B', photoIds: [2], drawingIds: [] },
  { id: 20, kind: 'tag', name: 'Damage', photoIds: [2, 3], drawingIds: [] },
  { id: 21, kind: 'tag', name: 'Roof', photoIds: [3, 4], drawingIds: [] },
];
const index = indexGroups(groups);

describe('project and tag filters', () => {
  it('counts as active', () => {
    expect(isActive({ ...noFilters, project: 10 })).toBe(true);
    expect(isActive({ ...noFilters, project: 'none' })).toBe(true);
    expect(isActive({ ...noFilters, tags: [20] })).toBe(true);
  });
  it('filters by one project, or by photos in no project', () => {
    expect(ids(applyFilters(all, { ...noFilters, project: 10 }, index))).toEqual([1, 2]);
    expect(ids(applyFilters(all, { ...noFilters, project: 11 }, index))).toEqual([2]);
    expect(ids(applyFilters(all, { ...noFilters, project: 'none' }, index))).toEqual([3, 4]);
  });
  it('needs every chosen tag', () => {
    expect(ids(applyFilters(all, { ...noFilters, tags: [20] }, index))).toEqual([2, 3]);
    expect(ids(applyFilters(all, { ...noFilters, tags: [20, 21] }, index))).toEqual([3]);
  });
  it('combines with camera and project', () => {
    expect(ids(applyFilters(all, { ...noFilters, camera: 'Canon R5', tags: [20] }, index))).toEqual([2]);
    expect(applyFilters(all, { ...noFilters, project: 10, tags: [21] }, index)).toEqual([]);
  });
  it('matches nothing for a project or tag it does not know', () => {
    expect(applyFilters(all, { ...noFilters, project: 99 }, index)).toEqual([]);
    expect(applyFilters(all, { ...noFilters, tags: [99] })).toEqual([]);
  });
  it('drops deleted projects and tags and says when the project went', () => {
    const f = { ...noFilters, project: 11, tags: [20, 21] };
    expect(pruneGroups(f, groups).filters).toBe(f);
    const left = groups.filter((g) => g.id !== 11 && g.id !== 21);
    expect(pruneGroups(f, left)).toEqual({ filters: { ...f, project: null, tags: [20] }, lostProject: true });
    expect(pruneGroups({ ...f, project: 'none' }, left).lostProject).toBe(false);
    const noProjects = groups.filter((g) => g.kind === 'tag');
    expect(pruneGroups({ ...noFilters, project: 'none' }, noProjects)).toEqual({ filters: noFilters, lostProject: false });
  });
});

describe('file name search and map area', () => {
  const at = (id: number, label: string, lon: number | null, lat: number | null): Point => ({
    ...pt(id, null, null), label, lon, lat,
  });
  const places = [
    at(1, 'Site_A-001.JPG', 179.5, 10),
    at(2, 'site_a-002.jpg', -179.5, 10),
    at(3, 'Ölbrücke.png', 0, 10),
    at(4, 'no-gps.jpg', null, null),
    at(5, 'edge.jpg', 170, 20),
  ];
  it('matches a literal part of the file name, ignoring letter case and spaces around it', () => {
    expect(ids(applyFilters(places, { ...noFilters, search: ' SITE_A ' }))).toEqual([1, 2]);
    expect(ids(applyFilters(places, { ...noFilters, search: 'ölbrücke'.normalize('NFD') }))).toEqual([3]);
    // Pattern characters are plain text, not a pattern.
    expect(applyFilters(places, { ...noFilters, search: 'site.a' })).toEqual([]);
    expect(isActive({ ...noFilters, search: '   ' })).toBe(false);
  });
  it('matches letters under simple case folding, not longer folds', () => {
    const has = (name: string, q: string) => nameMatcher(q)!(name);
    expect(has('ΟΣ_001.jpg', 'οσ')).toBe(true);
    expect(has('οδος.jpg', 'ΟΔΟΣ')).toBe(true);
    expect(has('ẞ.jpg', 'ß')).toBe(true);
    expect(has('Straße.jpg', 'STRASSE')).toBe(false);
    expect(has('a.b(1)[x]/y|z^$.jpg', '.B(1)[X]/Y|Z^$')).toBe(true);
    expect(has('ab.jpg', 'a.')).toBe(false);
    expect(nameMatcher('  ')).toBeNull();
  });
  it('takes the area from the camera only when the map is loaded, still, north-up and flat', () => {
    const bounds = { west: 170, south: 0, east: 190, north: 20 };
    const cam = { moving: false, bearing: 0, pitch: 0, bounds };
    expect(areaFromCamera(null)).toContain('still loading');
    expect(areaFromCamera({ ...cam, moving: true })).toContain('still moving');
    expect(areaFromCamera({ ...cam, pitch: 10 })).toContain('turned or tilted');
    const area = areaFromCamera(cam);
    expect(area).toEqual(bounds);
    expect(area).not.toBe(bounds);
  });
  it('keeps located photos inside the area, across the antimeridian, edges included', () => {
    const area = { west: 170, south: 0, east: 190, north: 20 };
    expect(isActive({ ...noFilters, area })).toBe(true);
    expect(ids(applyFilters(places, { ...noFilters, area }))).toEqual([1, 2, 5]);
  });
  it('never treats a photo without a location as inside an area', () => {
    const world = { west: -180, south: -90, east: 180, north: 90 };
    expect(ids(applyFilters(places, { ...noFilters, area: world }))).toEqual([1, 2, 3, 5]);
  });
  it('combines search and area with the other filters', () => {
    const area = { west: 170, south: 0, east: 190, north: 20 };
    expect(ids(applyFilters(places, { ...noFilters, area, search: '002' }))).toEqual([2]);
  });
});

describe('cameras', () => {
  it('lists distinct recorded cameras, sorted', () => {
    expect(cameras(all)).toEqual(['Canon R5', 'Pixel 8']);
  });
});

describe('drawings and the project filter', () => {
  const g: PhotoGroup[] = [
    { id: 1, kind: 'project', name: 'Bridge', photoIds: [], drawingIds: [10, 11] },
    { id: 2, kind: 'project', name: 'Harbour', photoIds: [], drawingIds: [11, 12] },
    { id: 9, kind: 'tag', name: 'Old', photoIds: [], drawingIds: [] },
  ];
  const all = [10, 11, 12, 13].map((id) => ({ id }));
  const ids = (project: number | 'none' | null) =>
    drawingsForProject(all, project, indexGroups(g)).map((d) => d.id);

  it('shows every drawing with no project chosen, so projects show together', () => {
    expect(ids(null)).toEqual([10, 11, 12, 13]);
  });

  it('keeps a project\'s own drawings and those in no project', () => {
    expect(ids(1)).toEqual([10, 11, 13]);
    expect(ids(2)).toEqual([11, 12, 13]);
  });

  it('shows only drawings in no project for "in no project"', () => {
    expect(ids('none')).toEqual([13]);
  });
});
