import { test, expect, openApp } from './app';

const FULL = /Map services and data available from U\.S\. Geological Survey/;

test('the aerial credit is one small line in the corner, with the rest behind a button', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'usgs'));
  await openApp(page, { onlineMaps: 'all' });
  const credit = page.locator('.credit');
  await expect(credit).toContainText('USDA, USGS The National Map');
  await expect(credit).not.toContainText(FULL);
  const map = (await page.locator('.map').boundingBox())!;
  const closed = (await credit.boundingBox())!;
  expect(closed.height).toBeLessThan(24);
  expect(closed.width).toBeLessThan(map.width / 2);
  const gap = map.y + map.height - (closed.y + closed.height);
  expect(map.x + map.width - (closed.x + closed.width)).toBeCloseTo(gap, 0);
  // See-through: the background is not opaque.
  expect(await credit.evaluate((el) => getComputedStyle(el).backgroundColor)).toMatch(/0\.75\)$/);

  const button = page.getByRole('button', { name: 'Full map credit' });
  await button.click();
  await expect(credit).toContainText(FULL);
  await expect(button).toHaveAttribute('aria-expanded', 'true');
  const opened = (await credit.boundingBox())!;
  expect(opened.height).toBeLessThan(30);
  expect(opened.x - map.x).toBeGreaterThanOrEqual(gap - 0.5);
  await page.keyboard.press('Escape');
  await expect(credit).not.toContainText(FULL);
});

test('in a narrow window the open credit is still one line inside the map', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'usgs'));
  await page.setViewportSize({ width: 900, height: 640 });
  await openApp(page, { onlineMaps: 'all' });
  await page.getByRole('button', { name: 'Full map credit' }).click();
  const map = (await page.locator('.map').boundingBox())!;
  const credit = (await page.locator('.credit').boundingBox())!;
  expect(credit.height).toBeLessThan(30);
  expect(credit.x - map.x).toBeGreaterThanOrEqual(7.5);
  expect(map.x + map.width - (credit.x + credit.width)).toBeCloseTo(8, 0);
});
