import { test, expect, openApp, calls, mapSettled } from './app';
import type { Page } from '@playwright/test';

const open = (page: Page) => page.getByRole('button', { name: 'Publish', exact: true }).click();
const box = async (page: Page, selector: string) => (await page.locator(selector).boundingBox())!;

test('the live map sits in the page’s map box, and a drag on it moves the page', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  await open(page);
  const preview = page.getByRole('img', { name: 'Preview of the page' });
  await expect(preview).toBeVisible();
  const map = await box(page, '.map-holder');
  const sheet = await box(page, '.sheet');
  // Letter landscape with half-inch margins: the map box is 720 of the sheet's 792 points wide.
  expect(map.width / sheet.width).toBeCloseTo(720 / 792, 2);
  // The height is whole eighths of an inch: 459 of 612 points.
  expect(map.height / sheet.height).toBeCloseTo(459 / 612, 2);

  const before = (await calls(page, 'prepare_print')).length;
  await page.mouse.move(map.x + map.width / 2, map.y + map.height / 2);
  await page.mouse.down();
  await page.mouse.move(map.x + map.width / 2 + 80, map.y + map.height / 2, { steps: 5 });
  await expect(preview).toBeHidden();
  await page.mouse.up();
  await expect.poll(async () => (await calls(page, 'prepare_print')).length).toBeGreaterThan(before);
  await expect(preview).toBeVisible();
});

test('filters stay beside the page, and Cancel puts the map back', async ({ page }) => {
  // A pin's fade-in would draw its text a shade differently in the first picture.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await openApp(page);
  await mapSettled(page);
  const was = await page.locator('.maplibregl-canvas').screenshot();
  await open(page);
  await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeEnabled();
  await page.getByLabel('File name contains').fill('0001');
  await expect
    .poll(async () => ((await calls(page, 'prepare_print')).at(-1) as { request: { photos: unknown[] } }).request.photos.length)
    .toBe(1);
  await expect(page.getByRole('button', { name: /Export originals|Remove from library/ })).toHaveCount(0);
  await page.getByRole('button', { name: 'Clear' }).click();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await mapSettled(page);
  expect((await page.locator('.maplibregl-canvas').screenshot()).equals(was)).toBe(true);
});

test('several areas are placed on a full map, and the Map button leaves Publish', async ({ page }) => {
  await openApp(page);
  await open(page);
  await page.getByRole('button', { name: 'Several areas' }).click();
  await expect(page.getByRole('button', { name: 'Place areas' })).toHaveAttribute('aria-pressed', 'true');
  const map = await box(page, '.map-holder');
  const card = await box(page, '.map-card');
  expect(map.width).toBeCloseTo(card.width, 0);
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('a narrow window keeps the photos behind a button', async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 600 });
  await openApp(page);
  await open(page);
  const search = page.getByLabel('File name contains');
  await expect(search).toBeHidden();
  const button = page.getByRole('button', { name: /Photos and drawings/ });
  await button.click();
  await expect(search).toBeInViewport();
  await button.click();
  await expect(search).toBeHidden();
  await expect(page.getByRole('button', { name: 'Fit all photos' })).toBeInViewport({ ratio: 1 });
});

test('everything that was on the map is on the page when Publish opens', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  // The photo list's "In current view" names what the map shows.
  await page.getByRole('button', { name: 'In current view' }).click();
  const listed = page.getByRole('listbox', { name: 'Photos' }).getByRole('option');
  const before = await listed.count();
  await open(page);
  await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeEnabled();
  await expect(listed).toHaveCount(before);
  expect(await calls(page, 'prepare_print')).toHaveLength(1);
});

test('picking a photo in the list does not zoom the page', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  await open(page);
  await expect(page.getByRole('img', { name: 'Preview of the page' })).toBeVisible();
  const before = (await calls(page, 'prepare_print')).length;
  await page.getByRole('option', { name: /SYN_0001/ }).click();
  await page.waitForTimeout(1500);
  expect((await calls(page, 'prepare_print')).length).toBe(before);
});

test('another page leaves Publish as it was', async ({ page }) => {
  // Four rounds of waiting for the map to hold still: about 21 s alone, over the default 30 s on a slow runner.
  test.setTimeout(75_000);
  await openApp(page);
  await mapSettled(page);
  await open(page);
  const save = page.getByRole('button', { name: 'Save PDF…' });
  await expect(save).toBeEnabled();
  await page.getByRole('textbox', { name: 'Title', exact: true }).fill('Site visit');
  await page.getByRole('button', { name: 'Zoom in' }).click();
  await expect.poll(async () => ((await calls(page, 'prepare_print')).at(-1) as { request: { title: string } }).request.title).toBe('Site visit');
  await mapSettled(page);
  await expect(save).toBeEnabled();
  const made = (await calls(page, 'prepare_print')).length;
  const framed = await page.locator('.maplibregl-canvas').screenshot();

  for (const other of ['Photos', 'Map', 'Settings', 'Help']) {
    await page.getByRole('button', { name: other, exact: true }).click();
    await expect(page.getByRole('dialog', { name: 'Publish map to PDF' })).toBeHidden();
    await open(page);
    await expect(page.getByRole('textbox', { name: 'Title', exact: true })).toHaveValue('Site visit');
    await mapSettled(page);
    await expect(save).toBeEnabled();
    expect((await page.locator('.maplibregl-canvas').screenshot()).equals(framed)).toBe(true);
  }
  // The same page is shown again, not made again.
  expect((await calls(page, 'prepare_print')).length).toBe(made);
});
