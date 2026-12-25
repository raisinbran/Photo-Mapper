import { test, expect, openApp, mapSettled } from './app';

const needle = '.map-controls .needle';

test('dragging the compass turns the map, a click turns north up again, and Publish keeps it', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  const compass = page.getByRole('button', { name: /Compass/ });
  await expect(page.locator(needle)).toHaveAttribute('style', /rotate\(0deg\)/);
  const b = (await compass.boundingBox())!;
  const [x, y] = [b.x + b.width / 2, b.y + b.height / 2];
  await page.mouse.move(x, y - 12);
  await page.mouse.down();
  await page.mouse.move(x + 12, y, { steps: 6 });
  await page.mouse.up();
  await expect(page.locator(needle)).toHaveAttribute('style', /rotate\(90deg\)/);
  // Publish draws its page north up; leaving it puts the turn back.
  await page.getByRole('button', { name: 'Publish' }).click();
  await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeEnabled();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.locator(needle)).toHaveAttribute('style', /rotate\(90deg\)/);
  await compass.click();
  await expect(page.locator(needle)).toHaveAttribute('style', /rotate\(0deg\)/);
});

test("over Google's map the compass is greyed out and says why", async ({ page }) => {
  // Google's page is not fetched in tests.
  await page.route('https://www.google.com/**', (r) => r.fulfill({ contentType: 'text/html', body: '' }));
  await openApp(page);
  await page.getByRole('combobox', { name: 'Online map' }).selectOption('google');
  const compass = page.getByRole('button', { name: /Compass/ });
  await expect(compass).toBeDisabled();
  const b = (await compass.boundingBox())!;
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await expect(page.getByRole('tooltip')).toHaveText("Nonfunctional: Google's map can't be turned.");
});
