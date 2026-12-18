import { test as base, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { POINTS, type MockOptions } from './fixtures';

const MOCK = readFileSync(new URL('./tauri-mock.js', import.meta.url), 'utf8').trim();

type PmWindow = { __pm: { calls: { cmd: string; args: Record<string, unknown> }[]; unmocked: string[] } };

/** Opens the app with the mocked bridge installed first. */
export async function openApp(page: Page, options: MockOptions = {}) {
  const opts = { points: POINTS, ...options };
  await page.addInitScript(`(${MOCK})(${JSON.stringify(opts)})`);
  await page.goto('/');
  await expect(page.getByRole('listbox', { name: 'Photos' }).getByRole('option').first()).toBeVisible();
}

export const calls = (page: Page, cmd: string) =>
  page.evaluate((c) => (window as unknown as PmWindow).__pm.calls.filter((x) => x.cmd === c).map((x) => x.args), cmd);

export const test = base.extend<{ page: Page }>({
  page: async ({ page }, use) => {
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await use(page);
    const unmocked = await page.evaluate(() => (window as unknown as PmWindow).__pm?.unmocked ?? []);
    expect(unmocked, 'commands the mock does not answer').toEqual([]);
    expect(errors, 'uncaught page errors').toEqual([]);
  },
});
export { expect };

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
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}
