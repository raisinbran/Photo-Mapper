import type { AreaInput, Extent, Margin, Paper, PrintArea, PrintRequest, PrintSet, PublishRequest } from './api';
import { DEFAULT_MARGIN, landscapeFor } from './printJob';
import { mapWindow } from './publishView';

/** The fixed scales the app offers, as 1:denominator, with the label the sheets print. */
export const SCALES: { value: number; label: string }[] = [
  { value: 240, label: '1" = 20\' (1:240)' },
  { value: 480, label: '1" = 40\' (1:480)' },
  { value: 600, label: '1" = 50\' (1:600)' },
  { value: 1200, label: '1" = 100\' (1:1,200)' },
  { value: 500, label: '1:500' },
  { value: 1000, label: '1:1,000' },
];

export function scaleLabel(scale: number | null): string {
  if (scale === null) return 'Fit to page';
  return SCALES.find((s) => s.value === scale)?.label ?? `1:${scale}`;
}

/** Most areas the app publishes at once, and most a set holds (the library's own limits). */
export const MAX_SHEETS = 50;
export const MAX_AREAS = 100;
/** The longest name the library takes, in characters. */
export const NAME_MAX = 128;
/** A hair inside the map's latitude limit, so a box at the edge is never refused for rounding. */
const LAT_LIMIT = 85.0511;
/** A box drawn smaller than this on screen, either way, is taken as a click, not an area. */
export const MIN_DRAW_PX = 8;

/** The page settings a new area starts with: those of the area last chosen, or Letter landscape fit. */
export type PageSettings = Pick<AreaInput, 'paper' | 'landscape' | 'margin' | 'scale'>;
export const DEFAULT_PAGE: PageSettings = { paper: 'letter', landscape: true, margin: DEFAULT_MARGIN, scale: null };

export function pageOf(a: PageSettings): PageSettings {
  return { paper: a.paper, landscape: a.landscape, margin: a.margin, scale: a.scale };
}

/**
 * The page a new area starts with: the paper and scale of the area last chosen and, for an area
 * fitted to its page, the orientation of its own shape, so its map fills the most paper. A
 * fixed-scale area's box is made in its page's shape, so it keeps the orientation chosen last.
 * Either way the person can change it on the area, and that choice stays.
 */
export function newAreaPage(next: PageSettings, extent: Extent): PageSettings {
  return { ...next, landscape: next.scale === null ? landscapeFor(extent) : next.landscape };
}

/** "Area 1", or the next number no area of the set uses (letter case ignored, as the library does). */
export function newAreaName(areas: { name: string }[]): string {
  const used = new Set(areas.map((a) => a.name.trim().toLowerCase()));
  for (let n = areas.length + 1; ; n++) {
    const name = `Area ${n}`;
    if (!used.has(name.toLowerCase())) return name;
  }
}

/** "Sheet set 1", or the next number no set uses. */
export function newSetName(sets: { name: string }[]): string {
  const used = new Set(sets.map((s) => s.name.trim().toLowerCase()));
  for (let n = sets.length + 1; ; n++) {
    const name = `Sheet set ${n}`;
    if (!used.has(name.toLowerCase())) return name;
  }
}

/** Which sheet sets the picker lists: all, those in no project, or one project's. */
export type SetScope = 'all' | 'none' | number;

/** A scope as a form value and back. */
export const scopeValue = (scope: SetScope): string => String(scope);
export function scopeFrom(value: string): SetScope {
  return value === 'all' || value === 'none' ? value : Number(value);
}

/** The scope the picker starts in: the project the photo filter is on, else every set. */
export function startScope(project: number | 'none' | null): SetScope {
  return project === null ? 'all' : project;
}

/**
 * The sets the picker lists: those in the scope whose name has the search text in it (letter case
 * ignored), and always the chosen one, so the picker never shows a set it is not on.
 */
