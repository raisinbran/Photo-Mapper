import { test, expect, openEmptyApp, calls } from './app';

test('the map says the online map is off and links to Settings', async ({ page }) => {
  await openEmptyApp(page, { points: [], onlineMaps: 'off' });
  await expect(page.getByText('Online map is off')).toBeVisible();
  await page.getByRole('button', { name: 'Turn on in Settings' }).click();
  await expect(page.getByLabel('Show an online map under my photos')).toBeVisible();
});

test('the online map is on by default, with no note', async ({ page }) => {
  await openEmptyApp(page, { points: [] });
  await expect.poll(async () => (await calls(page, 'online_tile')).length).toBeGreaterThan(0);
  await expect(page.getByText('Online map is off')).toBeHidden();
});

test('an empty library shows the world map and keeps Publish off', async ({ page }) => {
  await openEmptyApp(page, { points: [] });
  await expect(page.locator('.maplibregl-canvas')).toBeVisible();
  await expect(page.getByText('No photos yet. Add them on the Photos page.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Publish', exact: true })).toBeDisabled();
});
