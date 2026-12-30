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

/** The page width Google's links row was measured at; no narrower page is cut on its left (see `leftCut`). */
export const MIN_PANEL_WIDTH = 780;