export function visibleSets<T extends { id: number; name: string; project: number | null }>(
  sets: T[],
  scope: SetScope,
  query: string,
  chosen: number | null,
): T[] {
  const q = query.trim().toLowerCase();
  return sets.filter(
    (s) =>
      s.id === chosen ||
      ((scope === 'all' || (scope === 'none' ? s.project === null : s.project === scope)) &&
        (q === '' || s.name.toLowerCase().includes(q))),
  );
}

/** The project a new set goes in: the one the picker is on, else the one the filter is on, else none. */
export function newSetProject(scope: SetScope, filterProject: number | 'none' | null): number | null {
  if (typeof scope === 'number') return scope;
  return scope === 'all' && typeof filterProject === 'number' ? filterProject : null;
}

/** The area's settings with some changed, ready to send back. */
export function withChanges(a: PrintArea, changes: Partial<AreaInput>): AreaInput {
  return {
    name: a.name,
    extent: a.extent,
    paper: a.paper,
    landscape: a.landscape,
    margin: a.margin,
    scale: a.scale,
    bearing: a.bearing,
    included: a.included,
    ...changes,
  };
}

/** The ids in a new order, with the one at `index` moved by `delta` places; null at an end. */
export function moved(ids: number[], index: number, delta: number): number[] | null {
  const to = index + delta;
  if (index < 0 || index >= ids.length || to < 0 || to >= ids.length) return null;
  const out = ids.slice();
  const [id] = out.splice(index, 1);
  out.splice(to, 0, id);
  return out;
}

export type Rect = { x: number; y: number; w: number; h: number };
export type Pt = { x: number; y: number };

/** The box between two points, whichever way it was dragged. */
export function boxBetween(a: Pt, b: Pt): Rect {
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) };
}

export type Handle = 'nw' | 'ne' | 'sw' | 'se' | 'n' | 's' | 'e' | 'w';

/** Width over height of the map window on this page: the shape every area for it is given. */
export function shapeOf(p: PageSettings): number {
  const map = mapWindow(p.paper, p.landscape, p.margin);
  return map.width / map.height;
}

/** The box of shape `ratio` that a drag from `a` to `b` makes: `a` is one corner. */
export function shapedBox(a: Pt, b: Pt, ratio: number): Rect {
  const w = Math.max(Math.abs(b.x - a.x), Math.abs(b.y - a.y) * ratio);
  const h = w / ratio;
  return { x: b.x < a.x ? a.x - w : a.x, y: b.y < a.y ? a.y - h : a.y, w, h };
}

/** The largest box of shape `ratio` in the middle of `r`, so nothing outside `r` is taken in. */
export function inside(r: Rect, ratio: number): Rect {
  const w = Math.min(r.w, r.h * ratio);
  const h = w / ratio;
  return { x: r.x + (r.w - w) / 2, y: r.y + (r.h - h) / 2, w, h };
}

const mercY = (lat: number) => Math.asinh(Math.tan((lat * Math.PI) / 180));
const latOf = (y: number) => (Math.atan(Math.sinh(y)) * 180) / Math.PI;

/** The box of shape `ratio` on the map with the same middle as `e`: the largest inside it, or one of its ground area. */
export function shapedExtent(e: Extent, ratio: number, keep: 'inside' | 'area'): Extent {
  const w = ((e.east - e.west) * Math.PI) / 180;
  const [lo, hi] = [mercY(e.south), mercY(e.north)];
  const h = hi - lo;
  if (Math.abs(w / h / ratio - 1) < 5e-4) return e;
  const width = keep === 'inside' ? Math.min(w, h * ratio) : Math.sqrt(w * h * ratio);
  const height = width / ratio;
  const limit = mercY(LAT_LIMIT);
  const middle = Math.max(-limit + height / 2, Math.min(limit - height / 2, (lo + hi) / 2));
  const lon = (e.west + e.east) / 2;
  const half = Math.min(180, (width * 90) / Math.PI);
  return {
    west: lon - half,
    east: lon + half,
    south: Math.max(-LAT_LIMIT, latOf(middle - height / 2)),
    north: Math.min(LAT_LIMIT, latOf(middle + height / 2)),
  };
}

