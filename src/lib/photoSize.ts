// How large the photos on the map are: the pictures above the dots, the hover cards and the list at
// one spot. CSS reads `--photo-scale`; the map reads the same number to keep cards inside itself.

const KEY = 'pm.photoSize';
export const PHOTO_SIZE_MIN = 0.7;
export const PHOTO_SIZE_MAX = 1.4;
export const PHOTO_SIZE_STEP = 0.1;

const within = (n: number) => Math.min(PHOTO_SIZE_MAX, Math.max(PHOTO_SIZE_MIN, n));

export function loadPhotoSize(): number {
  const saved = Number(localStorage.getItem(KEY) ?? '');
  return Number.isFinite(saved) && saved > 0 ? within(saved) : 1;
}

/** Sets the size on the page and keeps it for next time. */
export function applyPhotoSize(scale: number): number {
  const s = within(scale);
  localStorage.setItem(KEY, String(s));
  document.documentElement.style.setProperty('--photo-scale', String(s));
  return s;
}
