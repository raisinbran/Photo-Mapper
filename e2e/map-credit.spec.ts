import type { Locator } from '@playwright/test';
import { test, expect, openApp } from './app';

/** The button is at least a control's size, and a press near each of its corners reaches it. */
async function expectFullTarget(button: Locator) {
  const box = (await button.boundingBox())!;
  expect(box.width).toBeGreaterThanOrEqual(30);
  expect(box.height).toBeGreaterThanOrEqual(30);
  const hit = await button.evaluate((el) => {
    const r = el.getBoundingClientRect();
    return [r.left + 2, r.right - 2].every((x) => [r.top + 2, r.bottom - 2].every((y) => document.elementFromPoint(x, y) === el));
  });
  expect(hit).toBe(true);
}

const FULL = /Map services and data available from U\.S\. Geological Survey/;

test('the aerial credit is one small line in the corner, with the rest behind a button', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'usgs'));
  await openApp(page, { onlineMaps: 'all' });
  const credit = page.locator('.credit');
  await expect(credit).toContainText('USDA, USGS The National Map');
  await expect(credit).not.toContainText(FULL);
  const map = (await page.locator('.map').boundingBox())!;
  const closed = (await credit.boundingBox())!;
  // Owner rule: the text is no larger than Google's own credit, which is 10px.
  expect(await credit.locator('p.line').evaluate((el) => parseFloat(getComputedStyle(el).fontSize))).toBeLessThan(10);
  expect(closed.height).toBeLessThan(24);
  expect(closed.width).toBeLessThan(map.width / 2);
  const gap = map.y + map.height - (closed.y + closed.height);
  expect(map.x + map.width - (closed.x + closed.width)).toBeCloseTo(gap, 0);
  // See-through: the background is not opaque.
  expect(await credit.evaluate((el) => getComputedStyle(el).backgroundColor)).toMatch(/0\.75\)$/);

  const button = page.getByRole('button', { name: 'Full map credit' });
  await expectFullTarget(button);
  await button.click();
  await expectFullTarget(button);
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
  const button = page.getByRole('button', { name: 'Full map credit' });
  await expectFullTarget(button);
  await button.click();
  await expectFullTarget(button);
  const map = (await page.locator('.map').boundingBox())!;
  const credit = (await page.locator('.credit').boundingBox())!;
  expect(credit.height).toBeLessThan(30);
  expect(credit.x - map.x).toBeGreaterThanOrEqual(7.5);
  expect(map.x + map.width - (credit.x + credit.width)).toBeCloseTo(8, 0);
});
