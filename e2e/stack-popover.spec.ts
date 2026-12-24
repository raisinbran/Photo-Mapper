import { test, expect, openApp, clickPhotoOnMap } from './app';

test('clicking a spot that holds two photos opens the stack, and a pick selects one', async ({ page }) => {
  await openApp(page);
  await clickPhotoOnMap(page, /SYN_0004/);
  const popover = page.getByRole('dialog', { name: '2 photos at this spot' });
  await expect(popover).toBeVisible();
  await expect(popover.getByRole('button')).toHaveCount(2);
  await expect(popover.locator('button img')).toHaveCount(2);
  // It stays while the pointer is elsewhere, unlike a hover card, and points at the marker.
  const map = (await page.locator('.maplibregl-canvas').boundingBox())!;
  await page.mouse.move(map.x + 5, map.y + map.height - 5);
  await page.waitForTimeout(3000);
  await expect(popover).toBeVisible();
  const arrow = (await popover.locator('.pm-arrow').boundingBox())!;
  expect(Math.abs(arrow.x + arrow.width / 2 - (map.x + map.width / 2))).toBeLessThan(2);
  await popover.getByRole('button', { name: /SYN_0005/ }).click();
  await expect(popover).toHaveCount(0);
  await expect(page.locator('.sel-label')).toHaveText('SYN_0005.jpg');
});

test('Escape closes the stack', async ({ page }) => {
  await openApp(page);
  await clickPhotoOnMap(page, /SYN_0004/);
  await expect(page.getByRole('dialog', { name: '2 photos at this spot' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
});
