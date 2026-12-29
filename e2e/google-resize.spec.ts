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
  // The frame grows up and left by less than two grid cells to keep its centre on Google's grid.
  const cutIs = async (least: number) => {
    await expect.poll(cut).toBeGreaterThanOrEqual(least);
    await expect.poll(cut).toBeLessThan(least + 256);
  };
  await cutIs(56);
  // Its right and bottom edges, where Google's credit is, stay on the map's.
  const edges = () => frame.first().evaluate((el) => {
    const f = el.getBoundingClientRect();
    const m = document.querySelector('.map')!.getBoundingClientRect();
    return Math.max(Math.abs(f.right - m.right), Math.abs(f.bottom - m.bottom));
  });
  await expect.poll(edges).toBeLessThan(1);

  // Narrow the window until the map is in the 552 to 723 px band, where the page stays 780 px wide.
  let width = 1280;
  while ((await mapWidth()) > 700) {
    width -= 10;
    await page.setViewportSize({ width, height: 800 });
  }
  const narrow = await mapWidth();
  expect(narrow).toBeGreaterThanOrEqual(552);
  await cutIs(780 - narrow);
  await expect.poll(edges).toBeLessThan(1);

  await page.setViewportSize({ width: 1280, height: 800 });
  await cutIs(56);
});
