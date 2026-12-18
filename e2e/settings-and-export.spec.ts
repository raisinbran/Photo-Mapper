import { test, expect, openApp, calls } from './app';

test('Settings opens, shows online maps off, and the theme choice applies', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: 'Settings' }).click();
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
  await expect(page.getByLabel('Show an online map under my photos')).not.toBeChecked();
  await page.getByLabel('Theme').selectOption('dark');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  // Nothing may have asked an online service for anything while it was off.
  expect(await calls(page, 'online_tile')).toEqual([]);
});

test('export previews the folder, lists conflicts, and copies the listed photos', async ({ page }) => {
  await openApp(page, {
    exportConflicts: [{ id: 2, name: 'SYN_0002.jpg', kind: 'different', existingBytes: 2048, newBytes: 4096 }],
  });
  await page.getByRole('button', { name: /Export originals \(6\)/ }).click();
  await expect(page.getByText('Copy the original files of 6 photos to a folder you choose.')).toBeVisible();
  await page.getByRole('button', { name: 'Choose folder…' }).click();
  await expect(page.getByText('1 file in the folder has the same name but different contents:')).toBeVisible();
  await expect(page.locator('.conflicts').getByText('SYN_0002.jpg')).toBeVisible();
  // Keep both is a choice the person makes; the mock records what the app sent.
  await page.getByLabel(/Keep both/).check();
  await page.getByRole('button', { name: 'Export', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Dismiss' })).toBeVisible();
  const [sent] = await calls(page, 'export_photos');
  expect(sent).toMatchObject({ ids: [1, 2, 3, 4, 5, 6], onConflict: 'rename' });
});

test('export covers only the photos the filters leave listed', async ({ page }) => {
  await openApp(page);
  await page.getByLabel('File name contains').fill('0001');
  await page.getByRole('button', { name: /Export originals \(1\)/ }).click();
  await page.getByRole('button', { name: 'Choose folder…' }).click();
  await expect(page.getByText('1 new file will be copied.')).toBeVisible();
  const [sent] = await calls(page, 'export_preview');
  expect(sent).toEqual({ ids: [1] });
  // The copy itself must get the same filtered list, not only the preview.
  await page.getByRole('button', { name: 'Export', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Dismiss' })).toBeVisible();
  expect(await calls(page, 'export_photos')).toMatchObject([{ ids: [1], onConflict: 'skip' }]);
});
