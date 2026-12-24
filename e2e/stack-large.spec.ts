import { test, expect, openApp, clickPhotoOnMap } from './app';
import { POINTS } from './fixtures';

// More photos at one spot than the list's cache holds waiting reads.
const MANY = 500;
const points = Array.from({ length: MANY }, (_, i) => ({
  ...POINTS[3],
  id: i + 1,
  rev: `rev${i + 1}`,
  label: `SYN_${String(i + 1).padStart(4, '0')}.jpg`,
}));

test('every row of a very long stack gets its thumbnail when it comes into view', async ({ page }) => {
  await openApp(page, { points, thumbnailDelayMs: 40 });
  await clickPhotoOnMap(page, /SYN_0001/);
  const popover = page.getByRole('dialog', { name: `${MANY} photos at this spot` });
  const rows = popover.getByRole('button');
  await expect(rows).toHaveCount(MANY);
  for (const n of [0, 1, 2, 250, MANY - 1, 0]) {
    await rows.nth(n).scrollIntoViewIfNeeded();
    await expect(rows.nth(n).locator('img'), `row ${n + 1}`).toHaveCount(1, { timeout: 5000 });
  }
});
