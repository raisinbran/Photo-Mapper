import type { Page } from '@playwright/test';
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
  await expect(page.getByRole('button', { name: 'This pin' })).toHaveAttribute('aria-pressed', 'true');
  await expect(rows).toHaveCount(2);
  await expect(page.locator('.sel-label')).toHaveText(/SYN_000[45]/);
  await page.waitForTimeout(800);
  expect(await pins()).toEqual(before);
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await expect(rows).toHaveCount(6);
  await expect(page.getByRole('button', { name: 'This pin' })).toHaveAttribute('aria-disabled', 'true');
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
  await page.getByRole('button', { name: 'All', exact: true }).click();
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
  // The view eases open from 96%, so its size is read once it has finished.
  await expect.poll(async () => (await viewer.boundingBox())!.width).toBeGreaterThan(card.width - 40);
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('.sel-label')).not.toHaveText(first!);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'This pin' })).toHaveAttribute('aria-pressed', 'true');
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

async function panFocusedPinOffscreen(page: Page, edge: 'left' | 'right') {
  await openApp(page);
  await mapSettled(page);
  const stop = page.locator('.pm-pin[tabindex="0"]');
  await expect(stop).toHaveCount(1);
  const map = (await page.locator('.maplibregl-canvas').boundingBox())!;
  const retained = await page.evaluateHandle((edge) => {
    const pins = Array.from(document.querySelectorAll<HTMLElement>('.pm-pin:not(.leaving)'));
    pins.sort((a, b) => a.getBoundingClientRect().right - b.getBoundingClientRect().right);
    return pins[edge === 'left' ? 0 : pins.length - 1];
  }, edge);
  const right = await retained.evaluate((pin) => pin.getBoundingClientRect().right);
  // Move the chosen pin just past the left edge, within the margin that keeps it drawn.
  let left = right - map.x + 4;
  while (left > 0) {
    const by = Math.min(left, map.width - 120);
    await page.mouse.move(map.x + map.width - 60, map.y + map.height - 90);
    await page.mouse.down();
    // A mouse press can move focus to the canvas. Focus the pin before the final pan.
    if (by === left) {
      await retained.evaluate((pin) => pin.focus({ preventScroll: true }));
      expect(await retained.evaluate((pin) => pin === document.activeElement)).toBe(true);
    }
    await page.mouse.move(map.x + map.width - 60 - by, map.y + map.height - 90, { steps: 10 });
    await page.waitForTimeout(250);
    await page.mouse.up();
    left -= by;
  }
  await mapSettled(page);
  expect(await retained.evaluate((pin) => pin.isConnected && !pin.classList.contains('leaving'))).toBe(true);
  expect(await retained.evaluate((pin) => pin.getBoundingClientRect().right)).toBeLessThan(map.x);
  expect(await retained.evaluate((pin) => pin.tabIndex)).toBe(-1);
  return stop;
}

test('Tab reaches no pin that is off screen and a retained pin loses focus', async ({ page }) => {
  const stop = await panFocusedPinOffscreen(page, 'right');
  await expect(stop).toHaveCount(0);
  await expect(page.locator('.pm-pin:focus')).toHaveCount(0);
});

test('a retained offscreen pin hands focus to the visible tab stop', async ({ page }) => {
  const stop = await panFocusedPinOffscreen(page, 'left');
  await expect(stop).toHaveCount(1);
  await expect(stop).toBeFocused();
});

test('a pin that goes while focused does not take focus back later', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  await page.locator('.pm-pin[tabindex="0"]').focus();
  const map = (await page.locator('.maplibregl-canvas').boundingBox())!;
  // The wheel zooms in on an empty corner and leaves focus where it is, until no pin is left.
  await page.mouse.move(map.x + 40, map.y + map.height - 90);
  await expect
    .poll(async () => {
      await page.mouse.wheel(0, -600);
      return page.locator('.pm-pin:not(.leaving)').count();
    })
    .toBe(0);
  await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('.pm-pin'))).toBe(false);
  const elsewhere = page.getByRole('button', { name: 'In current view' });
  await elsewhere.focus();
  await page.mouse.move(map.x + 40, map.y + map.height - 90);
  await expect
    .poll(async () => {
      await page.mouse.wheel(0, 600);
      return page.locator('.pm-pin:not(.leaving)').count();
    })
    .toBeGreaterThan(0);
  await mapSettled(page);
  await expect(elsewhere).toBeFocused();
});

test('a click on bare ground puts the picked pin down', async ({ page }) => {
  await openApp(page);
  await clickPhotoOnMap(page, /SYN_0004/);
  await expect(page.locator('.pm-pin.selected')).toHaveCount(1);
  const map = (await page.locator('.maplibregl-canvas').boundingBox())!;
  await page.mouse.click(map.x + 60, map.y + map.height - 90);
  await expect(page.locator('.pm-pin.selected')).toHaveCount(0);
});

test('the preview toggles the large view, a click outside closes it and the list swaps its photo', async ({ page }) => {
  await openApp(page);
  await clickPhotoOnMap(page, /SYN_0004/);
  const first = await page.locator('.sel-label').textContent();
  const open = page.getByRole('button', { name: `View ${first} larger` });
  await open.click();
  await expect(page.getByRole('dialog')).toBeVisible();
  // Another photo in the list shows in the large view.
  await page.getByRole('listbox', { name: 'Photos' }).getByRole('option').last().click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.locator('.sel-label')).not.toHaveText(first!);
  await page.getByRole('button', { name: /^View .* larger$/ }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.getByRole('button', { name: /^View .* larger$/ }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.getByRole('heading', { name: 'Photos' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('the greyed This pin tab can be reached by keyboard and says why', async ({ page }) => {
  await openApp(page);
  const tab = page.getByRole('button', { name: 'This pin' });
  await tab.focus();
  await expect(tab).toBeFocused();
  await expect(page.getByRole('tooltip')).toHaveText('Unavailable: pick a pin on the map first.');
  await expect(tab).toHaveAttribute('aria-describedby', 'pm-tooltip');
});

test('a viewer zoom button keeps its bubble and description current as it reaches its limit', async ({ page }) => {
  await openApp(page);
  await clickPhotoOnMap(page, /SYN_0004/);
  await page.getByRole('button', { name: /^View .* larger$/ }).click();
  const tip = page.getByRole('tooltip');
  for (const [name, limit, action] of [
    ['Zoom in', 'Unavailable: already at the largest zoom.', 'Zoom in (+)'],
    ['Zoom out', 'Unavailable: the whole photo is already showing.', 'Zoom out (−)'],
  ] as const) {
    const button = page.getByRole('dialog').getByRole('button', { name });
    await button.focus();
    await page.keyboard.press('Tab');
    await page.keyboard.press('Shift+Tab');
    await expect(button).toBeFocused();
    await expect(tip).toHaveText(action);
    // Pressed from the keyboard until it can go no further, with focus staying on it.
    for (let i = 0; i < 12 && (await button.getAttribute('aria-disabled')) !== 'true'; i++) await page.keyboard.press('Enter');
    await expect(button).toBeFocused();
    await expect(button).toHaveAttribute('aria-disabled', 'true');
    await expect(tip).toHaveText(limit);
    await expect(button).toHaveAttribute('aria-describedby', 'pm-tooltip');
  }
});
