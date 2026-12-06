import type { Point } from './api';

/** Shared by the map and the list. Empty fields do not filter. */
export type Filters = {
  /** Exact camera text from the catalogue, or '' for any. */
  camera: string;
  /** Inclusive YYYY-MM-DD bounds on the camera's printed date; '' for open. */
  from: string;
  to: string;
  /**
   * What to do with photos that have no usable date: `hide` them while a date bound is set (the
   * default, and no filter at all otherwise), `include` them alongside dated matches, or show
   * `only` them, ignoring the date bounds.
   */
  undated: 'hide' | 'include' | 'only';
};

export const noFilters: Filters = { camera: '', from: '', to: '', undated: 'hide' };

export const isActive = (f: Filters) =>
  f.camera !== '' || f.from !== '' || f.to !== '' || f.undated !== 'hide';

const DATE = /^\d{4}-\d{2}-\d{2}$/;

/**
 * Photos matching every active filter. The date test compares the calendar date printed by the
 * camera, as text, so no time zone is invented. Photos with no usable date follow `undated`. A
 * reversed range matches nothing dated.
 */
export function applyFilters(points: Point[], f: Filters): Point[] {
  if (!isActive(f)) return points;
  const from = DATE.test(f.from) ? f.from : '';
  const to = DATE.test(f.to) ? f.to : '';
  return points.filter((p) => {
    if (f.camera !== '' && p.camera !== f.camera) return false;
    if (f.undated === 'only') return p.taken === null;
    if (from !== '' || to !== '') {
      if (p.taken === null) return f.undated === 'include';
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
