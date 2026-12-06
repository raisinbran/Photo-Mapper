import type { Point } from './api';

/** Shared by the map and the list. Empty fields do not filter. */
export type Filters = {
  /** Exact camera text from the catalogue, or '' for any. */
  camera: string;
  /** Inclusive YYYY-MM-DD bounds on the camera's printed date; '' for open. */
  from: string;
  to: string;
};

export const noFilters: Filters = { camera: '', from: '', to: '' };

export const isActive = (f: Filters) => f.camera !== '' || f.from !== '' || f.to !== '';

const DATE = /^\d{4}-\d{2}-\d{2}$/;

/**
 * Photos matching every active filter. The date test compares the calendar date printed by the
 * camera, as text, so no time zone is invented. While a date bound is set, photos with no usable
 * date do not match. A reversed range matches nothing.
 */
export function applyFilters(points: Point[], f: Filters): Point[] {
  if (!isActive(f)) return points;
  const from = DATE.test(f.from) ? f.from : '';
  const to = DATE.test(f.to) ? f.to : '';
  return points.filter((p) => {
    if (f.camera !== '' && p.camera !== f.camera) return false;
    if (from !== '' || to !== '') {
      if (p.taken === null) return false;
      if (from !== '' && p.taken < from) return false;
      if (to !== '' && p.taken > to) return false;
    }
    return true;
  });
}

/** Distinct cameras in the catalogue, sorted for the picker. */
export function cameras(points: Point[]): string[] {
  const set = new Set<string>();
  for (const p of points) if (p.camera !== null) set.add(p.camera);
  return [...set].sort((a, b) => a.localeCompare(b));
}
