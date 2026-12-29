import { test, expect, openApp, calls } from './app';

test('loads the synthetic library into the list and the map', async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole('heading', { name: 'Photos' })).toBeVisible();
  await expect(page.getByRole('listbox', { name: 'Photos' }).getByRole('option')).toHaveCount(6);
  await expect(page.getByText('6 of 6 shown')).toBeVisible();
  // One photo has no location: listed, but it cannot be drawn.
  await expect(page.getByText(/1 .*no (usable )?location/i).first()).toBeVisible();
  await expect(page.getByRole('region', { name: 'Map of photos' })).toBeVisible();
  // The map's canvas exists only if WebGL started.
  await expect(page.locator('.maplibregl-canvas')).toBeVisible();
});

test('the name search narrows the list and Clear restores it', async ({ page }) => {
  await openApp(page);
  await page.getByLabel('File name contains').fill('0003');
  await expect(page.getByRole('listbox', { name: 'Photos' }).getByRole('option')).toHaveCount(1);
  await expect(page.getByText('1 of 6 shown')).toBeVisible();
  await page.getByRole('button', { name: 'Clear', exact: true }).click();
  await expect(page.getByRole('listbox', { name: 'Photos' }).getByRole('option')).toHaveCount(6);
  await expect(page.getByLabel('File name contains')).toBeFocused();
});

test('camera and date filters combine, and "No date" decides about undated photos', async ({ page }) => {
  const rows = page.getByRole('listbox', { name: 'Photos' }).getByRole('option');
  await openApp(page);
  await page.getByRole('button', { name: 'More filters' }).click();
  await page.getByRole('combobox', { name: /^Camera/ }).selectOption('Synthetic Cam B');
  await expect(rows).toHaveCount(3); // 3, 4 and the undated 5
  await page.getByLabel('From', { exact: true }).fill('2024/04/11');
  await expect(rows).toHaveCount(1); // a date range hides undated photos by default
  await page.getByLabel('No date').selectOption('include');
  await expect(rows).toHaveCount(2);
  await page.getByLabel('No date').selectOption('only');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('SYN_0005');
  await expect(page.getByRole('button', { name: /More filters \(\d+ on\)/ })).toBeVisible();
});

test('flagging a photo saves through the bridge', async ({ page }) => {
  await openApp(page);
  await page.getByRole('listbox', { name: 'Photos' }).getByRole('option').first().click();
  await page.getByRole('button', { name: 'Flag', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Flagged' })).toBeVisible();
  expect(await calls(page, 'set_flag')).toEqual([{ source: 'photos', id: 1, flagged: true }]);
});

test('an unreadable library shows the error and no list', async ({ page }) => {
  await openApp(page, { failures: { app_info: 'disk unreadable' } }).catch(() => undefined);
  await expect(page.getByRole('alert')).toContainText('The library could not be opened: disk unreadable');
  await expect(page.getByRole('listbox', { name: 'Photos' }).getByRole('option')).toHaveCount(0);
  // Nothing else explains the empty map, so this note has no Dismiss button.
  await expect(page.getByRole('alert').getByRole('button', { name: 'Dismiss' })).toHaveCount(0);
});
