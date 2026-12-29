import { test, expect, openApp } from './app';

for (const reducedMotion of ['no-preference', 'reduce'] as const) {
  test(`a change shows a labelled Updating bar in the middle of the page view (motion: ${reducedMotion})`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion });
    await openApp(page);
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    const bar = page.getByRole('progressbar', { name: 'Updating' });
    await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeEnabled();
    await expect(bar).toHaveCount(0);

    // A title leaves the map as it is, so the page stays in view while it is made again.
    await page.getByLabel('Title', { exact: true }).fill('North site');
    await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeDisabled();
    await expect(bar).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeEnabled();

    await page.getByLabel('Paper').selectOption('tabloid');
    await expect(bar).toBeVisible();
    await expect(bar).toHaveText('Updating…');
    const sweep = await bar.locator('span').first().evaluate((el) => getComputedStyle(el).animationName);
    if (reducedMotion === 'reduce') expect(sweep).toBe('none');
    else expect(sweep).toContain('sweep');
    const stage = (await page.locator('.pub-stage').boundingBox())!;
    // The bar, its share done and its time left sit together in one card.
    const box = (await page.locator('.pub-updating > .job').boundingBox())!;
    expect(Math.abs(box.x + box.width / 2 - (stage.x + stage.width / 2))).toBeLessThan(2);
    expect(Math.abs(box.y + box.height / 2 - (stage.y + stage.height / 2))).toBeLessThan(2);

    await expect(bar).toHaveCount(0);
  });
}
