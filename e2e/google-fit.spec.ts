import { test, expect, openApp } from './app';
import { POINTS } from './fixtures';

// Google's page has whole zoom steps only. Spans a tenth of a step apart cover every way a fit can
// fall between two, including the ones nearest the step above.
for (const span of [0.11, 0.118, 0.126, 0.135, 0.145]) {
  test(`Fit all photos keeps them all on Google’s page, ${span} degrees apart`, async ({ page }) => {
    await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: '' }));
    await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
    const points = [
      { ...POINTS[0], lon: -82.3 - span / 2, lat: 29.65 },
      { ...POINTS[1], lon: -82.3 + span / 2, lat: 29.65 },
    ];
    await openApp(page, { points });
    const frame = page.locator('.embed iframe:not(.loading)');
    await expect(frame).toHaveCount(1);
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await page.getByRole('button', { name: 'Fit all photos' }).click();
    await page.waitForTimeout(3000);
    await expect(frame).toHaveCount(1);

    // Where each photo falls across Google's page, from the address it was asked for.
    const query = new URL((await frame.getAttribute('src'))!).searchParams;
    const lng = Number(query.get('ll')!.split(',')[1]);
    const world = 512 * 2 ** (Number(query.get('z')) - 1);
    const view = (await page.locator('.maplibregl-canvas').boundingBox())!;
    const sheet = (await frame.boundingBox())!;
    // The page is wider than the map, so their middles differ by part of the strip cut off.
    const shift = view.x + view.width / 2 - (sheet.x + sheet.width / 2);
    for (const p of points) {
      expect(Math.abs(((p.lon - lng) / 360) * world - shift), 'pixels from the middle').toBeLessThan(view.width / 2);
    }
  });
}
