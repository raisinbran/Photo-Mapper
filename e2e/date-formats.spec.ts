import { test, expect, openApp } from './app';

test('the two date formats are chosen in Settings, and date boxes use them', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const library = page.getByLabel('Date format on the Map and Photos pages');
  await expect(library).toHaveValue('YYYY/MM/DD');
  await expect(page.getByLabel('Date format on the Publish page and PDFs')).toHaveValue('YYYY/MM/DD');
  await library.selectOption('MM/DD/YY');
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await page.getByRole('button', { name: 'More filters' }).click();
  const from = page.getByLabel('From', { exact: true });
  await expect(from).toHaveAttribute('placeholder', 'MM/DD/YY');
  await from.fill('04/11/24');
  await expect(from).toHaveValue('04/11/24');
  await expect(page.getByRole('listbox', { name: 'Photos' }).getByRole('option')).not.toHaveCount(6);
});
