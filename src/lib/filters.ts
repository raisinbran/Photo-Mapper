import type { PhotoGroup, Point } from './api';
import { inBounds, isLocated, type Bounds } from './geo';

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
  /** One project id, `'none'` for photos in no project, or null for all projects. */
  project: number | 'none' | null;
  /** Tag ids a photo must all have. Replace the array; never change it in place. */
  tags: readonly number[];
  /** Text the file name must contain, ignoring letter case. Not a path search or a pattern. */
  search: string;
  /** A map area set by the person; only located photos inside it match. Separate from list scope. */
  area: Bounds | null;
};

export const noFilters: Filters = {
  camera: '',
  from: '',
  to: '',
  undated: 'hide',
  project: null,
  tags: [],
  search: '',
  area: null,
};

export const isActive = (f: Filters) =>
  f.camera !== '' ||
  f.from !== '' ||
  f.to !== '' ||
  f.undated !== 'hide' ||
  f.project !== null ||
  f.tags.length > 0 ||
  f.search.trim() !== '' ||
  f.area !== null;

/** Text folded the same way for the search and the file name: NFC, then lower case. */
const fold = (s: string) => s.normalize('NFC').toLowerCase();

/** Member photo ids of each project and tag, and every photo in at least one project. */
export type GroupIndex = { members: Map<number, Set<number>>; inAProject: Set<number> };

export function indexGroups(groups: readonly PhotoGroup[]): GroupIndex {
  const members = new Map<number, Set<number>>();
  const inAProject = new Set<number>();
  for (const g of groups) {
    members.set(g.id, new Set(g.photoIds));
    if (g.kind === 'project') for (const id of g.photoIds) inAProject.add(id);
  }
  return { members, inAProject };
}

const noGroups: GroupIndex = { members: new Map(), inAProject: new Set() };

/**
 * The filters without any project or tag that no longer exists, and whether the project filter was
 * one of them. Returns the same object when nothing was dropped.
 */
export function pruneGroups(f: Filters, groups: readonly PhotoGroup[]) {
  const ids = new Set(groups.map((g) => g.id));
  const lostProject = typeof f.project === 'number' && !ids.has(f.project);
  // With no projects left the picker is hidden, so "in no project" would be an invisible filter.
  const noneLeft = f.project === 'none' && !groups.some((g) => g.kind === 'project');
  const tags = f.tags.filter((t) => ids.has(t));
  if (!lostProject && !noneLeft && tags.length === f.tags.length) return { filters: f, lostProject: false };
  return { filters: { ...f, project: lostProject || noneLeft ? null : f.project, tags }, lostProject };
}

const DATE = /^\d{4}-\d{2}-\d{2}$/;

/**
 * Photos matching every active filter. A project or tag filter matches by photo id, so it needs
 * `groups`; an id with no entry there matches nothing. The date test compares the calendar date printed by the
 * camera, as text, so no time zone is invented. Photos with no usable date follow `undated`. A
 * reversed range matches nothing dated.
 */
export function applyFilters(points: Point[], f: Filters, groups: GroupIndex = noGroups): Point[] {
  if (!isActive(f)) return points;
  const project = typeof f.project === 'number' ? (groups.members.get(f.project) ?? new Set()) : null;
  const tags = f.tags.map((t) => groups.members.get(t) ?? new Set<number>());
  const search = fold(f.search.trim());
  const area = f.area;
  const from = DATE.test(f.from) ? f.from : '';
  const to = DATE.test(f.to) ? f.to : '';
  return points.filter((p) => {
    if (f.camera !== '' && p.camera !== f.camera) return false;
    if (project !== null && !project.has(p.id)) return false;
    if (f.project === 'none' && groups.inAProject.has(p.id)) return false;
    if (!tags.every((t) => t.has(p.id))) return false;
    if (search !== '' && !fold(p.label).includes(search)) return false;
    if (area !== null && !(isLocated(p) && inBounds(p, area))) return false;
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
