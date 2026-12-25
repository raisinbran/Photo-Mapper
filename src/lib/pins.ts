// Where the photo pins go. A pin is a picture at a photo's position; photos whose pins would be
// mostly hidden share one. Worked out in map pixels, so it does not change while the map is panned.

import type { Located } from './geo';

export type Pin = {
  /** The photo pictured, and whose position the pin marks. */
  id: number;
  lon: number;
  lat: number;
  /** Every photo the pin stands for, the pictured one first. */
  members: Located[];
  /** 0 is drawn on top. */
  rank: number;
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

/**
 * Takes the photos in order. Each gets its own pin under the earlier ones, unless those would hide
 * more than half of it; then it joins the one hiding most of it. So every pin shows at least half
 * of its picture, and photos at one spot share a pin.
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
  const grid = new Map<string, { pin: Pin; x: number; y: number }[]>();
  const pins: Pin[] = [];
  for (const p of ordered) {
    const [x, y] = worldPx(p.lon, p.lat, world);
    const col = Math.floor(x / cell) % columns;
    const row = Math.floor(y / cell);
    let hidden = 0;
    let most = 0;
    let host: Pin | null = null;
    const columnsNear = new Set([-1, 0, 1].map((d) => (col + d + columns) % columns));
    for (const c of columnsNear) {
      for (let r = row - 1; r <= row + 1; r++) {
        for (const other of grid.get(`${c},${r}`) ?? []) {
          let dx = x - other.x;
          // The nearer way round the world.
          dx -= world * Math.round(dx / world);
          const dy = y - other.y;
          const across = Math.abs(dx * cos + dy * sin);
          const down = Math.abs(dy * cos - dx * sin);
          const share = (Math.max(0, size - across) * Math.max(0, size - down)) / (size * size);
          hidden += share;
          if (share > most) {
            most = share;
            host = other.pin;
          }
        }
      }
    }
    if (host && hidden > PIN_MAX_HIDDEN) {
      host.members.push(p);
      continue;
    }
    const pin: Pin = { id: p.id, lon: p.lon, lat: p.lat, members: [p], rank: pins.length };
    pins.push(pin);
    const key = `${col},${row}`;
    const bucket = grid.get(key);
    if (bucket) bucket.push({ pin, x, y });
    else grid.set(key, [{ pin, x, y }]);
  }
  return pins;
}

/** The zoom at which a pin's photos first need more than one pin, or null if they never do. */
export function splitZoom(members: Located[], view: PinView, maxZoom: number): number | null {
  for (let zoom = view.zoom + 0.5; zoom < maxZoom + 0.5; zoom += 0.5) {
    const at = Math.min(zoom, maxZoom);
    if (layoutPins(members, { ...view, zoom: at }).length > 1) return at;
  }
  return null;
}

/** The view pins are laid out for: rounded, so they are not redone on every frame of a move. */
export function pinStep(zoom: number, bearing: number): { zoom: number; bearing: number } {
  // Rounded down: at the real zoom the pins are then no closer than they were laid out.
  return { zoom: Math.floor(zoom * 4) / 4, bearing: Math.round(bearing / 3) * 3 };
}