/** Ground metres a mercator radian covers at a latitude, as the composer's scale bar measures it. */
function metresPerRadian(lat: number): number {
  const phi = (lat * Math.PI) / 180;
  return (6_378_137 / Math.sqrt(1 - 0.006_694_379_990_14 * Math.sin(phi) ** 2)) * Math.cos(phi);
}

/** Metres of paper in a point. */
const PT_M = 0.0254 / 72;

/** The `n` of the 1:n scale an area prints at on its page, true at its middle. */
export function scaleOf(e: Extent, p: PageSettings): number {
  const map = mapWindow(p.paper, p.landscape, p.margin);
  const [lo, hi] = [mercY(e.south), mercY(e.north)];
  const perPt = Math.max((((e.east - e.west) * Math.PI) / 180) / map.width, (hi - lo) / map.height);
  return (perPt * metresPerRadian(latOf((lo + hi) / 2))) / PT_M;
}

/** The area of its page's shape at 1:n, around the middle of `e`. */
export function atScale(e: Extent, p: PageSettings, n: number): Extent {
  const map = mapWindow(p.paper, p.landscape, p.margin);
  const middle = (mercY(e.south) + mercY(e.north)) / 2;
  const perPt = (n * PT_M) / metresPerRadian(latOf(middle));
  const [width, height] = [map.width * perPt, map.height * perPt];
  const lon = (e.west + e.east) / 2;
  const half = (width * 90) / Math.PI;
  return { west: lon - half, east: lon + half, south: latOf(middle - height / 2), north: latOf(middle + height / 2) };
}

/**
 * The box with a corner or an edge dragged by (dx, dy), never smaller than `min` either way. A
 * `ratio` holds its shape, as a photo editor's crop box does: the opposite corner stays put, or
 * the opposite edge with the box centred on the other way.
 */
export function resized(r: Rect, handle: Handle, dx: number, dy: number, min = MIN_DRAW_PX, ratio?: number): Rect {
  let left = r.x;
  let top = r.y;
  let right = r.x + r.w;
  let bottom = r.y + r.h;
  if (handle.includes('w')) left = Math.min(left + dx, right - min);
  if (handle.includes('e')) right = Math.max(right + dx, left + min);
  if (handle.includes('n')) top = Math.min(top + dy, bottom - min);
  if (handle.includes('s')) bottom = Math.max(bottom + dy, top + min);
  if (ratio) {
    const corner = handle.length === 2;
    // On a corner the way the pointer went further sets the size; an edge sets its own.
    const byWidth = corner ? Math.abs(dx) >= Math.abs(dy) * ratio : handle === 'e' || handle === 'w';
    const w = byWidth ? right - left : (bottom - top) * ratio;
    const h = w / ratio;
    if (!corner && !byWidth) left = r.x + (r.w - w) / 2;
    else if (handle.includes('w')) left = right - w;
    if (!corner && byWidth) top = r.y + (r.h - h) / 2;
    else if (handle.includes('n')) top = bottom - h;
    right = left + w;
    bottom = top + h;
  }
  return { x: left, y: top, w: right - left, h: bottom - top };
}

/** Degrees brought within (-180, 180]. */
export function halfTurn(deg: number): number {
  return deg - 360 * Math.ceil((deg - 180) / 360);
}

/**
 * `resized` for a box turned clockwise by `bearing` about its middle: the drag is read along the
 * box's own sides, and the opposite corner stays where it is on screen.
 */
export function resizedTurned(r: Rect, handle: Handle, dx: number, dy: number, bearing: number, min = MIN_DRAW_PX, ratio?: number): Rect {
  const a = (bearing * Math.PI) / 180;
  const [sin, cos] = [Math.sin(a), Math.cos(a)];
  const own = resized(r, handle, dx * cos + dy * sin, dy * cos - dx * sin, min, ratio);
  // How far the middle moved along the box's sides, turned back onto the screen.
  const mx = own.x + own.w / 2 - (r.x + r.w / 2);
  const my = own.y + own.h / 2 - (r.y + r.h / 2);
  const x = r.x + r.w / 2 + mx * cos - my * sin;
  const y = r.y + r.h / 2 + mx * sin + my * cos;
  return { x: x - own.w / 2, y: y - own.h / 2, w: own.w, h: own.h };
}

