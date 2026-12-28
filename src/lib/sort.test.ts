import { describe, expect, it } from 'vitest';
import type { Point } from './api';
import { isSortKey, sortPoints } from './sort';

const pt = (id: number, label: string, camera: string | null, taken: string | null): Point => ({
  id, label, lon: 0, lat: 0, flagged: false, missing: false, rev: null, camera, taken,
});
const all = [
  pt(4, 'IMG_10.jpg', 'Pixel 8', '2024-06-15'),
  pt(1, 'img_9.jpg', null, '2024-06-01'),
  pt(3, 'Été.jpg', 'canon R5', null),
  pt(2, 'IMG_9.JPG', 'Canon R5', '2024-06-15'),
];
const ids = (l: Point[]) => l.map((p) => p.id);

describe('sortPoints', () => {
  it('keeps the order added by default and never changes its input', () => {
    const copy = [...all];
    expect(ids(sortPoints(all, 'added'))).toEqual([1, 2, 3, 4]);
    expect(all).toEqual(copy);
  });
  it('orders photos from one day by the time they were taken', () => {
    const day = [['10:00:00', 1], ['08:30:00', 2], ['16:05:00', 3]].map(([time, id]) => ({
      ...pt(id as number, `p${id}`, null, '2024-06-01'),
      takenAt: `2024:06:01 ${time}`,
    }));
    expect(ids(sortPoints(day, 'taken-asc'))).toEqual([2, 1, 3]);
    expect(ids(sortPoints(day, 'taken-desc'))).toEqual([3, 1, 2]);
  });

  it('sorts by date either way, with undated photos last and ties following the direction', () => {
    expect(ids(sortPoints(all, 'taken-asc'))).toEqual([1, 2, 4, 3]);
    expect(ids(sortPoints(all, 'taken-desc'))).toEqual([4, 2, 1, 3]);
  });
  it('sorts file names by number value and letter case (accents as the test locale sees them)', () => {
    expect(ids(sortPoints(all, 'name-asc'))).toEqual([3, 1, 2, 4]);
    expect(ids(sortPoints(all, 'name-desc'))).toEqual([4, 1, 2, 3]);
  });
  it('sorts by camera with no camera last', () => {
    expect(ids(sortPoints(all, 'camera-asc'))).toEqual([2, 3, 4, 1]);
  });
  it('accepts only known sort names from storage', () => {
    expect(isSortKey('name-asc')).toBe(true);
    expect(isSortKey('toString')).toBe(false);
    expect(isSortKey(null)).toBe(false);
  });
});
