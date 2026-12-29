import { test, expect, openApp, calls } from './app';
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

const open = (page: Page) => page.getByRole('button', { name: 'Photos', exact: true }).click();

/** Tiles wholly inside the grid's box. */
const tilesInSight = (page: Page) =>
  page.getByRole('listbox', { name: 'All photos' }).evaluate((box) => {
    const b = box.getBoundingClientRect();
    return [...box.querySelectorAll('[role=option]')].filter((r) => {
      const a = r.getBoundingClientRect();
      return a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
    }).length;
  });

for (const [width, height, least] of [
  [1280, 800, 16],
  [960, 600, 9],
] as const) {
  test(`1,000 photos at ${width}x${height}: a grid of pictures, nothing sticks out`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await openApp(page, { points: many });
    await open(page);
    const tiles = page.getByRole('listbox', { name: 'All photos' }).getByRole('option');
    await expect(tiles.first().locator('img')).toBeVisible();
    expect(await tilesInSight(page)).toBeGreaterThanOrEqual(least);
    // Only the rows near the view are built.
    expect(await tiles.count()).toBeLessThan(100);
    await tiles.first().click();
    await tiles.nth(2).click({ modifiers: ['Shift'] });
    await expect(page.getByText('3 selected')).toBeVisible();
    const wide = await page.evaluate(() => document.documentElement.scrollWidth);
    expect(wide).toBeLessThanOrEqual(width);
    for (const button of await page.locator('.photos button:visible').all()) {
      const box = (await button.boundingBox())!;
      expect(box.x + box.width, await button.innerText()).toBeLessThanOrEqual(width);
    }
    await page.screenshot({ path: `test-results/photos-${width}.png` });
  });
}

