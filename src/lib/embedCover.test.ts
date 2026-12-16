import { describe, expect, it } from 'vitest';
import { COVER, MIN_CAMERA_CLEARANCE, cameraButton, cameraCover, gapY, LAYERS_BUTTON, MIN_CLEARANCE, MIN_PANEL_WIDTH, coverShown, gapX, googleLinksRow, googleLogo } from './embedCover';

describe('patch over Google\'s layers button', () => {
  it('covers the whole button', () => {
    expect(COVER.left).toBeLessThanOrEqual(LAYERS_BUTTON.left);
    expect(COVER.bottom).toBeLessThanOrEqual(LAYERS_BUTTON.bottom);
    expect(COVER.left + COVER.width).toBeGreaterThanOrEqual(LAYERS_BUTTON.left + LAYERS_BUTTON.width);
    expect(COVER.bottom + COVER.height).toBeGreaterThanOrEqual(LAYERS_BUTTON.bottom + LAYERS_BUTTON.height);
  });

  it('stays clear of Google\'s logo and links row at every width where it is shown', () => {
    for (let w = MIN_PANEL_WIDTH; w <= 4000; w += 7) {
      expect(coverShown(w)).toBe(true);
      expect(gapX(COVER, googleLogo(w))).toBeGreaterThanOrEqual(MIN_CLEARANCE);
      expect(gapX(COVER, googleLinksRow(w))).toBeGreaterThanOrEqual(MIN_CLEARANCE);
    }
  });

  it('is not shown on a panel too narrow to keep that gap', () => {
    expect(coverShown(MIN_PANEL_WIDTH - 1)).toBe(false);
  });

  it('covers the camera button, keeping clear of the logo and the links row', () => {
    for (let w = MIN_PANEL_WIDTH; w <= 4000; w += 7) {
      const b = cameraButton(w);
      const c = cameraCover(w);
      expect(c.left).toBeLessThanOrEqual(b.left);
      expect(c.bottom).toBeLessThanOrEqual(b.bottom);
      expect(c.left + c.width).toBeGreaterThanOrEqual(b.left + b.width);
      expect(c.bottom + c.height).toBeGreaterThanOrEqual(b.bottom + b.height);
      expect(gapY(c, googleLinksRow(w))).toBeGreaterThanOrEqual(MIN_CAMERA_CLEARANCE);
      expect(gapX(c, googleLogo(w))).toBeGreaterThanOrEqual(MIN_CLEARANCE);
    }
  });
});
