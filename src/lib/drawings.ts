// Pure helpers for showing CAD drawings on the map and entering control points. No DOM and no
// MapLibre import, so they are tested directly.
import type {
  Control,
  CrsDef,
  CrsSuggestion,
  DrawingFeature,
  DrawingInfo,
  Registration,
} from './api';

export type LineFeature = {
  type: 'Feature';
  properties: { layer: string };
  geometry: { type: 'LineString'; coordinates: [number, number][] };
};
export type AreaFeature = {
  type: 'Feature';
  properties: { layer: string };
  /** The outer ring first, then its holes; each ring repeats its first point at the end. */
  geometry: { type: 'Polygon'; coordinates: [number, number][][] };
};
export type LineCollection = {
  type: 'FeatureCollection';
  features: LineFeature[];
  /** Filled areas, drawn under the lines. Their edges are also in `features`. */
  areas: { type: 'FeatureCollection'; features: AreaFeature[] };
  /** Features left off the map because their points were not usable (not hidden layers). */
  dropped: number;
};

/** Names of the layers the person switched off in one drawing. */
export function hiddenLayers(drawing: Pick<DrawingInfo, 'layers'>): Set<string> {
  return new Set(drawing.layers.filter((l) => !l.visible).map((l) => l.name));
}

/**
 * Longitudes made continuous along a line, so a drawing that crosses the antimeridian is drawn
 * the short way (for example 179.9 then -179.9 becomes 179.9 then 180.1) instead of as a line
 * across the whole map. MapLibre accepts longitudes beyond 180.
 */
export function unwrap(points: [number, number][]): [number, number][] {
  const out: [number, number][] = [];
  let shift = 0;
  for (let i = 0; i < points.length; i++) {
    const [lon, lat] = points[i];
    if (i > 0) {
      const prev = points[i - 1][0];
      if (lon - prev > 180) shift -= 360;
      else if (lon - prev < -180) shift += 360;
    }
    out.push([lon + shift, lat]);
  }
  return out;
}

/**
 * Map lines for a registered drawing's `[lon, lat]` features, minus hidden layers. A closed ring
 * is drawn by repeating its first point. A feature with fewer than two points, or a point that
 * is not a finite place on Earth, is left off and counted in `dropped`, so one bad feature cannot
 * break the layer and the person is told something is missing.
 */
export function toLines(features: DrawingFeature[], hidden: ReadonlySet<string>): LineCollection {
  const out: LineFeature[] = [];
  let dropped = 0;
  for (const f of features) {
    if (hidden.has(f.layer)) continue;
    if (f.points.length < 2 || !f.points.every(isPlace)) {
      dropped += 1;
      continue;
    }
    const pts = unwrap(f.points);
    const coordinates = f.closed ? [...pts, pts[0]] : pts;
    out.push({
      type: 'Feature',
      properties: { layer: f.layer },
      geometry: { type: 'LineString', coordinates },
    });
  }
  return { type: 'FeatureCollection', features: out, areas: toAreas(features, hidden), dropped };
}

/**
 * Filled areas: each `outer` ring with the `hole` rings that follow it. An area with any unusable
 * ring is left out whole, because filling it without a hole would cover what the hole leaves
 * open; that ring's edge is already counted as dropped by `toLines`.
 */
function toAreas(features: DrawingFeature[], hidden: ReadonlySet<string>): LineCollection['areas'] {
  const out: AreaFeature[] = [];
  for (let i = 0; i < features.length; i++) {
    const outer = features[i];
    if (outer.fill !== 'outer') continue;
    const rings = [outer.points];
    while (features[i + 1]?.fill === 'hole') rings.push(features[++i].points);
    if (hidden.has(outer.layer)) continue;
    if (rings.some((r) => r.length < 3 || !r.every(isPlace))) continue;
    // Unwrap all rings as one run, so every ring shifts the same way at the antimeridian.
    const flat = unwrap(rings.flat());
    let at = 0;
    const coordinates = rings.map((r, k) => {
      const ring = flat.slice(at, at + r.length);
      at += r.length;
      // MapLibre takes a ring as a hole only when it winds the other way from its outer ring, so
      // set the GeoJSON order: outer counter-clockwise, holes clockwise.
      if (signedArea(ring) > 0 !== (k === 0)) ring.reverse();
      return [...ring, ring[0]];
    });
    out.push({ type: 'Feature', properties: { layer: outer.layer }, geometry: { type: 'Polygon', coordinates } });
  }
  return { type: 'FeatureCollection', features: out };
}

