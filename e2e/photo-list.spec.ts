import { test, expect, openApp, calls, mapSettled } from './app';
import { POINTS } from './fixtures';
import type { Page } from '@playwright/test';

const many = Array.from({ length: 1000 }, (_, i) => ({
  ...POINTS[0],
  id: i + 1,
  label: `SYN_${String(i + 1).padStart(4, '0')}.jpg`,
  lon: -82.4 + (i % 40) * 0.004,
  lat: 29.6 + Math.floor(i / 40) * 0.004,
  rev: `rev${i + 1}`,
}));

/** Rows that are wholly inside the list's box. */
const rowsInSight = (page: Page) =>
  page.getByRole('listbox').evaluate((box) => {
    const b = box.getBoundingClientRect();
    return [...box.querySelectorAll('[role=option]')].filter((r) => {
      const a = r.getBoundingClientRect();
      return a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
    }).length;
  });

test('with 1,000 photos the list keeps most of its column, with pictures', async ({ page }) => {
  // Settling a map of 1,000 photos takes most of the usual 30 seconds on CI.
  test.slow();
  await page.setViewportSize({ width: 1280, height: 800 });
  await openApp(page, { points: many });
  await mapSettled(page);
  await expect(page.getByRole('listbox').getByRole('option').first().locator('img')).toBeVisible();
  expect(await rowsInSight(page)).toBeGreaterThanOrEqual(10);
  await page.screenshot({ path: 'test-results/list-map.png' });
});

test('one photo can be switched off the page and back on', async ({ page }) => {
  // Settling a map of 1,000 photos takes most of the usual 30 seconds on CI.
  test.slow();
  await page.setViewportSize({ width: 1280, height: 800 });
  await openApp(page, { points: many });
  await mapSettled(page);
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  const printed = async () =>
    // Undefined until the first call, so that the poll waits for it instead of failing.
    ((await calls(page, 'prepare_print')).at(-1) as { request: { photos: unknown[] } } | undefined)?.request.photos.length;
  await expect.poll(printed).toBe(1000);
  await page.getByRole('checkbox', { name: 'Show SYN_0001.jpg on the page' }).click();
  await expect.poll(printed).toBe(999);
  await expect(page.getByText('1 switched off.')).toBeVisible();
  // The keyboard way: Space on the selected row.
  await page.getByRole('listbox').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Space');
  await expect.poll(printed).toBe(998);
  await expect(page.getByRole('option', { name: /SYN_0002/ })).toHaveAttribute('aria-checked', 'false');
  await page.screenshot({ path: 'test-results/list-publish.png' });
  await page.getByRole('button', { name: 'Select all', exact: true }).click();
  await expect.poll(printed).toBe(1000);
});
