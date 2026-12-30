// Where the photo pins go. A pin is a picture at a photo's position; photos whose pins would be
// mostly hidden share one. Worked out in map pixels, so it does not change while the map is panned.

import type { Located } from './geo';
import { nearestCopy } from './thumbMarkers';

export type Pin = {
  /** The photo pictured, and whose position the pin marks. */
  id: number;
  lon: number;
  lat: number;
  /** Every photo the pin stands for, the pictured one first. */
  members: Located[];
  /** Stacking order: a pin lower on screen is in front, so no pointer is drawn over another pin. */
  front: number;
};

export type PinView = {
  zoom: number;
  /** Degrees the map is turned; pins stay upright, so overlap is measured on screen axes. */
  bearing: number;
  /** A pin's width and height on screen, in px. */
  size: number;
};

/** No pin is more than this share hidden by the pins above it. */
export const PIN_MAX_HIDDEN = 0.5;
const MAX_LAT = 85.051129;

/** The selected photo first, then newest first, so the same photos lead at every zoom. */
export function pinOrder(points: Located[], selectedId: number | null): Located[] {
  return [...points].sort((a, b) => {
    if (a.id === selectedId) return -1;
    if (b.id === selectedId) return 1;
    return (b.taken ?? '').localeCompare(a.taken ?? '') || a.id - b.id;
  });
}

/** A position in the pixels of a world `world` px wide (Web Mercator). */
export function worldPx(lon: number, lat: number, world: number): [number, number] {
  const wrapped = ((((lon + 180) % 360) + 360) % 360) / 360;
  const phi = (Math.max(-MAX_LAT, Math.min(MAX_LAT, lat)) * Math.PI) / 180;
  return [wrapped * world, ((1 - Math.log(Math.tan(Math.PI / 4 + phi / 2)) / Math.PI) / 2) * world];
}

type Placed = { pin: Pin; x: number; y: number; hidden: number };

/**
 * Takes the photos in order. Each gets its own pin, unless that would leave it, or a pin it lies in
 * front of, more than half hidden; then it joins the pin it overlaps most. So every pin shows at
 * least half of its picture, and photos at one spot share a pin.
 */
