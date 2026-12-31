/** What a person sets for single highlighted photos: their own style and a place they dragged them to. */
import type { HighlightSpot, HighlightStyle } from './api';

type Spots = HighlightSpot[];

const without = (spots: Spots, id: number) => spots.filter((s) => s.id !== id);
const find = (spots: Spots, id: number): HighlightSpot => spots.find((s) => s.id === id) ?? { id };
/** Drops an entry that no longer says anything. */
const tidy = (s: HighlightSpot): Spots => (s.style || s.at ? [s] : []);

/** Where the person dragged a photo's frame to: shares of the map window from its left and its top. */
export function moveSpot(spots: Spots, id: number, at: [number, number]): Spots {
  const clamp = (v: number) => Math.min(1, Math.max(0, v));
  return [...without(spots, id), { ...find(spots, id), at: [clamp(at[0]), clamp(at[1])] }];
}

/** Puts the photo back to being placed by itself. */
export function resetSpot(spots: Spots, id: number): Spots {
  const { at: _gone, ...rest } = find(spots, id);
  return [...without(spots, id), ...tidy(rest)];
}

/** A pin or a card for this photo alone; `null` follows the page's choice. */
export function styleSpot(spots: Spots, id: number, style: Exclude<HighlightStyle, 'off'> | null): Spots {
  const { style: _old, ...rest } = find(spots, id);
  return [...without(spots, id), ...tidy(style ? { ...rest, style } : rest)];
}

/** Leaves the spots of photos that are still highlighted. */
export function keepSpots(spots: Spots, highlights: number[]): Spots {
  return spots.filter((s) => highlights.includes(s.id));
}