/** Twice the signed area: positive for a counter-clockwise ring. */
function signedArea(ring: [number, number][]): number {
  let sum = 0;
  for (let i = 0; i < ring.length; i++) {
    const [x0, y0] = ring[i];
    const [x1, y1] = ring[(i + 1) % ring.length];
    sum += x0 * y1 - x1 * y0;
  }
  return sum;
}

function isPlace(p: [number, number]): boolean {
  return (
    Number.isFinite(p[0]) &&
    Number.isFinite(p[1]) &&
    p[0] >= -180 &&
    p[0] <= 180 &&
    p[1] >= -90 &&
    p[1] <= 90
  );
}

/** On the map, by control points or by a known coordinate system. */
export function isPlaced(d: Pick<DrawingInfo, 'registration' | 'knownCrs'>): boolean {
  return d.registration != null || d.knownCrs != null;
}

/** Drawings that should be on the map now: placed and switched on. */
export function plottable(drawings: DrawingInfo[]): DrawingInfo[] {
  return drawings.filter((d) => d.visible && isPlaced(d));
}

/**
 * Whether the map stays mounted for these drawings. A placed drawing that is only switched off
 * still counts, so hiding and showing the last one keeps the same map and its camera.
 */
export function holdsMap(drawings: DrawingInfo[]): boolean {
  return drawings.some(isPlaced);
}

export type ControlText = { x: string; y: string; lon: string; lat: string };
export type ControlResult = { ok: true; control: Control } | { ok: false; reason: string };

function num(text: string): number | null {
  const t = text.trim();
  if (t === '' || !/^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(t)) return null;
  const v = Number(t);
  return Number.isFinite(v) ? v : null;
}

/**
 * One control point from the four text boxes. Decimal degrees only, west and south negative, so
 * a pasted "40.7, -73.9" cannot be silently read the wrong way round: latitude is checked
 * against 90 and a swapped pair is named.
 */
export function parseControl(t: ControlText): ControlResult {
  const x = num(t.x);
  const y = num(t.y);
  if (x === null || y === null) return { ok: false, reason: 'Enter the drawing X and Y as numbers.' };
  const lon = num(t.lon);
  const lat = num(t.lat);
  if (lon === null || lat === null) {
    return { ok: false, reason: 'Enter longitude and latitude in decimal degrees.' };
  }
  if (lat < -90 || lat > 90) {
    return {
      ok: false,
      reason:
        Math.abs(lon) <= 90
          ? 'Latitude must be between -90 and 90. Longitude and latitude may be swapped.'
          : 'Latitude must be between -90 and 90.',
    };
  }
  if (lon < -180 || lon > 180) return { ok: false, reason: 'Longitude must be between -180 and 180.' };
  return { ok: true, control: { drawing: [x, y], lon, lat } };
}

/** How trustworthy a fit looks, in words for the person. Never claims survey accuracy. */
export function fitSummary(fit: { maxM: number; redundant: number }): {
  level: 'unchecked' | 'good' | 'check';
  text: string;
} {
  const m = (v: number) => (v < 10 ? v.toFixed(2) : v.toFixed(1)) + ' m';
  if (fit.redundant === 0) {
    return {
      level: 'unchecked',
      text: 'Two controls always fit exactly. Add a third to check the placement.',
    };
  }
  if (fit.maxM <= 0.5) return { level: 'good', text: `Largest control miss ${m(fit.maxM)}.` };
  return {
    level: 'check',
    text: `Largest control miss ${m(fit.maxM)}. Check the controls and the drawing units.`,
  };
}

