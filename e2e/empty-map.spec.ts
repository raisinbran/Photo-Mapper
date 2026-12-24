import { test, expect, openEmptyApp } from './app';

test('an empty library shows the world map and keeps Publish off', async ({ page }) => {
  await openEmptyApp(page, { points: [] });
  await expect(page.locator('.maplibregl-canvas')).toBeVisible();
  await expect(page.getByText('No photos yet. Add them on the Photos page.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Publish', exact: true })).toBeDisabled();
});
