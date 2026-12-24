import { test, expect, openApp, exportFromPhotos } from './app';
import type { Locator } from '@playwright/test';

// The Windows V1 run at 1000 x 720 found the date boxes cut to "mm/dd/y" and the import result
// covering the map's zoom buttons. Chromium is not WebView2, so these check the layout rules, not
// how a native date box draws.
test.use({ viewport: { width: 1000, height: 720 } });

async function box(l: Locator) {
  const b = await l.boundingBox();
  expect(b).not.toBeNull();
  return b!;
}

test('each date box keeps room for a whole date in a narrow window', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: 'More filters' }).click();
  const rem = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).fontSize));
  for (const name of ['From', 'To']) {
    const b = await box(page.getByLabel(name, { exact: true }));
    expect(b.width).toBeGreaterThanOrEqual(8.5 * rem - 1);
  }
});

test('a panel over the top of the map leaves the zoom buttons uncovered', async ({ page }) => {
  await openApp(page);
  const zoom = await box(page.locator('.maplibregl-ctrl-top-left .maplibregl-ctrl-group').first());
  // Export starts on the Photos page; its panel stays up when the person goes back to the map.
  await exportFromPhotos(page);
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await expect(page.getByText(/Copy the original files of 6 photos/)).toBeVisible();
  const panel = await box(page.locator('.panel', { has: page.getByText(/Copy the original files/) }).first());
  const apart =
    panel.x >= zoom.x + zoom.width ||
    panel.x + panel.width <= zoom.x ||
    panel.y >= zoom.y + zoom.height ||
    panel.y + panel.height <= zoom.y;
  expect(apart, `panel ${JSON.stringify(panel)} zoom ${JSON.stringify(zoom)}`).toBe(true);
});

test('the note about a stopped export leaves the filters on screen and opens whole at 960 x 600', async ({ page }) => {
  // The Mac V1 run (#245) saw this note cut off mid-sentence, and a thin sliver at 960 x 600.
  await page.setViewportSize({ width: 960, height: 600 });
  await openApp(page, {
    interruptedExport: { folder: '/Volumes/Card/Out', checked: 'done', possibleLeftovers: ['.pm-export-9-1-0.part'] },
  });
  const note = page.locator('.interrupted');
  await expect(note).toBeVisible();
  // Closed, it must not push the controls at the top of the photo panel away.
  await expect(page.getByRole('button', { name: 'More filters' })).toBeInViewport();
  await expect(page.getByRole('button', { name: 'All', exact: true })).toBeInViewport({ ratio: 1 });
  const head = page.locator('.list-head');
  expect(await head.evaluate((el) => el.clientHeight)).toBeGreaterThanOrEqual(200);
  await head.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(page.getByText(/of 6 shown/)).toBeInViewport({ ratio: 1 });
  await head.evaluate((el) => (el.scrollTop = 0));
  await page.getByRole('button', { name: 'Show details' }).click();
  const fits = await note.evaluate((el) => {
    const card = el.closest('.list-card')!.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    const inside = [...el.querySelectorAll('p, li, button')].every((c) => {
      const b = c.getBoundingClientRect();
      return b.height > 0 && b.top >= card.top - 0.5 && b.bottom <= card.bottom + 0.5;
    });
    return { inside, scrolls: el.scrollHeight > el.clientHeight + 1, height: r.height };
  });
  expect(fits.inside, JSON.stringify(fits)).toBe(true);
  expect(fits.scrolls).toBe(false);
  await expect(page.getByRole('button', { name: 'Dismiss' })).toBeInViewport();
});

test('the paper name stays readable on the publish panel in a 960 x 600 window', async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 600 });
  await openApp(page);
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  const paper = page.getByLabel('Paper');
  await expect(paper).toBeVisible();
  const rem = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).fontSize));
  expect((await box(paper)).width).toBeGreaterThanOrEqual(10 * rem);
});

for (const size of [{ width: 960, height: 600 }, { width: 1083, height: 683 }]) {
  test(`the selected photo shows whole with its name and Flag at ${size.width} x ${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await openApp(page);
    await page.getByRole('option', { name: /SYN_0001/ }).click();
    const card = page.locator('.list-card');
    for (const part of [card.locator('.preview'), card.locator('.sel-label'), card.getByRole('button', { name: 'Flag' })]) {
      await expect(part).toBeInViewport({ ratio: 1 });
    }
    expect((await box(card.locator('.preview'))).height).toBeGreaterThanOrEqual(72);
    // The list still shows at least three whole rows.
    expect((await box(card.getByRole('listbox'))).height).toBeGreaterThanOrEqual(3 * 44);
  });
}

test('an area’s name is not cut in the publish settings column', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const area = { id: 1, setId: 1, name: 'North loading yard', extent: { west: -82.34, south: 29.64, east: -82.3, north: 29.66 }, paper: 'letter', landscape: true, margin: '0.5in', scale: null, included: true, revision: 1 };
  await openApp(page, { printSets: [{ id: 1, name: 'Site sheets', areas: [area] }] });
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await page.getByRole('button', { name: 'Several areas' }).click();
  const name = page.getByRole('button', { name: '1. North loading yard' });
  await expect(name).toBeVisible();
  expect(await name.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
});