export type MapDrawing = {
  id: number;
  /** `placementKey` of the drawing: changes with its geometry or placement, not layers or opacity. */
  key: string;
  /** The drawing's `display` key when these lines were made, so printing can ask for exactly this. */
  display: string;
  opacity: number;
  lines: LineCollection;
};
/**
 * The box around every line of the given drawings, as `[[west, south], [east, north]]`, or null
 * when they hold no points. The map frames on this when no photo has a location.
 */
export function drawingBounds(list: MapDrawing[]): [[number, number], [number, number]] | null {
  let w = Infinity;
  let s = Infinity;
  let e = -Infinity;
  let n = -Infinity;
  for (const d of list) {
    for (const f of d.lines.features) {
      for (const [lon, lat] of f.geometry.coordinates) {
        if (lon < w) w = lon;
        if (lon > e) e = lon;
        if (lat < s) s = lat;
        if (lat > n) n = lat;
      }
    }
  }
  return w === Infinity ? null : [[w, s], [e, n]];
}

/** The box around one drawing on the map, or null when it is not drawn (unplaced, hidden or failed). */
export function drawingFrame(list: MapDrawing[], id: number): [[number, number], [number, number]] | null {
  return drawingBounds(list.filter((d) => d.id === id));
}

/** Ids of the drawings that have something to frame: an empty one (every layer hidden) has no box. */
export function zoomableIds(list: MapDrawing[]): number[] {
  return list.filter((d) => drawingFrame(list, d.id) !== null).map((d) => d.id);
}

export type FrameState = { key: string; hasPhotos: boolean };

/**
 * Whether the camera should move to the drawings: only when no photo is framed (photos win) and
 * either a drawing was added or re-placed, or the last located photo just went away. Layer and
 * opacity changes keep the same key and so leave the camera alone.
 */
export function shouldFrameDrawings(prev: FrameState, now: FrameState): boolean {
  if (now.hasPhotos || now.key === '') return false;
  return now.key !== prev.key || prev.hasPhotos;
}

/**
 * The state to compare the next change against. While nothing is drawn (the only drawing is
 * hidden) the last drawn key is kept, so showing it again is not mistaken for a new drawing and
 * does not move the camera.
 */
export function nextFrameState(prev: FrameState, now: FrameState): FrameState {
  return now.key === '' ? { key: prev.key, hasPhotos: now.hasPhotos } : now;
}

/** One key for a set of map drawings. */
export const drawingsKey = (list: MapDrawing[]): string => list.map((d) => d.key).join('|');

/** Fetched `[lon, lat]` geometry by placement, so toggling a layer never refetches. */
export type GeometryCache = ReadonlyMap<string, DrawingFeature[]>;

/**
 * Changes whenever a drawing's geometry or placement could have changed. `revision` is the
 * stored content hash and reader version, so a refresh that keeps the same size and feature
 * count still gets a new key.
 */
export function placementKey(d: DrawingInfo): string {
  return `${d.id}:${d.revision}:${JSON.stringify(d.registration)}:${JSON.stringify(d.knownCrs)}`;
}

export type MapResult = {
  drawings: MapDrawing[];
  /** Drawings whose geometry could not be loaded. */
  failed: number[];
  /** Why each failed drawing could not load, by drawing id. */
  reasons: Record<number, string>;
  /** Features left off the map because their points were unusable, over all drawings. */
  dropped: number;
  /** The cache to use next time. The caller keeps it only if this result is still the newest. */
  cache: GeometryCache;
};

/**
 * Map data for every plottable drawing. One drawing that fails to load is reported in `failed`
 * and left off the map; the others still draw. This does not change `cache`: it returns the
 * cache for the next call, containing only entries for drawings still on the map, so an answer
 * that arrives too late to be used cannot leave anything behind.
 */