export function layoutPins(ordered: Located[], view: PinView): Pin[] {
  const world = 512 * 2 ** view.zoom;
  const { size } = view;
  const rad = (view.bearing * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  // Squares that overlap on turned axes are within size·√2 on the map's.
  const columns = Math.max(1, Math.floor(world / (size * Math.SQRT2)));
  const cell = world / columns;
  const grid = new Map<string, Placed[]>();
  const placed: Placed[] = [];
  for (const p of ordered) {
    const [x, y] = worldPx(p.lon, p.lat, world);
    const col = Math.floor(x / cell) % columns;
    const row = Math.floor(y / cell);
    let hidden = 0;
    let most = 0;
    let host: Pin | null = null;
    let buries = false;
    /** The pins this one would lie in front of, and the share of each it would hide. */
    const covered: [Placed, number][] = [];
    const columnsNear = new Set([-1, 0, 1].map((d) => (col + d + columns) % columns));
    for (const c of columnsNear) {
      for (let r = row - 1; r <= row + 1; r++) {
        for (const other of grid.get(`${c},${r}`) ?? []) {
          let dx = x - other.x;
          // The nearer way round the world.
          dx -= world * Math.round(dx / world);
          const dy = y - other.y;
          const across = Math.abs(dx * cos + dy * sin);
          const lower = dy * cos - dx * sin;
          const share = (Math.max(0, size - across) * Math.max(0, size - Math.abs(lower))) / (size * size);
          if (share === 0) continue;
          if (share > most) {
            most = share;
            host = other.pin;
          }
          // Level pins keep the earlier one in front.
          if (lower > 0) {
            covered.push([other, share]);
            if (other.hidden + share > PIN_MAX_HIDDEN) buries = true;
          } else hidden += share;
        }
      }
    }
    if (host && (buries || hidden > PIN_MAX_HIDDEN)) {
      host.members.push(p);
      continue;
    }
    for (const [other, share] of covered) other.hidden += share;
    const entry: Placed = { pin: { id: p.id, lon: p.lon, lat: p.lat, members: [p], front: 0 }, x, y, hidden };
    placed.push(entry);
    const key = `${col},${row}`;
    const bucket = grid.get(key);
    if (bucket) bucket.push(entry);
    else grid.set(key, [entry]);
  }
  const pins = placed.map((e) => e.pin);
  stackPins(pins, view, 0);
  return pins;
}

/**
 * Numbers the pins back to front by height on screen; level pins, the earlier one last. The map
 * draws each pin on the copy of the world nearest `centreLon`, so the height is that copy's: on a
 * turned map another copy of a pin across the 180° meridian is higher or lower.
 */
export function stackPins(pins: Pin[], view: PinView, centreLon: number): void {
  const world = 512 * 2 ** view.zoom;
  const rad = (view.bearing * Math.PI) / 180;
  pins
    .map((pin, i) => {
      const x = (nearestCopy(pin.lon, centreLon) / 360) * world;
      const y = worldPx(pin.lon, pin.lat, world)[1];
      return { pin, i, height: y * Math.cos(rad) - x * Math.sin(rad) };
    })
    .sort((a, b) => a.height - b.height || b.i - a.i)
    .forEach(({ pin }, z) => (pin.front = z + 1));
}

/** Pins as laid out for a view, and the centre their stacking was last worked out for. */
export type Layout = { pins: Pin[]; view: PinView; centreLon: number };

/** Lays the pins out for a view. */
export function newLayout(ordered: Located[], view: PinView): Layout {
  return { pins: layoutPins(ordered, view), view, centreLon: 0 };
}

/**
 * Numbers the pins again if those in sight are out of order with the map centred on `centreLon`,
 * and says whether it did. Called on every frame of a move, so it does not sort unless it must: the
 * order holds while the pins in sight are all drawn the same number of worlds from where they were
 * when numbered, and at north up it never depends on the copy.
 */
export function restack(laid: Layout, inSight: Pin[], centreLon: number): boolean {
  if (laid.view.bearing === 0) return false;
  const worlds = (p: Pin) => Math.round((nearestCopy(p.lon, centreLon) - nearestCopy(p.lon, laid.centreLon)) / 360);
  if (inSight.every((p) => worlds(p) === worlds(inSight[0]))) return false;
  stackPins(laid.pins, laid.view, centreLon);
  laid.centreLon = centreLon;
  return true;
}

/** The zoom at which a pin's photos first need more than one pin, or null if they never do. */
export function splitZoom(members: Located[], view: PinView, maxZoom: number): number | null {
  // Only the views pins are laid out for are tried (see `pinStep`): a split found between two of
  // them would not show on the map.
  const step = pinStep(view.zoom, view.bearing);
  for (let zoom = step.zoom + 0.25; zoom <= maxZoom; zoom += 0.25) {
    if (layoutPins(members, { ...view, ...step, zoom }).length > 1) return zoom;
  }
  return null;
}

/** The view pins are laid out for: rounded, so they are not redone on every frame of a move. */
export function pinStep(zoom: number, bearing: number): { zoom: number; bearing: number } {
  // Rounded down: at the real zoom the pins are then no closer than they were laid out.
  return { zoom: Math.floor(zoom * 4) / 4, bearing: Math.round(bearing / 3) * 3 };
}

/**
 * Whether a pin whose pointer tip is at `tip` covers any of the map within `radius` px of `spot`,
 * both in screen px. A pin is its picture, `size` square, over a pointer `tail` high.
 */
export function coversSpot(tip: { x: number; y: number }, spot: { x: number; y: number }, size: number, tail: number, radius: number): boolean {
  const dx = Math.max(0, Math.abs(spot.x - tip.x) - size / 2);
  const dy = Math.max(0, tip.y - size - tail - spot.y, spot.y - tip.y);
  return Math.hypot(dx, dy) < radius;
}
