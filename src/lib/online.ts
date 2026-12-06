/** Scheme of the in-app tile protocol; the renderer never builds a network URL. */
export const TILE_SCHEME = 'pmosm';
export const TILE_URL = `${TILE_SCHEME}://{z}/{x}/{y}`;
export const ATTRIBUTION = '© OpenStreetMap contributors';

/** z, x and y from a `pmosm://z/x/y` URL, or null for anything else (non-integers, extra parts). */
export function parseTileUrl(url: string): { z: number; x: number; y: number } | null {
  const m = /^pmosm:\/\/(\d{1,2})\/(\d{1,10})\/(\d{1,10})$/.exec(url);
  if (!m) return null;
  return { z: Number(m[1]), x: Number(m[2]), y: Number(m[3]) };
}