/**
 * The loaded map layers that belong to the given drawings. Used right away when the project
 * filter changes, so a drawing the filter now excludes leaves the map and any print at once,
 * before the reload that follows has finished.
 */
export function layersForDrawings(layers: MapDrawing[], allowed: readonly { id: number }[]): MapDrawing[] {
  const ids = new Set(allowed.map((d) => d.id));
  return layers.filter((l) => ids.has(l.id));
}

/**
 * The most the map draws at once, over all drawings together. One drawing may be nearly this big
 * by itself (the backend limit is 250,000 lines and 1,500,000 points each); this keeps many
 * drawings from adding up to more than the screen can hold.
 */
export const MAP_TOTAL_LINES = 500_000;
export const MAP_TOTAL_POINTS = 3_000_000;

const pointsIn = (lines: LineCollection) =>
  lines.features.reduce((n, f) => n + f.geometry.coordinates.length, 0) +
  lines.areas.features.reduce((n, a) => n + a.geometry.coordinates.reduce((m, r) => m + r.length, 0), 0);

export const TOO_MUCH_TOGETHER =
  'Too much is drawn on the map together, so this drawing was left off. Switch off another drawing or some layers to show it.';

export async function mapDrawings(
  list: DrawingInfo[],
  fetchGeometry: (id: number) => Promise<DrawingFeature[]>,
  cache: GeometryCache,
): Promise<MapResult> {
  const next = new Map<string, DrawingFeature[]>();
  const drawings: MapDrawing[] = [];
  const failed: number[] = [];
  const reasons: Record<number, string> = {};
  let dropped = 0;
  let drawnLines = 0;
  let drawnPoints = 0;
  for (const d of plottable(list)) {
    const key = placementKey(d);
    let features = cache.get(key);
    if (!features) {
      try {
        features = await fetchGeometry(d.id);
      } catch (e) {
        failed.push(d.id);
        reasons[d.id] = `${e}`;
        continue;
      }
    }
    next.set(key, features);
    const lines = toLines(features, hiddenLayers(d));
    // Drawings are taken in list order; one that would push the total over the limit is left off
    // and reported, so many large drawings cannot add up to a map that cannot be drawn.
    const size = pointsIn(lines);
    if (drawnLines + lines.features.length > MAP_TOTAL_LINES || drawnPoints + size > MAP_TOTAL_POINTS) {
      failed.push(d.id);
      reasons[d.id] = TOO_MUCH_TOGETHER;
      next.delete(key);
      continue;
    }
    drawnLines += lines.features.length;
    drawnPoints += size;
    dropped += lines.dropped;
    drawings.push({ id: d.id, key, display: d.display, opacity: d.opacity, lines });
  }
  return { drawings, failed, reasons, dropped, cache: next };
}

const UNIT_NAMES: Record<string, string> = {
  unitless: 'no unit declared',
  inches: 'inches',
  feet: 'international feet',
  us_survey_feet: 'US survey feet',
  miles: 'miles',
  millimeters: 'millimetres',
  centimeters: 'centimetres',
  meters: 'metres',
  kilometers: 'kilometres',
  yards: 'yards',
  other: 'an unsupported unit',
};
const METRES_PER_UNIT: Record<string, number> = {
  inches: 0.0254,
  feet: 0.3048,
  us_survey_feet: 1200 / 3937,
  miles: 1609.344,
  millimeters: 0.001,
  centimeters: 0.01,
  meters: 1,
  kilometers: 1000,
  yards: 0.9144,
};

export function unitName(units: string): string {
  return UNIT_NAMES[units] ?? 'an unknown unit';
}

