// How large the photo pins on the map are. The map reads the number and sets `--pin-scale` itself.

const KEY = 'pm.photoSize';
export const PHOTO_SIZE_MIN = 0.6;
export const PHOTO_SIZE_MAX = 1.8;
export const PHOTO_SIZE_STEP = 0.1;

const within = (n: number) => Math.min(PHOTO_SIZE_MAX, Math.max(PHOTO_SIZE_MIN, n));

export function loadPhotoSize(): number {
  const saved = Number(localStorage.getItem(KEY) ?? '');
  return Number.isFinite(saved) && saved > 0 ? within(saved) : 1;
}

/** Keeps the size for next time; returns it within its limits. */
export function applyPhotoSize(scale: number): number {
  const s = within(scale);
  localStorage.setItem(KEY, String(s));
  return s;
}
