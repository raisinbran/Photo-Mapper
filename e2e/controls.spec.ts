import { test, expect, openApp } from './app';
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
    const online = page.getByRole('switch', { name: 'Show an online map under my photos' });
    await expect(online).toHaveCSS('appearance', 'none');
    await expect(online).toHaveCSS('width', '34px');
    await page.screenshot({ path: `test-results/controls-settings-${theme}.png` });
  });
}
