// Turning the map by dragging the compass around its middle.

type At = { x: number; y: number };

/** Pixels the pointer moves before a press counts as a drag rather than a click. */
const SLOP = 3;

/**
 * Starts a drag from `from` on a compass centred at `centre`, with the map at `bearing`. Returns
 * the bearing for each pointer position, or null until the pointer has left the press. The needle
 * follows the pointer round, so the bearing goes the other way.
 */
export function dragTurn(centre: At, from: At, bearing: number): (to: At) => number | null {
  const angle = (p: At) => (Math.atan2(p.y - centre.y, p.x - centre.x) * 180) / Math.PI;
  const start = angle(from);
  let dragging = false;
  return (to) => {
    dragging ||= Math.hypot(to.x - from.x, to.y - from.y) > SLOP;
    return dragging ? wrapBearing(bearing - (angle(to) - start)) : null;
  };
}

/** A bearing in (-180, 180]. */
export function wrapBearing(deg: number): number {
  const d = ((((deg + 180) % 360) + 360) % 360) - 180;
  return d === -180 ? 180 : d;
}
