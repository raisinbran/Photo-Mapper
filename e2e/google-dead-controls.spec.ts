import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import { test, expect, openApp } from './app';

// Google's links row as its page builds it (read from the live page, 2026-12-23), in French so that
// nothing can depend on the English words. The app's startup script runs in the frame as it does in
// the real window.
const item = (inner: string, attrs = 'class="gm-style-cc"') => `<div ${attrs}><div></div><div>${inner}</div></div>`;
const ROW = `<div style="display: inline-flex; position: absolute; right: 0; bottom: 0">
  <div class="gmnoprint">${item('<button type="button">Raccourcis clavier</button>')}</div>
  <div class="gmnoprint">${item('<button type="button" style="display: none">Données</button><span>Données ©2026 Google</span>')}</div>
  ${item('<a href="https://www.google.com/intl/fr_US/help/terms_maps.html">Conditions d’utilisation</a>', 'class="gmnoprint gm-style-cc"')}
  ${item('<a href="https://www.google.com/maps/@48.85,2.35,14z/data=!10m1!1e1!12b1?source=apiv3&amp;rapsrc=apiv3">Signaler une erreur</a>')}
</div>
<div><button class="gm-inset-map gm-inset-dark" type="button">Plan</button></div>
<div class="gmnoprint gm-bundled-control"><gmp-internal-camera-control class="gmnoprint"><button type="button">Caméra</button></gmp-internal-camera-control></div>`;
const SCRIPT = readFileSync(new URL('../src-tauri/google-frame.js', import.meta.url), 'utf8');

async function openOnGoogle(page: Page, options = {}, row = ROW) {
  await page.route('https://www.google.com/maps?**', (route) =>
    route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<!doctype html>${row}` }));
  await page.addInitScript(SCRIPT);
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
  await openApp(page, { onlineMaps: 'all', ...options });
  await expect(page.locator('.embed iframe:not(.loading)')).toHaveCount(1);
}

/**
 * Waits for the hint to lie on Google's Terms link. Both are measured each time: the page still slides
 * the last few pixels onto its grid when it is first shown, so a place read once can be out of date.
 */
async function hintOverTerms(page: Page) {
  const link = page.frameLocator('.embed iframe:not(.loading)').locator('.gm-style-cc', { hasText: 'Conditions' });
  await expect
    .poll(async () => Math.abs((await page.locator('.dead-hints > div').boundingBox())!.x - (await link.boundingBox())!.x))
    .toBeLessThan(1);
}

test('the live Google map hides its dead controls, draws nothing over them, and keeps the credit', async ({ page }) => {
  await openOnGoogle(page);
  const row = page.frameLocator('.embed iframe:not(.loading)');
  await expect(row.getByText('Données ©2026 Google')).toBeVisible();
  await expect(row.getByText("Conditions d’utilisation")).toBeVisible();
  for (const dead of ['Raccourcis clavier', 'Signaler une erreur', 'Plan', 'Caméra']) {
    await expect(row.getByText(dead)).toBeHidden();
  }
  await expect(page.locator('.embed > :not(iframe)')).toHaveCount(0);
  // The tooltip's box covers the whole link, whose width depends on Google's language.
  await hintOverTerms(page);
  const link = (await row.locator('.gm-style-cc', { hasText: 'Conditions' }).boundingBox())!;
  expect(link.width).toBeGreaterThan(60);
  const hint = page.locator('.dead-hints > div');
  expect(Math.abs((await hint.boundingBox())!.width - link.width)).toBeLessThan(1);
  await page.mouse.move(link.x + 3, link.y + link.height / 2);
  await expect(page.getByText(/^Nonfunctional: Google's Terms link/)).toBeVisible();
});

test('a page loaded for a print keeps Google’s whole row', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) =>
    route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<!doctype html>${ROW}` }));
  await page.addInitScript(SCRIPT);
  // The view a print's pictures are taken of; the app's startup script runs in its frames too.
  await page.goto('/google-view.html');
  await page.evaluate(() => (window as unknown as { pmShow: (map: string, shots: object[]) => boolean }).pmShow('google', [{ lng: 2.35, lat: 48.85, zoom: 16 }]));
  const whole = page.frameLocator('iframe');
  await expect(whole.getByText('Raccourcis clavier')).toHaveCSS('display', /inline|block/);
  expect(await whole.locator('.gm-style-cc, .gm-inset-map, gmp-internal-camera-control').evaluateAll((all) => all.map((e) => getComputedStyle(e).display))).not.toContain('none');
});

test('in a right-to-left language the credit stays clear of the strip cut off the left', async ({ page }) => {
  // Google mirrors the row: report, Terms, credit and shortcuts from the page's left edge.
  const mirrored = `<div dir="rtl">${ROW.replace('right: 0; bottom: 0', 'left: 0; bottom: 0')}</div>`;
  await openOnGoogle(page, {}, mirrored);
  const row = page.frameLocator('.embed iframe:not(.loading)');
  await expect(row.getByText('Signaler une erreur')).toBeHidden();
  const map = (await page.locator('.map').boundingBox())!;
  const credit = (await row.locator('.gm-style-cc', { hasText: '©2026' }).boundingBox())!;
  expect(credit.x).toBeGreaterThanOrEqual(map.x);
  await hintOverTerms(page);
});
