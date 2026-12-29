import { test, expect, openApp } from './app';
import { POINTS } from './fixtures';
import { googleStandIn } from './google-stand-in';

// Google's page has whole zoom steps only, and the fit does not: these spans, a tenth of a step
// apart, cover every way a fit can fall between two.
for (const span of [0.11, 0.118, 0.126, 0.135, 0.145]) {
  test(`Fit all photos keeps them all on the map over Google’s, ${span} degrees apart`, async ({ page }) => {
    await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: googleStandIn() }));
    await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
    const points = [
      { ...POINTS[0], lon: -82.3 - span / 2, lat: 29.65 },
      { ...POINTS[1], lon: -82.3 + span / 2, lat: 29.65 },
    ];
    await openApp(page, { points });
    const frame = page.locator('.embed iframe.under:not(.loading)');
    await expect(frame).toHaveCount(1);
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await page.getByRole('button', { name: 'Fit all photos' }).click();
    await page.waitForTimeout(3000);
    await expect(frame).toHaveCount(1);

    const view = (await page.locator('.map').boundingBox())!;
    await expect(page.locator('.pm-pin')).toHaveCount(2);
    // Each pin's tip, its place, is inside the map.
    for (const pin of await page.locator('.pm-pin').all()) {
      const box = (await pin.boundingBox())!;
      const tip = box.x + box.width / 2;
      expect(tip).toBeGreaterThan(view.x);
      expect(tip).toBeLessThan(view.x + view.width);
    }
    // Google's map, shifted and magnified, still covers the whole of the app's.
    const sheet = (await frame.boundingBox())!;
    expect(sheet.x).toBeLessThanOrEqual(view.x);
    expect(sheet.y).toBeLessThanOrEqual(view.y);
    expect(sheet.x + sheet.width).toBeGreaterThanOrEqual(view.x + view.width - 0.5);
    expect(sheet.y + sheet.height).toBeGreaterThanOrEqual(view.y + view.height - 0.5);
  });
}
