import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { DEAD_HINT, deadHints, layersCover, EMBED_LEFT_CUT, leftCut, pageAtRest, pageWidth, MIN_CAMERA_CLEARANCE, cameraButton, cameraCover, gapY, LAYERS_BUTTON, MIN_CLEARANCE, MIN_PANEL_WIDTH, coverShown, gapX, googleLinksRow, googleLogo } from './embedCover';

describe('Google\'s dead buttons', () => {
  it('cuts the whole layers button off the map, shadow included', () => {
    // In the map's own px, the button ends this far left of the map's left edge.
    const right = LAYERS_BUTTON.left + LAYERS_BUTTON.width - EMBED_LEFT_CUT;
    expect(right).toBeLessThanOrEqual(-4);
  });

  it('leaves Google\'s logo and whole links row inside the map at every width', () => {
    for (let w = 300; w <= 4000; w += 1) {
      const cut = leftCut(w);
      const page = pageWidth(w);
      expect(page).toBe(w + cut);
      const logo = googleLogo(page);
      // The logo, moved into the map's px, starts right of the map's left edge.
      expect(logo.left - cut).toBeGreaterThanOrEqual(0);
      if (cut > 0) {
        // The page is as wide as the measured layout or wider, so the whole row, right-aligned on
        // the map's right edge, starts inside the map.
        expect(page).toBeGreaterThanOrEqual(MIN_PANEL_WIDTH);
        const links = googleLinksRow(page);
        expect(links.left - cut).toBeGreaterThanOrEqual(0);
        expect(links.left + links.width - cut).toBe(w);
      } else {
        // Narrower: the row was not measured there, so nothing of Google's page is cut.
        expect(page).toBeLessThan(MIN_PANEL_WIDTH);
      }
    }
  });

  it('cuts the left strip only where the page is at least the measured width', () => {
    // The review's case: a 300 px map would put a 552 px row 252 px left of the map.
    expect(leftCut(300)).toBe(0);
    expect(leftCut(MIN_PANEL_WIDTH - EMBED_LEFT_CUT - 1)).toBe(0);
    expect(leftCut(MIN_PANEL_WIDTH - EMBED_LEFT_CUT)).toBe(EMBED_LEFT_CUT);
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

describe("Google's dead controls are greyed out and say why", () => {
  it('covers the layers button only where it shows on the map', () => {
    // A cut map (and any rounding growth) puts the whole button off the map.
    expect(layersCover(EMBED_LEFT_CUT)).toBeNull();
    expect(layersCover(EMBED_LEFT_CUT + 100)).toBeNull();
    const c = layersCover(0)!;
    expect(c.left).toBeLessThanOrEqual(LAYERS_BUTTON.left);
    expect(c.left + c.width).toBeGreaterThanOrEqual(LAYERS_BUTTON.left + LAYERS_BUTTON.width);
    expect(c.bottom + c.height).toBeGreaterThanOrEqual(LAYERS_BUTTON.bottom + LAYERS_BUTTON.height);
    // Partly off the map: the part still on it is covered.
    const part = layersCover(30)!;
    expect(part.left + part.width).toBeGreaterThan(0);
  });

  it('gives each a one-sentence tooltip that starts with one word saying why', () => {
    for (const hint of Object.values(DEAD_HINT)) {
      expect(hint).toMatch(/^[A-Z][a-z]+: [^.]*\.$/);
    }
  });
});

describe("hints over Google's dead controls (review P231-INPUT-1)", () => {
  // happy-dom has no layout or MapLibre, so the rule that lets drags through is checked in the
  // component's own style: the hint boxes take no pointer events, and the map opens them by position.
  const source = readFileSync(join(__dirname, 'MapView.svelte'), 'utf8');
  it('lets a drag that starts on a hint reach the map', () => {
    const rule = source.match(/\.dead-hints > div \{([^}]*)\}/)?.[1] ?? '';
    expect(rule).toContain('pointer-events: none');
    expect(source).not.toMatch(/\.dead-hints > div \{[^}]*pointer-events: auto/);
  });
  it('explains the camera button and links row on either side of the 724 px breakpoint (review P231-HINT-1)', () => {
    for (const w of [400, 600, 723, 724, 800, 1200]) {
      const h = deadHints(w);
      for (const box of [h.camera, h.links]) {
        expect(box.width).toBeGreaterThan(0);
        expect(box.left).toBeGreaterThanOrEqual(0);
        expect(box.left + box.width).toBeLessThanOrEqual(w);
      }
      // The links row sits along the bottom, right-aligned, so its hint reaches the bottom-right corner.
      expect(h.links.bottom).toBe(0);
      expect(h.links.left + h.links.width).toBe(w);
    }
    expect(deadHints(723).links).toEqual({ left: 0, bottom: 0, width: 723, height: 14 });
    expect(deadHints(724).links).toEqual(googleLinksRow(724));
  });
  it('draws the hints at every map width, not only where the blur is drawn', () => {
    const hints = source.slice(source.indexOf('class="dead-hints"'));
    expect(hints.slice(0, hints.indexOf('</div>\n{/if}'))).not.toContain('coverShown');
  });
  it('opens a hint from the map\'s own pointer moves', () => {
    expect(source).toContain('onpointermove={hintPointer}');
    expect(source).toContain('onpointerdown={hintPointer}');
  });
});
