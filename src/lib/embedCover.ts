// Google's embedded page has controls that look clickable but do nothing, because the app's own map
// sits on top of the page and takes every click. A startup script in Google's page hides them on the
// live map (`src-tauri/google-frame.js`). The page is also made wider than the map on its left, so the
// map type (layers) button falls outside the map: a page loaded for a print keeps its controls.
// Google's logo and copyright must never be covered or cut, so the geometry is kept here with the
// measured geometry of Google's page, and tests check it.

/** A box in px from the map's left edge and bottom edge. */
export type Box = { left: number; bottom: number; width: number; height: number };

/**
 * Measured on Google's page (780 x 560 frame, 2026-12-16): the layers button is 42 x 43 px, 10 px in
 * from the left and 10 px up from the bottom.
 */
export const LAYERS_BUTTON: Box = { left: 10, bottom: 10, width: 42, height: 43 };

/**
 * Width in px of the strip of Google's page left of the map: the layers button and 4 px beyond it,
 * for its shadow. Google's page is this much wider than the map, so its centre sits half this far
 * left of the map's centre.
 */
export const EMBED_LEFT_CUT = LAYERS_BUTTON.left + LAYERS_BUTTON.width + 4;

/**
 * The strip cut off the left of Google's page for a map `mapWidth` px wide. On a map narrower than
 * `MIN_PANEL_WIDTH - EMBED_LEFT_CUT` the strip is widened so the page is exactly
 * `MIN_PANEL_WIDTH`, the width Google's links row was measured at: on a page as narrow as the map,
 * Google's row can be longer than the page and runs off its right edge, cutting "Terms" (issue 182,
 * a 711 px map). That holds while the whole measured row still fits on the map; on a narrower map
 * nothing is cut.
 */
export function leftCut(mapWidth: number): number {
  if (mapWidth + EMBED_LEFT_CUT >= MIN_PANEL_WIDTH) return EMBED_LEFT_CUT;
  return mapWidth >= LINKS_ROW_WIDTH ? MIN_PANEL_WIDTH - mapWidth : 0;
}

/** Height in px of the strip cut off the top of Google's page; its "Open in Maps" card is shorter. */
export const EMBED_TOP_CUT = 56;

/** Google's page width for a map `mapWidth` px wide. */
export function pageWidth(mapWidth: number): number {
  return mapWidth + leftCut(mapWidth);
}

/**
 * Tooltip for Google's Terms link, which stays on the map but cannot be opened there. App rule
 * (dev-plan/04-ui-ux.md): such a control says why in one sentence starting with one word.
 */
export const TERMS_HINT = "Nonfunctional: Google's Terms link can't be opened from under the app's map.";

/** The Google logo is 52 px wide, centred, along the bottom: 37 px tall from 0 px up (measured). */
export function googleLogo(frameWidth: number): Box {
  return { left: frameWidth / 2 - 26, bottom: 0, width: 52, height: 37 };
}

/** Width in px of Google's links row as measured on a 780 px page (see `googleLinksRow`). */
export const LINKS_ROW_WIDTH = 552;

/**
 * Google's whole links row ("Keyboard shortcuts", map data copyright, Terms, Report a map error), as
 * pages loaded for a print show it and the longest a live page can have, is about
 * 552 px wide, 14 px tall and right-aligned (measured at 780 px: it starts at 228). On a narrower
 * frame Google may shorten or wrap it, which was not measured (see `leftCut`).
 */
export function googleLinksRow(frameWidth: number): Box {
  return { left: frameWidth - LINKS_ROW_WIDTH, bottom: 0, width: LINKS_ROW_WIDTH, height: 14 };
}

/**
 * Where Google's Terms link sits on its page: its width and how far its right edge is from the page's
 * right edge, which is the map's. Google's page reports it (`src-tauri/google-frame.js`), as it
 * depends on Google's language: 40 px wide in English, 113 px in French, at the left in Arabic.
 */
export type TermsPlace = { right: number; width: number };

/** The place in a message from Google's page, or null when it reports none or sent anything else. */
export function termsPlace(data: unknown): TermsPlace | null {
  const t = (data as { pmTerms?: Partial<TermsPlace> | null } | null)?.pmTerms;
  if (!t || !Number.isFinite(t.right) || !Number.isFinite(t.width) || t.right! < 0 || t.width! <= 0) return null;
  return { right: t.right!, width: t.width! };
}

/** Where pointing shows why Google's Terms link does nothing, for a map `mapWidth` px wide. */
export function termsLink(mapWidth: number, at: TermsPlace): Box {
  return { left: mapWidth - at.right - at.width, bottom: 0, width: at.width, height: 14 };
}

/** The page width Google's links row was measured at; no narrower page is cut on its left (see `leftCut`). */
export const MIN_PANEL_WIDTH = 780;

/**
 * The hint over the Terms link is fixed on the map, but Google's page is shifted and scaled while the
 * map moves or an old page waits for its replacement. It is there only when the page is where it was
 * loaded, to within a pixel: the move onto Google's grid leaves up to half a pixel (see `embedAfterMove`), and
 * a map of fractional width adds up to a quarter more.
 */
export function pageAtRest(dx: number, dy: number, scale: number): boolean {
  return Math.abs(dx) < 1 && Math.abs(dy) < 1 && Math.abs(scale - 1) < 1e-4;
}
