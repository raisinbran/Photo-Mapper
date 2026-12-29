import { test, expect, openApp, mapSettled } from './app';
import { POINTS } from './fixtures';

// Two photos about 70 m apart, one north of the other, so the southern pin lies over the northern place.
const photos = [
  { ...POINTS[0], lon: -100, lat: 40 },
  { ...POINTS[1], lon: -100, lat: 40.00065 },
];

test('pointing at or picking a pin turns the pins over its place see-through', async ({ page }) => {
  await openApp(page, { points: photos });
  const pins = page.locator('.pm-pin');
  await expect(pins).toHaveCount(2);
  await mapSettled(page);
  const [a, b] = [(await pins.nth(0).boundingBox())!, (await pins.nth(1).boundingBox())!];
  const back = a.y < b.y ? a : b;
  await page.mouse.move(back.x + back.width / 2, back.y + 6);
  await expect(page.locator('.pm-pin.faded')).toHaveCount(1);
  await expect(page.locator('.pm-pin.faded .pm-pin-frame')).toHaveCSS('opacity', '0.18');
  await page.mouse.move(back.x - 200, back.y);
  await expect(page.locator('.pm-pin.faded')).toHaveCount(0);
  // A click holds the place clear after the pointer leaves, until a click on the bare map.
  await page.mouse.click(back.x + back.width / 2, back.y + 6);
  await page.mouse.move(back.x - 200, back.y);
  await expect(page.locator('.pm-pin.target')).toHaveCount(1);
  await expect(page.locator('.pm-pin.faded')).toHaveCount(1);
  await page.mouse.click(back.x - 200, back.y);
  await expect(page.locator('.pm-pin.faded')).toHaveCount(0);
});
