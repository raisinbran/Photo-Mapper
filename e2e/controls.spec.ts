import { test, expect, openApp } from './app';
import { POINTS } from './fixtures';
import type { Locator } from '@playwright/test';

const look = (l: Locator) =>
  l.evaluate((e) => {
    const s = getComputedStyle(e);
    return `${s.backgroundImage} ${s.backgroundColor} ${s.filter}`;
  });

for (const theme of ['light', 'dark'] as const) {
  test(`buttons answer the pointer and settings are switches (${theme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: theme });
    await openApp(page);
    for (const name of ['Photos', 'Zoom in']) {
      const button = page.getByRole('button', { name, exact: true }).first();
      await page.mouse.move(0, 0);
      const idle = await look(button);
      await button.hover();
      await expect.poll(() => look(button)).not.toBe(idle);
      const hovered = await look(button);
      await page.mouse.down();
      await expect.poll(() => look(button)).not.toBe(hovered);
      // Let go off the button, so nothing is clicked.
      await page.mouse.move(0, 0);
      await page.mouse.up();
    }
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const online = page.getByRole('switch', { name: 'Enable online maps' });
    await expect(online).toHaveCSS('appearance', 'none');
    await expect(online).toHaveCSS('width', '34px');
    await page.screenshot({ path: `test-results/controls-settings-${theme}.png` });
  });
}

const many = Array.from({ length: 200 }, (_, i) => ({ ...POINTS[0], id: i + 1, label: `SYN_${i + 1}.jpg`, rev: `rev${i + 1}` }));

test('every main menu button says what it does', async ({ page }) => {
  await openApp(page);
  const menu = page.getByRole('navigation', { name: 'Main' });
  for (const name of ['Map', 'Photos', 'Drawings', 'Publish']) {
    await menu.getByRole('button', { name, exact: true }).hover();
    await expect(page.locator('.pm-tooltip.open')).toHaveText(/\S+ \S+/);
  }
  // Settings and Help need none while their names show.
  for (const name of ['Settings', 'Help']) {
    await page.mouse.move(0, 0);
    await menu.getByRole('button', { name, exact: true }).hover();
    await expect(page.locator('.pm-tooltip.open')).toHaveCount(0);
  }
});

test('a list shows its scroll bar while the pointer is anywhere in its card', async ({ page }) => {
  await openApp(page, { points: many });
  const list = page.getByRole('listbox', { name: 'Photos' });
  await page.mouse.move(0, 0);
  await expect(list).not.toHaveAttribute('data-scroll-bar');
  // The card's title, well above the list.
  await page.getByRole('heading', { name: 'Photos' }).hover();
  await expect(list).toHaveAttribute('data-scroll-bar');
  await page.screenshot({ path: 'test-results/controls-scroll-bar.png' });
  await page.getByRole('button', { name: 'Map', exact: true }).hover();
  await expect(list).not.toHaveAttribute('data-scroll-bar');
});

test('every map button on the Publish page has a tooltip', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  for (const name of ['Zoom out', 'Zoom in', 'Fit all photos', 'Turn the page left', 'Turn the page right', 'North up']) {
    await page.mouse.move(0, 0);
    await page.locator('.pub-tools').getByRole('button', { name }).hover();
    await expect(page.locator('.pm-tooltip.open'), name).toBeVisible();
  }
  await page.locator('.pub-tools').screenshot({ path: 'test-results/controls-publish-tools.png' });
});
