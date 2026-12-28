import type { Point } from './api';

/** List orders. Sorting changes the list only, never which photos match or are on the map. */
export const SORTS = {
  added: 'Order added',
  'taken-asc': 'Date taken, oldest first',
  'taken-desc': 'Date taken, newest first',
  'name-asc': 'File name, A to Z',
  'name-desc': 'File name, Z to A',
  'camera-asc': 'Camera, A to Z',
} as const;

export type SortKey = keyof typeof SORTS;

export const isSortKey = (v: string | null): v is SortKey => v !== null && Object.hasOwn(SORTS, v);

// Numbers inside names compare by value (IMG_9 before IMG_10). Letters follow the computer's own
// language settings (base sensitivity), so whether accents count can differ between languages.
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/**
 * A sorted copy. Photos with no date or camera go last whichever way the list runs, and ties keep
 * the order added (catalog id), reversed only by newest first, so the same list always comes out in
 * the same order.
 */
export function sortPoints(points: readonly Point[], key: SortKey): Point[] {
  const byId = (a: Point, b: Point) => a.id - b.id;
  if (key === 'added') return [...points].sort(byId);
  const [field, dir] = key.split('-') as ['taken' | 'name' | 'camera', 'asc' | 'desc'];
  const sign = dir === 'desc' ? -1 : 1;
  // The date and time, where the camera gave one: by date alone, one day's photos would all tie.
  const value = (p: Point) => (field === 'name' ? p.label : field === 'taken' ? (p.takenAt ?? p.taken) : p.camera);
  return [...points].sort((a, b) => {
    const va = value(a);
    const vb = value(b);
    if (va === null || vb === null) return va === vb ? byId(a, b) : va === null ? 1 : -1;
    // Same moment: newest first also reverses the order added, so the two date orders mirror.
    const c = field === 'taken' ? (va < vb ? -1 : va > vb ? 1 : 0) : collator.compare(va, vb);
    return c !== 0 ? sign * c : field === 'taken' ? sign * byId(a, b) : byId(a, b);
  });
}
