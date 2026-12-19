import { test, expect, openApp } from './app';
import type { Locator } from '@playwright/test';

// The Windows V1 run at 1000 x 720 found the date boxes cut to "mm/dd/y" and the import result
// covering the map's zoom buttons. Chromium is not WebView2, so these check the layout rules, not
// how a native date box draws.
test.use({ viewport: { width: 1000, height: 720 } });

async function box(l: Locator) {
  const b = await l.boundingBox();
  expect(b).not.toBeNull();
  return b!;
}

test('each date box keeps room for a whole date in a narrow window', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: 'More filters' }).click();
  const rem = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).fontSize));
  for (const name of ['From', 'To']) {
    const b = await box(page.getByLabel(name, { exact: true }));
    expect(b.width).toBeGreaterThanOrEqual(8.5 * rem - 1);
  }
});

test('a panel over the top of the map leaves the zoom buttons uncovered', async ({ page }) => {
  await openApp(page);
  const zoom = await box(page.locator('.maplibregl-ctrl-top-left .maplibregl-ctrl-group').first());
  await page.getByRole('button', { name: /Export originals/ }).click();
  await expect(page.getByText(/Copy the original files of 6 photos/)).toBeVisible();
  const panel = await box(page.locator('.panel', { has: page.getByText(/Copy the original files/) }).first());
  const apart =
    panel.x >= zoom.x + zoom.width ||
    panel.x + panel.width <= zoom.x ||
    panel.y >= zoom.y + zoom.height ||
    panel.y + panel.height <= zoom.y;
  expect(apart, `panel ${JSON.stringify(panel)} zoom ${JSON.stringify(zoom)}`).toBe(true);
});
