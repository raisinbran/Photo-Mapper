import { test, expect, openApp, mapSettled } from './app';
import { googleStandIn } from './google-stand-in';

// Google's page is stood in for by one shaped like it, running the app's own frame script: these
// check where the app puts its frame and the map in it, not what Google draws.
test('a window resize that changes the strip left of the map moves Google’s page to match', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: googleStandIn() }));
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
  await openApp(page, { onlineMaps: 'all' });
  const map = page.locator('.map');
  const frame = page.locator('.embed iframe:not(.loading)');
  const mapWidth = () => map.evaluate((el) => el.clientWidth);
  const cut = () => frame.first().evaluate((el) => -parseFloat((el as HTMLElement).style.left));
  // The frame also has a grid cell to spare on the left, for the map inside it to shift over.
  const cutIs = (least: number) => expect.poll(cut).toBe(least + 128);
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

test('the map never moves by itself over Google’s, and Google’s map is magnified past its deepest page', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: googleStandIn() }));
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
  await openApp(page, { onlineMaps: 'all' });
  const frame = page.locator('.embed iframe:not(.loading)');
  await expect(frame).toHaveCount(1);
  await mapSettled(page);
  const box = (await page.locator('.map').boundingBox())!;
  const pin = () => page.locator('.pm-pin').first().boundingBox().then((b) => ({ x: b!.x, y: b!.y }));
  await page.mouse.move(box.x + 200, box.y + 200);
  await page.mouse.down();
  await page.mouse.move(box.x + 237, box.y + 223, { steps: 5 });
  await page.waitForTimeout(300);
  await page.mouse.up();
  const dropped = await pin();
  await page.waitForTimeout(1500);
  expect(await pin()).toEqual(dropped);
  // Past zoom 19, Google's page stays at its deepest and its map inside is magnified.
  const zoomIn = page.getByRole('button', { name: 'Zoom in' });
  for (let i = 0; i < 25 && (await zoomIn.isEnabled()); i++) {
    await zoomIn.click();
    await page.waitForTimeout(350);
  }
  await expect.poll(() => frame.getAttribute('src')).toContain('&z=20&');
  await expect
    .poll(() => page.frameLocator('.embed iframe:not(.loading)').locator('.gm-style > div').evaluate((el) => new DOMMatrix(getComputedStyle(el).transform).a))
    .toBeCloseTo(8, 1);
  // The frame itself is neither scaled nor moved, so Google's credit is as it drew it.
  await expect(frame).toHaveCSS('transform', 'none');
});

test('a Google page that cannot be lined up is not shown', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: '' }));
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
  await openApp(page, { onlineMaps: 'all' });
  await expect(page.getByText(/can't be lined up/)).toBeVisible({ timeout: 15_000 });
  await expect(page.locator('.embed iframe')).toHaveCount(0);
});
