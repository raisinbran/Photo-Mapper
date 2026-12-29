import { test, expect, openApp, clickPhotoOnMap, mapSettled } from './app';

test('clicking a pin lists its photos and leaves the map where it is', async ({ page }) => {
  await openApp(page);
  const list = page.getByRole('listbox', { name: 'Photos' });
  const rows = list.getByRole('option');
  await expect(rows).toHaveCount(6);
  await mapSettled(page);
  const pins = () => page.locator('.pm-pin:not(.leaving)').evaluateAll((all) => all.map((e) => (e as HTMLElement).style.transform).sort());
  const before = await pins();
  // Points 4 and 5 share one spot, so their pin counts two.
  const two = (await page.locator('.pm-pin:not(.leaving)', { hasText: '2' }).boundingBox())!;
  await page.mouse.click(two.x + two.width / 2, two.y + 8);
  await expect(page.getByText('2 photos at this pin')).toBeVisible();
  await expect(rows).toHaveCount(2);
  await expect(page.locator('.sel-label')).toHaveText(/SYN_000[45]/);
  await page.waitForTimeout(800);
  expect(await pins()).toEqual(before);
  await page.getByRole('button', { name: 'All photos' }).click();
  await expect(rows).toHaveCount(6);
  await expect(page.getByText('at this pin')).toHaveCount(0);
});

test('a click on the bare map brings the whole list back', async ({ page }) => {
  await openApp(page);
  const rows = page.getByRole('listbox', { name: 'Photos' }).getByRole('option');
  await clickPhotoOnMap(page, /SYN_0004/);
  await expect(rows).toHaveCount(2);
  const map = (await page.locator('.maplibregl-canvas').boundingBox())!;
  await page.mouse.click(map.x + 60, map.y + map.height - 90);
  await expect(rows).toHaveCount(6);
});

test('the rows shrink away and grow back when a pin narrows the list', async ({ page }) => {
  await openApp(page);
  const rows = page.getByRole('listbox', { name: 'Photos' }).getByRole('option');
  await expect(rows).toHaveCount(6);
  await mapSettled(page);
  const running = () => page.locator('.viewport .row').evaluateAll((all) => all.filter((e) => e.getAnimations().length > 0).length);
  expect(await running()).toBe(0);
  await clickPhotoOnMap(page, /SYN_0004/);
  await expect.poll(running, { intervals: [20] }).toBeGreaterThan(0);
  await expect(rows).toHaveCount(2);
  await page.getByRole('button', { name: 'All photos' }).click();
  await expect.poll(running, { intervals: [20] }).toBeGreaterThan(0);
  await expect(rows).toHaveCount(6);
});

test('double-clicking a pin zooms in', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  const pin = page.locator('.pm-pin:not(.leaving)').first();
  const spread = () => page.locator('.pm-pin:not(.leaving)').evaluateAll((all) => {
    const x = all.map((e) => e.getBoundingClientRect().x);
    return Math.max(...x) - Math.min(...x);
  });
  const before = await spread();
  const box = (await pin.boundingBox())!;
  await page.mouse.dblclick(box.x + box.width / 2, box.y + 8);
  await expect.poll(async () => {
    const gone = (await page.locator('.pm-pin:not(.leaving)').count()) === 1;
    return gone || (await spread()) > before * 2;
  }).toBe(true);
});

test('the preview opens the photo large over the map, and arrows and Escape work', async ({ page }) => {
  await openApp(page);
  await clickPhotoOnMap(page, /SYN_0004/);
  const first = await page.locator('.sel-label').textContent();
  await page.getByRole('button', { name: `View ${first} larger` }).click();
  const viewer = page.getByRole('dialog', { name: first! });
  await expect(viewer).toBeVisible();
  const card = (await page.locator('.map-card').boundingBox())!;
  expect((await viewer.boundingBox())!.width).toBeGreaterThan(card.width - 40);
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('.sel-label')).not.toHaveText(first!);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByText('2 photos at this pin')).toBeVisible();
});

test('the pins work from the keyboard', async ({ page }) => {
  await openApp(page);
  const rows = page.getByRole('listbox', { name: 'Photos' }).getByRole('option');
  await mapSettled(page);
  // One tab stop among the pins, moved by the arrows.
  const stop = page.locator('.pm-pin[tabindex="0"]');
  await expect(stop).toHaveCount(1);
  await stop.focus();
  const shared = page.getByRole('button', { name: /^2 photos at a pin/ });
  for (let i = 0; i < 6 && !(await shared.evaluate((e) => e === document.activeElement)); i++) await page.keyboard.press('ArrowRight');
  await expect(shared).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(rows).toHaveCount(2);
  await expect(shared).toBeFocused();
  const pins = () => page.locator('.pm-pin:not(.leaving)').count();
  const before = await pins();
  await page.keyboard.press('Shift+Enter');
  await expect.poll(pins).toBeLessThan(before);
});
