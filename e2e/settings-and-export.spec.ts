import { test, expect, openApp, calls, exportFromPhotos } from './app';

test('Settings opens, shows online maps on by default, and the theme choice applies', async ({ page }) => {
  await openApp(page);
  await expect.poll(async () => (await calls(page, 'online_tile')).length).toBeGreaterThan(0);
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
  await expect(page.getByLabel('Show an online map under my photos')).toBeChecked();
  await page.getByLabel('Theme').selectOption('dark');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
});

test('with online maps turned off, nothing asks a map service and Settings shows it off', async ({ page }) => {
  await openApp(page, { onlineMaps: 'off' });
  await expect(page.getByText('Online map is off')).toBeVisible();
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByLabel('Show an online map under my photos')).not.toBeChecked();
  expect(await calls(page, 'online_tile')).toEqual([]);
});

test('export previews the folder, lists conflicts, and copies the listed photos', async ({ page }) => {
  await openApp(page, {
    exportConflicts: [{ id: 2, name: 'SYN_0002.jpg', kind: 'different', existingBytes: 2048, newBytes: 4096 }],
  });
  await exportFromPhotos(page);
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

test('export covers only the photos the filters leave selected', async ({ page }) => {
  await openApp(page);
  await page.getByLabel('File name contains').fill('0001');
  await exportFromPhotos(page);
  await page.getByRole('button', { name: 'Choose folder…' }).click();
  await expect(page.getByText('1 file will be copied.')).toBeVisible();
  const [sent] = await calls(page, 'export_preview');
  expect(sent).toEqual({ ids: [1] });
  // The copy itself must get the same filtered list, not only the preview.
  await page.getByRole('button', { name: 'Export', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Dismiss' })).toBeVisible();
  expect(await calls(page, 'export_photos')).toMatchObject([{ ids: [1], onConflict: 'skip' }]);
});
