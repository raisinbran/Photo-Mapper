import { test, expect, openApp, calls } from './app';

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

test('a print started while Google’s page reloads after a resize waits for the new page', async ({ page }) => {
  let held: Promise<void> | null = null;
  let release = () => {};
  await page.route('https://www.google.com/maps?**', async (route) => {
    await held;
    await route.fulfill({ contentType: 'text/html', body: '' });
  });
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
  // Preparing the page itself is not under test: it stops with an error once the capture is done.
  await openApp(page, { onlineMaps: 'all', failures: { prepare_print: 'captured' } });
  const frame = page.locator('.embed iframe');
  await expect(page.locator('.embed iframe:not(.loading)')).toHaveCount(1);
  await page.waitForTimeout(1500);
  const src = (await frame.getAttribute('src'))!;

  // One picture, of exactly the view the page on screen was loaded for.
  await page.evaluate((url) => {
    const q = new URL(url).searchParams;
    const [lat, lng] = q.get('ll')!.split(',').map(Number);
    const world = 512 * 2 ** (Number(q.get('z')) - 1);
    const r = (lat * Math.PI) / 180;
    // The map's centre is half the cut strips right of and below the page's (56 px each way here).
    const x = (lng + 180) / 360 + 28 / world;
    const y = (1 - Math.log(Math.tan(Math.PI / 4 + r / 2)) / Math.PI) / 2 + 28 / world;
    const half = 101 / world / 2;
    const lngOf = (v: number) => v * 360 - 180;
    const latOf = (v: number) => (Math.atan(Math.sinh(Math.PI * (1 - 2 * v))) * 180) / Math.PI;
    const pm = (window as unknown as { __pm: { googlePages: unknown[] } }).__pm;
    pm.googlePages = [{ west: lngOf(x - half), east: lngOf(x + half), north: latOf(y - half), south: latOf(y + half), width: 100, height: 100 }];
  }, src);
  await page.getByRole('button', { name: 'Publish' }).click();

  // A height-only resize keeps the address, so the replacement differs only in the size it is for.
  held = new Promise((done) => (release = done));
  await page.setViewportSize({ width: 1280, height: 740 });
  await expect(page.locator('.embed iframe.loading')).toHaveAttribute('src', src);
  await page.getByRole('button', { name: 'Preview page' }).click();
  await page.waitForTimeout(3000);
  expect(await calls(page, 'capture_google_view'), 'captured the old page').toEqual([]);

  release();
  await expect.poll(async () => (await calls(page, 'capture_google_view')).length).toBe(1);
  await expect(page.getByRole('alert').filter({ hasText: 'captured' })).toBeVisible();
});
