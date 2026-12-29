import { test, expect, openApp, mapSettled } from './app';

test('the page preview covers the live map’s photo pins', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeEnabled();
  const preview = page.getByRole('img', { name: 'Preview of the page' });
  await expect(preview).toBeVisible();
  await expect(page.locator('.pm-pin').first()).toBeAttached();
  // The stage lets the pointer through to the map; count it in to ask what is painted on top.
  await page.addStyleTag({ content: '.pub-stage, .pub-stage .page { pointer-events: auto !important; }' });
  const covered = await page.evaluate(() => {
    const sheet = document.querySelector('.pub-stage .page')!.getBoundingClientRect();
    return [...document.querySelectorAll('.pm-pin')]
      .map((pin) => pin.getBoundingClientRect())
      .map((r) => [r.x + r.width / 2, r.y + r.height / 2])
      .filter(([x, y]) => x > sheet.left && x < sheet.right && y > sheet.top && y < sheet.bottom)
      .map(([x, y]) => document.elementFromPoint(x, y)!.closest('.pm-pin') !== null);
  });
  expect(covered.length).toBeGreaterThan(0);
  expect(covered).not.toContain(true);
});
