import type { PhotoGroup, Point } from './api';
import { inBounds, isLocated, type Bounds } from './geo';
import type { CameraState } from './printJob';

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
  /**
   * Text the file name must contain, ignoring letter case (see `nameMatcher`), with spaces around it
   * trimmed. Not a path search or a pattern.
   */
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

/**
 * A literal, case-insensitive test for part of a file name. Both sides are NFC, and letters match
 * under Unicode simple case folding (a JavaScript `iu` regular expression with every character
 * escaped), so Σ, σ and ς match, and ẞ matches ß. Folds that change length are not applied: "ß"
 * does not match "ss", and Turkish İ does not match i. Returns null for an empty search.
 */
export function nameMatcher(search: string): ((name: string) => boolean) | null {
  const text = search.trim().normalize('NFC');
  if (text === '') return null;
  const re = new RegExp(text.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&'), 'iu');
  return (name) => re.test(name.normalize('NFC'));
}

/**
 * The map area from the camera as it is now, or why it can't be taken. The bounds MapView last
 * reported can lag a moving map, so only a loaded, settled, north-up and flat view is used.
 */
export function areaFromCamera(camera: CameraState | null): Bounds | string {
  if (!camera) return 'The map is still loading. Try again in a moment.';
  if (camera.moving) return 'The map is still moving. Use it as the area once it stops.';
  if (Math.abs(camera.bearing) > 1e-9 || Math.abs(camera.pitch) > 1e-9) {
    return 'The map is turned or tilted, so its view cannot be used as an area.';
  }
  return { ...camera.bounds };
}

/** Member photo ids of each project and tag, and every photo in at least one project. */
export type GroupIndex = {
  members: Map<number, Set<number>>;
  inAProject: Set<number>;
  /** Drawing ids of each project, and every drawing in at least one project. */
  drawingMembers: Map<number, Set<number>>;
  drawingInAProject: Set<number>;
};

export function indexGroups(groups: readonly PhotoGroup[]): GroupIndex {
  const members = new Map<number, Set<number>>();
  const inAProject = new Set<number>();
  const drawingMembers = new Map<number, Set<number>>();
  const drawingInAProject = new Set<number>();
  for (const g of groups) {
    members.set(g.id, new Set(g.photoIds));
    if (g.kind === 'project') {
      for (const id of g.photoIds) inAProject.add(id);
      drawingMembers.set(g.id, new Set(g.drawingIds));
      for (const id of g.drawingIds) drawingInAProject.add(id);
    }
  }
  return { members, inAProject, drawingMembers, drawingInAProject };
}

const noGroups: GroupIndex = {
  members: new Map(),
  inAProject: new Set(),
  drawingMembers: new Map(),
  drawingInAProject: new Set(),
};

/**
 * The drawings the project filter lets through. With no project chosen every drawing stays, so
 * drawings of different projects show together. With a project chosen, its own drawings stay, and
 * so does a drawing that is in no project (it is not held back from any). "In no project" keeps
 * only the drawings in none.
 */
export function drawingsForProject<T extends { id: number }>(
  drawings: readonly T[],
  project: Filters['project'],
  groups: GroupIndex = noGroups,
): T[] {
  if (project === null) return [...drawings];
  if (project === 'none') return drawings.filter((d) => !groups.drawingInAProject.has(d.id));
  const mine = groups.drawingMembers.get(project) ?? new Set<number>();
  return drawings.filter((d) => mine.has(d.id) || !groups.drawingInAProject.has(d.id));
}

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
  const matchName = nameMatcher(f.search);
  const area = f.area;
  const from = DATE.test(f.from) ? f.from : '';
  const to = DATE.test(f.to) ? f.to : '';
  return points.filter((p) => {
    if (f.camera !== '' && p.camera !== f.camera) return false;
    if (project !== null && !project.has(p.id)) return false;
    if (f.project === 'none' && groups.inAProject.has(p.id)) return false;
    if (!tags.every((t) => t.has(p.id))) return false;
    if (matchName && !matchName(p.label)) return false;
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
