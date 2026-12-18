import { describe, expect, it } from 'vitest';
import { EMBED_LEFT_CUT, pageAtRest, pageWidth, MIN_CAMERA_CLEARANCE, cameraButton, cameraCover, gapY, LAYERS_BUTTON, MIN_CLEARANCE, MIN_PANEL_WIDTH, coverShown, gapX, googleLinksRow, googleLogo } from './embedCover';

describe('Google\'s dead buttons', () => {
  it('cuts the whole layers button off the map, shadow included', () => {
    // In the map's own px, the button ends this far left of the map's left edge.
    const right = LAYERS_BUTTON.left + LAYERS_BUTTON.width - EMBED_LEFT_CUT;
    expect(right).toBeLessThanOrEqual(-4);
  });

  it('leaves Google\'s logo and links row inside the map at every width', () => {
    for (let w = 300; w <= 4000; w += 7) {
      const page = pageWidth(w);
      const logo = googleLogo(page);
      // The logo, moved into the map's px, starts right of the map's left edge.
      expect(logo.left - EMBED_LEFT_CUT).toBeGreaterThanOrEqual(0);
      // The links row is right-aligned, and the page's right edge is the map's.
      const links = googleLinksRow(page);
      expect(links.left + links.width - EMBED_LEFT_CUT).toBe(w);
    }
  });

  it('blurs the camera button, keeping clear of the logo and the links row', () => {
    for (let w = MIN_PANEL_WIDTH; w <= 4000; w += 7) {
      expect(coverShown(w)).toBe(true);
      const b = cameraButton(w);
      const c = cameraCover(w);
      expect(c.left).toBeLessThanOrEqual(b.left);
      expect(c.bottom).toBeLessThanOrEqual(b.bottom);
      expect(c.left + c.width).toBeGreaterThanOrEqual(b.left + b.width);
      expect(c.bottom + c.height).toBeGreaterThanOrEqual(b.bottom + b.height);
      expect(gapY(c, googleLinksRow(w))).toBeGreaterThanOrEqual(MIN_CAMERA_CLEARANCE);
      const logo = googleLogo(pageWidth(w));
      expect(gapX(c, { ...logo, left: logo.left - EMBED_LEFT_CUT })).toBeGreaterThanOrEqual(MIN_CLEARANCE);
    }
  });

  it('draws no blur on a page too narrow for the measured layout', () => {
    expect(coverShown(MIN_PANEL_WIDTH - 1)).toBe(false);
  });
});

describe('patches only while the page is at rest', () => {
  it('draws them for a page in place', () => {
    expect(pageAtRest(0, 0, 1)).toBe(true);
    expect(pageAtRest(0.2, -0.3, 1 + 1e-6)).toBe(true);
  });

  it('hides them while the page is panned, or zoomed, or an old page is displaced', () => {
    // The review's case: a 200 px pan moves the links row start from x=228 to x=28, under a fixed box.
    expect(pageAtRest(-200, 0, 1)).toBe(false);
    expect(pageAtRest(0, 12, 1)).toBe(false);
    expect(pageAtRest(0, 0, 1.2)).toBe(false);
    expect(pageAtRest(0, 0, 0.5)).toBe(false);
  });
});
