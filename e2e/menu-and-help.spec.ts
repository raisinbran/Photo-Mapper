import { test, expect, openApp } from './app';

const NAMES = ['Map', 'Photos', 'Drawings', 'Publish', 'Settings', 'Help'];

test('the menu shrinks and opens without any button moving, and remembers it', async ({ page }) => {
  await openApp(page);
  const menu = page.getByRole('navigation', { name: 'Main' });
  const corners = async (toggle: string) =>
    Promise.all(
      [...NAMES, toggle].map(async (name) => {
        const b = (await menu.getByRole('button', { name, exact: true }).boundingBox())!;
        return [name === toggle ? 'toggle' : name, b.x, b.y];
      }),
    );
  const open = await corners('Collapse menu');
  const wide = (await menu.boundingBox())!.width;
  await menu.getByRole('button', { name: 'Collapse menu' }).click();
  expect(await corners('Expand menu')).toEqual(open);
  // The width eases to its new size, so it is read once it has arrived.
  await expect.poll(async () => (await menu.boundingBox())!.width).toBeLessThan(wide / 2);
  await menu.getByRole('button', { name: 'Photos', exact: true }).hover();
  await expect(page.getByRole('tooltip')).toContainText('Photos:');
  await page.reload();
  await expect(menu.getByRole('button', { name: 'Expand menu' })).toBeVisible();
});

test('a narrow window shrinks the menu by itself', async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 700 });
  await openApp(page);
  await expect(page.getByRole('button', { name: 'Expand menu' })).toBeDisabled();
});

test('Help shows the manual, with the bug report details under About', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: 'Help', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Help', level: 1 })).toBeVisible();
  await page.getByRole('navigation', { name: 'Help chapters' }).getByRole('button', { name: 'About' }).click();
  await page.getByText('Details for bug reports', { exact: true }).click();
  await expect(page.getByRole('button', { name: 'Copy details' })).toBeVisible();
});

for (const name of ['Photos', 'Map']) {
  test(`picking ${name} during a speed test is not undone when it ends`, async ({ page }) => {
    await openApp(page);
    await page.getByRole('button', { name: 'Help', exact: true }).click();
    await page.getByText('Details for bug reports', { exact: true }).click();
    await page.getByRole('button', { name: 'Run 5-second test' }).click();
    const pick = page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: name, exact: true });
    await pick.click();
    // Longer than the test itself; the result being ready shows that it has ended.
    await page.waitForTimeout(7000);
    await expect(pick).toHaveAttribute('aria-current', 'page');
    await page.getByRole('button', { name: 'Help', exact: true }).click();
    await expect(page.getByText(/frames: median/)).toBeVisible();
  });
}
