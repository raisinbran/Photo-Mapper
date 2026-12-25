import { test, expect, openApp } from './app';

test('a dropdown opens straight under its button, by mouse and by keyboard', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: 'Photos', exact: true }).click();
  const select = page.locator('.photos').getByRole('combobox', { name: 'Sort' });
  await select.click();
  const list = page.getByRole('listbox', { name: 'Sort' });
  await expect(list).toBeVisible();
  // The tick is drawn, and is not part of the chosen item's name.
  await expect(list.getByRole('option', { name: 'Order added', exact: true })).toHaveAttribute('aria-selected', 'true');
  const button = (await select.boundingBox())!;
  const box = (await list.boundingBox())!;
  expect(Math.abs(box.x - button.x)).toBeLessThanOrEqual(1);
  expect(box.y).toBeGreaterThanOrEqual(button.y + button.height);
  await page.screenshot({ path: 'test-results/dropdown.png' });
  await list.getByRole('option', { name: 'File name, Z to A' }).click();
  await expect(list).toBeHidden();
  await expect(select).toHaveValue('name-desc');
  await expect(page.getByRole('listbox', { name: 'All photos' }).getByRole('option').first()).toContainText('SYN_0006');

  await select.press('ArrowDown');
  await page.keyboard.press('Home');
  await page.keyboard.press('Enter');
  await expect(select).toHaveValue('added');
  await expect(select).toBeFocused();
});

test('Escape closes a dropdown and leaves the photos selected', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: 'Photos', exact: true }).click();
  await page.getByRole('button', { name: 'Select all' }).click();
  await page.locator('.photos').getByRole('combobox', { name: 'Sort' }).click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('listbox', { name: 'Sort' })).toBeHidden();
  await expect(page.getByText('6 selected')).toBeVisible();
});