/** A plain sentence for something the reader left out, so no gap in a drawing is silent. */
export function warningText(w: { code: string; subject: string; count: number }): string {
  const n = w.count;
  const things = (one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  switch (w.code) {
    case 'unsupported':
      return `${things('item', 'items')} of type ${w.subject} not drawn.`;
    case 'paper_space':
      return `${things('item', 'items')} on a layout sheet skipped.`;
    case 'tilted_plane':
      return `${things('item', 'items')} drawn on a tilted plane skipped.`;
    case 'bad_block_reference':
      return `${things('block reference', 'block references')} could not be followed.`;
    case 'malformed':
      // The subject names what was skipped, such as `HATCH with an unclear boundary`.
      return `${things('damaged item', 'damaged items')} skipped${w.subject ? ` (${w.subject})` : ''}.`;
    case 'discontinuous':
      return `${things('gap', 'gaps')} between segments of one ${w.subject}; the pieces are drawn separately, not joined.`;
    case 'truncated':
      return 'The drawing is over the size limit, so only part of it was read and it is incomplete. Remove unneeded layers from the file and import it again.';
    default:
      return `${things('item', 'items')} skipped.`;
  }
}

/**
 * A note when the fitted scale disagrees with the unit the drawing declares by more than 2%,
 * the usual sign of feet read as metres or a wrong control. Empty when it agrees or no unit is
 * declared.
 */
export function scaleNote(units: string, scale: number): string | null {
  const expected = METRES_PER_UNIT[units];
  if (!expected || !Number.isFinite(scale) || scale <= 0) return null;
  const ratio = scale / expected;
  if (Math.abs(ratio - 1) <= 0.02) return null;
  return `The drawing is read as ${unitName(units)}, but the controls imply ${scale.toPrecision(4)} m per unit (${ratio.toPrecision(3)} times that). Check the units and the controls.`;
}

/** The control text as it stands, ignoring blank rows and stray spaces, for telling edits apart. */
export function controlsSnapshot(rows: ControlText[]): string {
  return JSON.stringify(
    rows
      .map((r) => [r.x.trim(), r.y.trim(), r.lon.trim(), r.lat.trim()])
      .filter((r) => r.some((v) => v !== '')),
  );
}

/** A fit computed from one exact snapshot of the control text. */
export type LocalFit = {
  snapshot: string;
  /** The drawing revision the fit was computed against. */
  revision: string;
  fit: Registration;
  saved: boolean;
};

export type ShownPlacement = {
  fit: Registration | null;
  /** What the person is looking at, so a preview is never mistaken for a saved placement. */
  label: 'Preview' | 'Saved placement' | null;
  /** The text was edited after the last check, so that check says nothing about it. */
  edited: boolean;
  /** The drawing was reloaded with different content after the last check. */
  reloaded: boolean;
};

/**
 * Which fit to show next to the control boxes. A check or save counts only while the text still
 * matches what it was computed from AND the drawing is still the revision it was computed
 * against; a save also needs the stored placement to exist, since that is what decides whether
 * a drawing is placed. Otherwise the old result is hidden, the stored placement (if any) stays
 * visible labelled as saved, and the person is told what happened.
 */
export function shownPlacement(
  local: LocalFit | null,
  rows: ControlText[],
  stored: Registration | null,
  revision: string,
): ShownPlacement {
  const sameRevision = local !== null && local.revision === revision;
  const sameText = local !== null && local.snapshot === controlsSnapshot(rows);
  if (local && sameRevision && sameText && (!local.saved || stored !== null)) {
    return {
      fit: local.fit,
      label: local.saved ? 'Saved placement' : 'Preview',
      edited: false,
      reloaded: false,
    };
  }
  return {
    fit: stored,
    label: stored ? 'Saved placement' : null,
    edited: local !== null && sameRevision && !sameText,
    reloaded: local !== null && !sameRevision,
  };
}

/** The file was reloaded with different content: the controls remain, but must be confirmed. */
export function needsConfirmation(d: Pick<DrawingInfo, 'controls' | 'registration' | 'knownCrs'>): boolean {
  return d.controls.length > 0 && !isPlaced(d);
}

export type RegionText = { west: string; south: string; east: string; north: string };
export type RegionResult =
  | { ok: true; region: [number, number, number, number] }
  | { ok: false; reason: string };

/** Longest side of a confirmation region, in degrees. A disambiguation aid: it keeps a box from matching the same numbers in far-apart zones, but a box on a zone boundary can still match two. */
export const MAX_REGION_DEG = 2;

/** A region box from four text boxes, with the same limits the app enforces when it saves. */
export function parseRegion(t: RegionText): RegionResult {
  const [west, south, east, north] = [t.west, t.south, t.east, t.north].map(num);
  if (west === null || south === null || east === null || north === null) {
    return { ok: false, reason: 'Enter west, south, east and north as decimal degrees.' };
  }
  if (south < -90 || north > 90 || west < -180 || east > 180) {
    return { ok: false, reason: 'Longitude runs from -180 to 180 and latitude from -90 to 90.' };
  }
  if (west >= east || south >= north) {
    return { ok: false, reason: 'West must be less than east and south less than north.' };
  }
  if (east - west > MAX_REGION_DEG || north - south > MAX_REGION_DEG) {
    return { ok: false, reason: `Use a box no more than ${MAX_REGION_DEG} degrees on each side.` };
  }
  return { ok: true, region: [west, south, east, north] };
}

/** Systems matching what was typed, by code or name. Empty text matches all. */
export function filterCrs(list: CrsDef[], query: string): CrsDef[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return list.filter((c) => {
    const hay = `${c.code} ${c.name}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

export type CrsGroup = { label: string; items: CrsDef[] };

/**
 * The list split into the groups a person looks in. US systems on NAD83 (the State Plane zones that
 * US civil drawings usually use, and also national or statewide grids such as Conus Albers; the
 * catalog has no flag that separates them, so the group does not claim to be State Plane only) come first, then UTM zones, then everything else; each group
 * is sorted by name so "Washington North" sits with its feet and metre versions.
 */
export function groupCrs(list: CrsDef[]): CrsGroup[] {
  const us: CrsDef[] = [];
  const utm: CrsDef[] = [];
  const other: CrsDef[] = [];
  for (const c of list) {
    const [w, s, e, n] = c.area;
    if (/\bUTM zone\b/i.test(c.name)) utm.push(c);
    else if (/^NAD83/i.test(c.name) && w >= -180 && e <= -65 && s >= 17 && n <= 72) us.push(c);
    else other.push(c);
  }
  const byName = (a: CrsDef, b: CrsDef) => a.name.localeCompare(b.name, 'en', { numeric: true });
  return [
    { label: 'US systems (NAD83)', items: us.sort(byName) },
    { label: 'UTM zones', items: utm.sort(byName) },
    { label: 'Other systems', items: other.sort(byName) },
  ].filter((g) => g.items.length > 0);
}

/** "NAD83(HARN) / Florida East (US survey feet)" is "NAD83(HARN)". */
export function datumLabel(name: string): string {
  const i = name.indexOf(' / ');
  return i > 0 ? name.slice(0, i) : name;
}

/** What follows the datum, such as "Florida East (US survey feet)". */
function zoneName(name: string): string {
  const i = name.indexOf(' / ');
  return i > 0 ? name.slice(i + 3) : name;
}

/**
 * The choices for one suggestion, the suggested code first. When the names differ only by datum the
 * label is the datum; when the grid is shared by differently named systems (New York East and New
 * Jersey in US survey feet) every choice shows its full name and EPSG code, because the code that is
 * saved must be the one on the person's survey.
 */
export function datumChoices(s: Pick<CrsSuggestion, 'code' | 'name' | 'also'>): { code: string; label: string }[] {
  const all = [{ code: s.code, name: s.name }, ...s.also];
  const same = all.every((c) => zoneName(c.name) === zoneName(all[0].name));
  return all.map((c) => ({ code: c.code, label: same ? datumLabel(c.name) : `${c.name} (${c.code})` }));
}

/** Short label for how well a suggestion fits the photos. */
export function fitText(s: Pick<CrsSuggestion, 'close'>): string {
  return s.close ? 'Close fit' : 'Possible fit';
}

/** True when the drawing's unit is known, which a known system needs to convert its numbers. */
export function unitsKnown(units: string): boolean {
  return units !== 'unitless' && units !== 'other';
}

/** Words for the person about how a placement was confirmed. */
export function confirmationText(c: { confirmation: { kind: string }; maxErrorM: number | null }): string {
  if (c.confirmation.kind === 'region') return 'Checked against the region you gave.';
  const m = c.maxErrorM ?? 0;
  return `Checked against places you know; the largest miss is ${m < 10 ? m.toFixed(2) : m.toFixed(1)} m.`;
}

/** Words for a coordinate system a file names, or null when it names none. */
export function crsHintText(h: { name: string | null; epsg: number | null } | null | undefined): string | null {
  if (!h) return null;
  const name = h.name?.trim() || null;
  const code = h.epsg ? `EPSG:${h.epsg}` : null;
  if (name && code) return `${name} (${code})`;
  return name ?? code;
}

/** The text of a region box with stray spaces ignored, so a suggestion can be tied to it exactly. */
export function regionKey(t: RegionText): string {
  return JSON.stringify([t.west, t.south, t.east, t.north].map((v) => v.trim()));
}

/** Suggested systems for exactly one region. */
export type Suggestion = { key: string; list: CrsDef[] };

/**
 * The systems to offer. A suggestion applies only in region mode and only to the region it was
 * made for; any other time the whole catalog is offered, so valid choices are never hidden.
 */
export function offeredSystems(
  catalog: CrsDef[],
  suggestion: Suggestion | null,
  how: 'region' | 'controls',
  key: string,
): CrsDef[] {
  return suggestion && how === 'region' && suggestion.key === key ? suggestion.list : catalog;
}

export type SuggestionContext = { key: string; how: 'region' | 'controls' };

/**
 * What to do with a suggestion answer that arrives later. It is used only if the person is still
 * in region mode on the same region it was asked for; otherwise it is dropped and neither the
 * suggestion nor the chosen system changes. Otherwise returns the new suggestion and the chosen
 * system, which is cleared when it is not among the suggestions.
 */
export function settleSuggestion(
  asked: SuggestionContext,
  now: SuggestionContext,
  list: CrsDef[],
  chosen: string,
): { suggestion: Suggestion; chosen: string } | null {
  if (asked.how !== now.how || now.how !== 'region' || asked.key !== now.key) return null;
  return {
    suggestion: { key: asked.key, list },
    chosen: list.some((c) => c.code === chosen) ? chosen : '',
  };
}

/**
 * One placement write at a time per drawing, kept outside any screen so it survives leaving the
 * Drawings screen and coming back. `busy` lists the drawings with a write in flight.
 */
export function createPlacementGuards(onchange: (busy: number[]) => void = () => {}) {
  const running = new Set<number>();
  const report = () => onchange([...running]);
  return {
    isBusy: (id: number) => running.has(id),
    async run<T>(id: number, fn: () => Promise<T>): Promise<T> {
      if (running.has(id)) throw 'Another placement change is still running. Wait for it to finish.';
      running.add(id);
      report();
      try {
        return await fn();
      } finally {
        running.delete(id);
        report();
      }
    },
  };
}

/**
 * Tracks the newest of several overlapping requests so only it may apply its answer, and reports
 * whether one is in flight. `invalidate` abandons the current request and clears the in-flight
 * state at once, so the abandoned request's late finish cannot leave a control disabled.
 */
export function createLatestRun(onworking: (working: boolean) => void = () => {}) {
  let current = 0;
  let active = false;
  const set = (v: boolean) => {
    if (active !== v) {
      active = v;
      onworking(v);
    }
  };
  return {
    begin(): number {
      current += 1;
      set(true);
      return current;
    },
    isCurrent: (token: number) => token === current,
    /** Ends a request; has no effect if a newer one started or it was invalidated. */
    end(token: number) {
      if (token === current) set(false);
    },
    invalidate() {
      current += 1;
      set(false);
    },
  };
}
