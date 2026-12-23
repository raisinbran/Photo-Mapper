import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import { test, expect, openApp, calls } from './app';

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
  const link = (await row.locator('.gm-style-cc', { hasText: 'Conditions' }).boundingBox())!;
  expect(link.width).toBeGreaterThan(60);
  const hint = page.locator('.dead-hints > div');
  await expect.poll(async () => Math.abs((await hint.boundingBox())!.x - link.x)).toBeLessThan(1);
  expect(Math.abs((await hint.boundingBox())!.width - link.width)).toBeLessThan(1);
  await page.mouse.move(link.x + 3, link.y + link.height / 2);
  await expect(page.getByText(/^Nonfunctional: Google's Terms link/)).toBeVisible();
});

test('a page loaded for a print keeps Google’s whole row, and the live map returns after it', async ({ page }) => {
  await openOnGoogle(page, { failures: { prepare_print: 'captured' } });
  const frame = page.locator('.embed iframe:not(.loading)');
  await expect(frame).toHaveAttribute('name', 'pm-live');
  await page.evaluate(() => {
    const pm = (window as unknown as { __pm: { googlePages: unknown[] } }).__pm;
    pm.googlePages = [{ west: 2.35, east: 2.351, north: 48.851, south: 48.85, width: 100, height: 100 }];
  });
  // What each picture would show is read from the page on screen when it is asked for.
  const whole = page.frameLocator('.embed iframe:not(.loading):not([name])');
  await page.getByRole('button', { name: 'Publish' }).click();
  await page.getByRole('button', { name: 'Preview page' }).click();
  await expect(whole.getByText('Raccourcis clavier')).toHaveCSS('display', /inline|block/, { timeout: 15_000 });
  expect(await whole.locator('.gm-style-cc, .gm-inset-map, gmp-internal-camera-control').evaluateAll((all) => all.map((e) => getComputedStyle(e).display))).not.toContain('none');
  await expect.poll(async () => (await calls(page, 'capture_google_view')).length, { timeout: 20_000 }).toBeGreaterThan(0);
  await expect(page.getByRole('alert').filter({ hasText: 'captured' })).toBeVisible();
  await expect(frame).toHaveAttribute('name', 'pm-live');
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
  const link = (await row.locator('.gm-style-cc', { hasText: 'Conditions' }).boundingBox())!;
  await expect.poll(async () => Math.abs((await page.locator('.dead-hints > div').boundingBox())!.x - link.x)).toBeLessThan(1);
});
