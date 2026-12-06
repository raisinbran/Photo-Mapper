import { describe, expect, it } from 'vitest';
import type { Point } from './api';
import { applyFilters, cameras, isActive, noFilters } from './filters';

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
    expect(ids(applyFilters(all, { camera: 'Canon R5', from: '2024-06-10', to: '', undated: 'hide' }))).toEqual([2]);
  });
  it('matches nothing for a reversed range and ignores half-typed dates', () => {
    expect(applyFilters(all, { ...noFilters, from: '2024-06-15', to: '2024-06-01' })).toEqual([]);
    expect(ids(applyFilters(all, { ...noFilters, from: '2024-06' }))).toEqual([1, 2, 3, 4]);
  });
});

describe('cameras', () => {
  it('lists distinct recorded cameras, sorted', () => {
    expect(cameras(all)).toEqual(['Canon R5', 'Pixel 8']);
  });
});
