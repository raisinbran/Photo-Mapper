import { test, expect, openApp, calls, mapSettled } from './app';

test('the publish panel shows the page as it opens and follows the settings and the map', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  const preview = page.getByRole('img', { name: 'Preview of the page' });
  const save = page.getByRole('button', { name: 'Save PDF…' });
  await expect(preview).toBeVisible();
  await expect(save).toBeEnabled();
  expect(await calls(page, 'prepare_print')).toHaveLength(1);

  await page.getByLabel('Title', { exact: true }).fill('North site');
  await expect(save).toBeDisabled();
  await expect(save).toBeEnabled();
  await page.getByLabel('Portrait').check();
  await expect.poll(async () => (await calls(page, 'prepare_print')).length).toBe(3);
  await expect(save).toBeEnabled();
  const b = (await preview.boundingBox())!;
  expect(b.height).toBeGreaterThan(b.width);

  await page.getByRole('button', { name: 'Zoom in' }).click();
  await expect.poll(async () => (await calls(page, 'prepare_print')).length).toBe(4);
  const sent = (await calls(page, 'prepare_print')) as { request: { title: string; extent: { west: number; east: number } } }[];
  expect(sent[3].request.title).toBe('North site');
  const width = (i: number) => sent[i].request.extent.east - sent[i].request.extent.west;
  expect(width(3)).toBeLessThan(width(2));

  await save.click();
  await expect(page.getByText('Saved map.pdf.')).toBeVisible();
  expect(await calls(page, 'save_print')).toEqual([{ token: 4 }]);
});

for (const [width, height] of [[1280, 800], [960, 600]]) {
  test(`settings, preview and Save all fit the publish panel at ${width} x ${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await openApp(page);
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    const preview = page.getByRole('img', { name: 'Preview of the page' });
    await expect(preview).toBeInViewport({ ratio: 1 });
    await expect(page.getByLabel('Paper')).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeInViewport({ ratio: 1 });
    // Every setting is shown (owner, 2026-12-29), so the panel scrolls to its last one.
    const last = page.getByLabel('Notes on the map');
    await last.scrollIntoViewIfNeeded();
    await expect(last).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole('button', { name: 'Save PDF…' })).toBeInViewport({ ratio: 1 });
    if (process.env.PM_SHOTS) await page.screenshot({ path: `${process.env.PM_SHOTS}/panel-${width}.png` });
  });
}