for (const [width, height] of [
  [1280, 800],
  [960, 600],
] as const) {
  test(`a search keeps the search box usable at ${width}x${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await openApp(page, { points: many });
    await open(page);
    const search = page.getByRole('searchbox', { name: 'File name contains' });
    await search.fill('002');
    await expect(page.locator('.photos').getByText(/ of 1,000/)).toBeVisible();
    expect((await search.boundingBox())!.width).toBeGreaterThanOrEqual(150);
    // Each button keeps its label on one line.
    for (const name of [/^More filters/, /^Clear$/]) {
      const button = page.locator('.photos').getByRole('button', { name });
      expect((await button.boundingBox())!.height).toBeLessThanOrEqual(32);
    }
    await page.screenshot({ path: `test-results/photos-search-${width}.png` });
  });
}

test('the More menu closes on Escape and when something else is opened', async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 600 });
  await openApp(page);
  await open(page);
  await page.getByRole('button', { name: 'Select all' }).click();
  const more = page.getByRole('button', { name: 'More ▾' });
  const exportButton = page.getByRole('button', { name: /Export originals/ });
  await more.click();
  await expect(exportButton).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(exportButton).toBeHidden();
  await more.click();
  await page.getByRole('button', { name: /^Add to/ }).click();
  await expect(exportButton).toBeHidden();
  await page.keyboard.press('Escape');
  // Remove asks inside the menu, so choosing it keeps the menu open.
  await more.click();
  await page.getByRole('button', { name: 'Remove…' }).click();
  await expect(page.getByText('Remove 6 photos from the library?')).toBeVisible();
});

test('Add to and More are never open together from the keyboard', async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 600 });
  await openApp(page);
  await open(page);
  await page.getByRole('button', { name: 'Select all' }).click();
  const menu = page.getByRole('group', { name: 'Add to', exact: true });
  const exportButton = page.getByRole('button', { name: /Export originals/ });
  await page.getByRole('button', { name: /^Add to/ }).press('Enter');
  await expect(menu).toBeVisible();
  await page.getByRole('button', { name: 'More ▾' }).press('Enter');
  await expect(exportButton).toBeVisible();
  await expect(menu).toBeHidden();
  await page.getByRole('button', { name: /^Add to/ }).press('Enter');
  await expect(menu).toBeVisible();
  await expect(exportButton).toBeHidden();
});

test('the Remove question closes when Add to opens beside it', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openApp(page);
  await open(page);
  await page.getByRole('button', { name: 'Select all' }).click();
  const question = page.getByText('Remove 6 photos from the library?');
  await page.getByRole('button', { name: 'Remove…' }).click();
  await expect(question).toBeVisible();
  await page.getByRole('button', { name: /^Add to/ }).click();
  await expect(page.getByRole('group', { name: 'Add to', exact: true })).toBeVisible();
  await expect(question).toBeHidden();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Remove…' }).press('Enter');
  await expect(question).toBeVisible();
  await page.getByRole('button', { name: /^Add to/ }).press('Enter');
  await expect(question).toBeHidden();
});

test('every picture in a large window loads, though reads are slow', async ({ page }) => {
  await page.setViewportSize({ width: 2560, height: 1440 });
  await openApp(page, { points: many, thumbnailDelayMs: 40 });
  await open(page);
  const tiles = page.getByRole('listbox', { name: 'All photos' }).getByRole('option');
  await expect(tiles.first()).toBeVisible();
  await expect.poll(async () => (await tiles.count()) - (await tiles.locator('img').count()), { timeout: 15_000 }).toBe(0);
});

test('selected photos are exported and flagged; a filter drops what it hides from the selection', async ({ page }) => {
  await openApp(page);
  await open(page);
  const list = page.getByRole('listbox', { name: 'All photos' });
  await list.focus();
  await page.keyboard.press('Control+a');
  await expect(page.getByText('6 selected')).toBeVisible();
  await page.getByRole('button', { name: 'Flag', exact: true }).first().click();
  await expect.poll(async () => (await calls(page, 'set_flag')).length).toBe(6);
  await page.getByRole('searchbox', { name: 'File name contains' }).fill('0002');
  await expect(page.getByText('1 selected')).toBeVisible();
  await page.getByRole('button', { name: /Export originals \(1\)/ }).click();
  await expect(page.getByRole('button', { name: /Choose folder|Cancel|Close/ }).first()).toBeVisible();
});

test('Show on map leaves the page with that photo selected', async ({ page }) => {
  await openApp(page);
  await open(page);
  await page.getByRole('option', { name: /SYN_0003/ }).click();
  await page.getByRole('button', { name: 'Show on map' }).click();
  await expect(page.getByRole('option', { name: /SYN_0003/ })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('button', { name: 'Map', exact: true })).toHaveAttribute('aria-current', 'page');
});

test('a click selects and deselects, Escape puts everything down, and a double click shows the photo large', async ({ page }) => {
  await openApp(page);
  await open(page);
  const tiles = page.getByRole('listbox', { name: 'All photos' }).getByRole('option');
  await tiles.first().click();
  await expect(page.getByText('1 selected')).toBeVisible();
  await page.waitForTimeout(600);
  await tiles.first().click();
  await expect(page.getByText('1 selected')).toBeHidden();
  await page.getByRole('button', { name: 'Select all' }).click();
  await page.getByRole('button', { name: 'Clear selection' }).hover();
  await expect(page.getByRole('tooltip')).toHaveText('Clear selection (Esc)');
  await page.keyboard.press('Escape');
  await expect(page.getByText('6 selected')).toBeHidden();
  await tiles.nth(1).dblclick();
  const viewer = page.getByRole('dialog', { name: 'SYN_0002.jpg' });
  await expect(viewer).toBeVisible();
  await expect.poll(() => calls(page, 'photo_view')).toEqual([{ id: 2 }]);
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('dialog', { name: 'SYN_0003.jpg' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page.getByText('1 selected')).toBeVisible();
});

test('coming back to Photos finds it as it was left, with its pictures already there', async ({ page }) => {
  await openApp(page);
  await open(page);
  const tiles = page.getByRole('listbox', { name: 'All photos' }).getByRole('option');
  await expect(tiles.locator('img')).toHaveCount(6);
  await tiles.first().click();
  const pictures = () => tiles.locator('img').evaluateAll((all) => all.map((i) => (i as HTMLImageElement).src));
  const before = await pictures();
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await expect(tiles.first()).toBeHidden();
  await open(page);
  // Read at once, with no waiting: the same pictures, not new ones.
  expect(await pictures()).toEqual(before);
  await expect(page.getByText('1 selected')).toBeVisible();
});