export function shifted(r: Rect, dx: number, dy: number): Rect {
  return { ...r, x: r.x + dx, y: r.y + dy };
}

/** What the overlay needs from the map: positions on screen and back, in north-up flat views. */
export type Projector = {
  project: (lon: number, lat: number) => Pt;
  unproject: (x: number, y: number) => { lon: number; lat: number };
  /** The longitude at the centre of the view, to pick the copy of the world the person sees. */
  centerLon: () => number;
};

/** The map as the print areas overlay uses it. */
export type AreaHost = Projector & {
  /** Whether the camera is moving now; no frame can be grabbed then. */
  moving: () => boolean;
  /** Whether the view is north-up and flat; frames are only drawn and edited then. */
  level: () => boolean;
  /** Turns the view north-up and flat. */
  makeLevel: () => void;
  /** Calls `cb` on every change of the view or the map's size; returns how to stop. */
  onview: (cb: () => void) => () => void;
};

/**
 * Where the area shows on screen: the copy of it (by whole turns) nearest the view's centre, so a
 * box across the date line, or one seen on another copy of the world, sits where the person looks.
 */
export function rectOf(e: Extent, map: Projector): Rect {
  const mid = (e.west + e.east) / 2;
  const shift = 360 * Math.round((map.centerLon() - mid) / 360);
  const a = map.project(e.west + shift, e.north);
  const b = map.project(e.east + shift, e.south);
  return boxBetween(a, b);
}

/**
 * The box on the ground under a box on screen. The library moves west into [-180, 180) itself;
 * this keeps the box inside the map's latitude limit and at most once around the world.
 */
export function extentOf(r: Rect, map: Projector): Extent {
  const nw = map.unproject(r.x, r.y);
  const se = map.unproject(r.x + r.w, r.y + r.h);
  const clamp = (lat: number) => Math.max(-LAT_LIMIT, Math.min(LAT_LIMIT, lat));
  const west = nw.lon;
  // A map that wraps longitudes can give the east edge a whole turn lower than the west.
  let east = se.lon;
  while (east < west) east += 360;
  east = Math.min(east, west + 360);
  return { west, south: clamp(se.lat), east, north: clamp(nw.lat) };
}

/** The set's areas that print, in sheet order. */
export function includedAreas(set: PrintSet): PrintArea[] {
  return set.areas.filter((a) => a.included);
}

/** Why the set can't be published now, or null when it can. */
export function publishBlocked(set: PrintSet | null): string | null {
  if (!set) return 'Choose or make a sheet set first.';
  const n = includedAreas(set).length;
  if (n === 0) return 'Include at least one area to publish the set.';
  if (n > MAX_SHEETS) return `A set can publish at most ${MAX_SHEETS} areas at once. Leave some out.`;
  return null;
}

/** What to publish: the set's included areas at the revisions shown, and what the map draws. */
export function buildPublishRequest(
  set: PrintSet,
  title: string,
  keyPage: { paper: Paper; landscape: boolean; margin: Margin } | null,
  photos: PrintRequest['photos'],
  drawings: PrintRequest['drawings'],
  imagery: PublishRequest['imagery'] = null,
  items?: PublishRequest['items'],
): PublishRequest {
  return {
    setId: set.id,
    title: title.trim(),
    keyPage,
    areas: includedAreas(set).map((a) => ({ id: a.id, revision: a.revision })),
    photos,
    drawings,
    imagery,
    ...(items && { items }),
  };
}

/** What page `index` (from 0) of a published file is, in a few words. */
export function pageName(index: number, areas: PrintArea[], key: boolean): string {
  if (key && index === 0) return 'Key page';
  const sheet = index - (key ? 1 : 0);
  const a = areas[sheet];
  return a ? `Sheet ${sheet + 1}: ${a.name}` : `Page ${index + 1}`;
}
