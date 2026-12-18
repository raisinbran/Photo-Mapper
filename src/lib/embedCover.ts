// Google's embedded page draws a layers button in its bottom-left corner and a camera button in its
// bottom-right. The app's own map sits on top of the page and takes every click, so both look
// clickable but do nothing. The page is made wider than the map on its left, so the layers button
// falls outside the map and is cut off; the camera button is blurred. Google's logo and copyright
// must never be covered or cut, so the geometry is kept here with the measured geometry of Google's
// page, and tests check the gaps.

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
 * The strip cut off the left of Google's page for a map `mapWidth` px wide. None where the page
 * would be narrower than `MIN_PANEL_WIDTH`: Google's links row was only measured that wide and
 * wider, and on a narrower page it may reach the left edge, so the layers button is left showing.
 */
export function leftCut(mapWidth: number): number {
  return mapWidth + EMBED_LEFT_CUT >= MIN_PANEL_WIDTH ? EMBED_LEFT_CUT : 0;
}

/** Height in px of the strip cut off the top of Google's page; its "Open in Maps" card is shorter. */
export const EMBED_TOP_CUT = 56;

/** Google's page width for a map `mapWidth` px wide. */
export function pageWidth(mapWidth: number): number {
  return mapWidth + leftCut(mapWidth);
}

/**
 * The "Map camera controls" button, bottom-right, is dead for the same reason. Measured in the same
 * 780 x 560 frame: 40 x 40 px, 10 px in from the right and 24 px up from the bottom. It is only
 * 10 px above Google's links row, so a blur sized to it keeps just 8 px from that row. The page's
 * right edge is the map's, so this box is the same from either's left edge but for the cut.
 */
export function cameraButton(frameWidth: number): Box {
  return { left: frameWidth - 10 - 40, bottom: 24, width: 40, height: 40 };
}

/** The blur over the camera button: the button plus 2 px on each side. */
export function cameraCover(frameWidth: number): Box {
  const b = cameraButton(frameWidth);
  return { left: b.left - 2, bottom: b.bottom - 2, width: b.width + 4, height: b.height + 4 };
}

/** The Google logo is 52 px wide, centred, along the bottom: 37 px tall from 0 px up (measured). */
export function googleLogo(frameWidth: number): Box {
  return { left: frameWidth / 2 - 26, bottom: 0, width: 52, height: 37 };
}

/**
 * Google's links row ("Keyboard shortcuts", map data copyright, Terms, Report a map error) is about
 * 552 px wide, 14 px tall and right-aligned (measured at 780 px: it starts at 228). On a narrower
 * frame Google may shorten or wrap it, which was not measured, so no patch is drawn below
 * `MIN_PANEL_WIDTH`.
 */
export function googleLinksRow(frameWidth: number): Box {
  return { left: frameWidth - 552, bottom: 0, width: 552, height: 14 };
}

/** Narrower pages get no left cut and no blur: Google's links row was only measured at this width. */
export const MIN_PANEL_WIDTH = 780;

/** The gap in px the blur keeps from the logo, at least. */
export const MIN_CLEARANCE = 24;

/** The blur can only keep this much above the links row (see `cameraButton`). */
export const MIN_CAMERA_CLEARANCE = 8;

/** Whether the blur is drawn, for Google's page `frameWidth` px wide. */
export function coverShown(frameWidth: number): boolean {
  return frameWidth >= MIN_PANEL_WIDTH;
}

/** Vertical gap between two boxes; negative when they overlap. */
export function gapY(a: Box, b: Box): number {
  return Math.max(b.bottom - (a.bottom + a.height), a.bottom - (b.bottom + b.height));
}

/** Horizontal gap between two boxes on the same row; negative when they overlap. */
export function gapX(a: Box, b: Box): number {
  return Math.max(b.left - (a.left + a.width), a.left - (b.left + b.width));
}

/**
 * The blur is fixed on the map, but Google's page is shifted and scaled while the map moves or an
 * old page waits for its replacement. It is drawn only when the page is where it was loaded.
 */
export function pageAtRest(dx: number, dy: number, scale: number): boolean {
  return Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5 && Math.abs(scale - 1) < 1e-4;
}
