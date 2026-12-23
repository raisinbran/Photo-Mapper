import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { EMBED_LEFT_CUT, LAYERS_BUTTON, LINKS_ROW_WIDTH, MIN_PANEL_WIDTH, TERMS_HINT, googleLinksRow, googleLogo, leftCut, pageAtRest, pageWidth, termsLink, termsPlace } from './embedCover';

describe('Google\'s dead buttons', () => {
  it('cuts the whole layers button off the map, shadow included', () => {
    // In the map's own px, the button ends this far left of the map's left edge, at every cut.
    for (let w = 300; w <= 2000; w++) {
      const cut = leftCut(w);
      if (cut > 0) expect(LAYERS_BUTTON.left + LAYERS_BUTTON.width - cut).toBeLessThanOrEqual(-4);
    }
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
    expect(leftCut(LINKS_ROW_WIDTH - 1)).toBe(0);
    expect(leftCut(MIN_PANEL_WIDTH - EMBED_LEFT_CUT)).toBe(EMBED_LEFT_CUT);
    expect(leftCut(4000)).toBe(EMBED_LEFT_CUT);
  });

  it('gives a map narrower than 724 px the measured 780 px page, so Google\'s row ends on its right edge (issue 182)', () => {
    // Windows, 2026-12-20: on a 711 px map with a page as narrow as the map, "Terms" was cut to "T".
    for (let w = LINKS_ROW_WIDTH; w < MIN_PANEL_WIDTH - EMBED_LEFT_CUT; w++) {
      expect(pageWidth(w)).toBe(MIN_PANEL_WIDTH);
      const cut = leftCut(w);
      // The measured row, right-aligned on the page, starts on the map and ends at its right edge.
      const row = googleLinksRow(pageWidth(w));
      expect(row.left - cut).toBeGreaterThanOrEqual(0);
      expect(row.left + row.width - cut).toBe(w);
      // So the layers button is off the map, as on wider maps.
      expect(LAYERS_BUTTON.left + LAYERS_BUTTON.width - cut).toBeLessThanOrEqual(-4);
    }
    expect(leftCut(711)).toBe(69);
  });
});

describe('the Terms hint only while the page is at rest', () => {
  it('is there for a page in place', () => {
    expect(pageAtRest(0, 0, 1)).toBe(true);
    expect(pageAtRest(0.2, -0.3, 1 + 1e-6)).toBe(true);
    // Seen in WebView2 on a map 788.8 px wide: the overlays stayed off a page that had not moved.
    expect(pageAtRest(-0.51, 0, 1)).toBe(true);
    expect(pageAtRest(1.5, 0, 1)).toBe(false);
  });

  it('is off while the page is panned, or zoomed, or an old page is displaced', () => {
    // The review's case: a 200 px pan moves the links row start from x=228 to x=28, under a fixed box.
    expect(pageAtRest(-200, 0, 1)).toBe(false);
    expect(pageAtRest(0, 12, 1)).toBe(false);
    expect(pageAtRest(0, 0, 1.2)).toBe(false);
    expect(pageAtRest(0, 0, 0.5)).toBe(false);
  });
});

describe("the hint over Google's Terms link (review P231-INPUT-1)", () => {
  // happy-dom has no layout or MapLibre, so the rule that lets drags through is checked in the
  // component's own style: the hint boxes take no pointer events, and the map opens them by position.
  const source = readFileSync(join(__dirname, 'MapView.svelte'), 'utf8');
  it('lets a drag that starts on a hint reach the map', () => {
    const rule = source.match(/\.dead-hints > div \{([^}]*)\}/)?.[1] ?? '';
    expect(rule).toContain('pointer-events: none');
    expect(source).not.toMatch(/\.dead-hints > div \{[^}]*pointer-events: auto/);
  });
  it('covers the whole link where Google\'s page says it is, in any language (reviews P231-HINT-1, P256-3)', () => {
    // English and French at the right edge; Arabic after the report link's place at the left.
    expect(termsLink(900, { right: 0, width: 40 })).toEqual({ left: 860, bottom: 0, width: 40, height: 14 });
    expect(termsLink(900, { right: 0, width: 113 })).toEqual({ left: 787, bottom: 0, width: 113, height: 14 });
    expect(termsLink(900, { right: 743, width: 34 })).toEqual({ left: 123, bottom: 0, width: 34, height: 14 });
  });
  it('takes only a usable place from a message', () => {
    expect(termsPlace({ pmTerms: { right: 0, width: 113.4, more: 1 } })).toEqual({ right: 0, width: 113.4 });
    for (const bad of [null, undefined, 'x', {}, { pmTerms: null }, { pmTerms: { right: 0 } }, { pmTerms: { right: '0', width: 9 } },
      { pmTerms: { right: -1, width: 9 } }, { pmTerms: { right: 0, width: 0 } }, { pmTerms: { right: 0, width: Infinity } }]) {
      expect(termsPlace(bad)).toBeNull();
    }
  });
  it('is one sentence that starts with one word saying why', () => {
    expect(TERMS_HINT).toMatch(/^[A-Z][a-z]+: [^.]*\.$/);
  });
  it('opens a hint from the map\'s own pointer moves', () => {
    expect(source).toContain('onpointermove={hintPointer}');
    expect(source).toContain('onpointerdown={hintPointer}');
  });
});
