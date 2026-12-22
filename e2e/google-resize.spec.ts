import { test, expect, openApp } from './app';

// Google's page is stood in for by a blank one: these check where the app puts its frame, not what
// Google draws in it.
test('a window resize that changes the strip left of the map moves Google’s page to match', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: '' }));
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
  await openApp(page, { onlineMaps: 'all' });
  const map = page.locator('.map');
  const frame = page.locator('.embed iframe:not(.loading)');
  const mapWidth = () => map.evaluate((el) => el.clientWidth);
  const cut = () => frame.first().evaluate((el) => -parseFloat((el as HTMLElement).style.left));
  await expect.poll(cut).toBe(56);

  // Narrow the window until the map is in the 552 to 723 px band, where the page stays 780 px wide.
  let width = 1280;
  while ((await mapWidth()) > 700) {
    width -= 10;
    await page.setViewportSize({ width, height: 800 });
  }
  const narrow = await mapWidth();
  expect(narrow).toBeGreaterThanOrEqual(552);
  await expect.poll(cut).toBe(780 - narrow);
  await expect(page.locator('.dead-cover')).toHaveCount(1);

  await page.setViewportSize({ width: 1280, height: 800 });
  await expect.poll(cut).toBe(56);
});
