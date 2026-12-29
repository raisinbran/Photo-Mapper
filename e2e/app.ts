import { test as base, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { POINTS, type MockOptions } from './fixtures';

const MOCK = readFileSync(new URL('./tauri-mock.js', import.meta.url), 'utf8').trim();

type PmWindow = { __pm: { calls: { cmd: string; args: Record<string, unknown> }[]; unmocked: string[] } };

/** Opens the app with the mocked bridge installed first. */
export async function openApp(page: Page, options: MockOptions = {}) {
  await openEmptyApp(page, options);
  await expect(page.getByRole('listbox', { name: 'Photos' }).getByRole('option').first()).toBeVisible();
}

/** The same, without waiting for a photo to be listed. */
export async function openEmptyApp(page: Page, options: MockOptions = {}) {
  const opts = { points: POINTS, ...options };
  await page.addInitScript(`(${MOCK})(${JSON.stringify(opts)})`);
  await page.goto('/');
}

export const calls = (page: Page, cmd: string) =>
  page.evaluate((c) => (window as unknown as PmWindow).__pm.calls.filter((x) => x.cmd === c).map((x) => x.args), cmd);

export const test = base.extend<{ page: Page }>({
  page: async ({ page }, use) => {
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.stack ?? e.message));
    // On an endless effect Svelte logs which effects ran; printed so a failed run names them.
    const effects: string[] = [];
    page.on('console', (m) => {
      if (m.text().includes('effect')) effects.push(m.text());
    });
    await use(page);
    const unmocked = await page.evaluate(() => (window as unknown as PmWindow).__pm?.unmocked ?? []);
    expect(unmocked, 'commands the mock does not answer').toEqual([]);
    if (errors.length && effects.length) console.log(effects.join('\n'));
    expect(errors, 'uncaught page errors').toEqual([]);
  },
});
export { expect };

/** Opens the Photos page, selects everything listed there and starts an export of it. */
export async function exportFromPhotos(page: Page) {
  await page.getByRole('button', { name: 'Photos', exact: true }).click();
  await page.getByRole('button', { name: 'Select all' }).click();
  // In a narrow window the button is behind More.
  const more = page.getByRole('button', { name: /^More ▾/ });
  if (await more.isVisible()) await more.click();
  await page.getByRole('button', { name: /Export originals/ }).click();
}

/** Waits until the map stops moving: it looks the same in three pictures 500 ms apart. */
export async function mapSettled(page: Page) {
  const map = page.locator('.maplibregl-canvas');
  let last = await map.screenshot();
  let still = 0;
  await expect(async () => {
    await page.waitForTimeout(500);
    const now = await map.screenshot();
    still = now.equals(last) ? still + 1 : 0;
    last = now;
    expect(still, 'map still moving').toBeGreaterThanOrEqual(3);
  }).toPass({ timeout: 30_000 });
}

/** How far above its spot the middle of a pin's picture is, at size 1. */
export const PIN_MIDDLE = 38;

/** Flies the map to a listed photo (Enter on its row) and clicks the map centre, where it lands. */
export async function clickPhotoOnMap(page: Page, label: RegExp) {
  const row = page.getByRole('listbox', { name: 'Photos' }).getByRole('option', { name: label });
  const map = page.locator('.maplibregl-canvas');
  await mapSettled(page);
  const before = await map.screenshot();
  await row.click();
  await row.press('Enter');
  // The flight starts a moment after Enter; settling before it starts would click the old view.
  await expect.poll(async () => (await map.screenshot()).equals(before), { timeout: 15_000 }).toBe(false);
  await mapSettled(page);
  const box = (await page.locator('.maplibregl-canvas').boundingBox())!;
  // The pin stands on the spot, so its picture is just above the centre.
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2 - PIN_MIDDLE);
}
