import { test, expect, openApp } from './app';

const refused = 'Photos could not be imported: An import is already running.';

test('a failed action leaves a note that can be dismissed', async ({ page }) => {
  await openApp(page, { failures: { import_photos: 'An import is already running.' } });
  await page.getByRole('button', { name: /^Import/ }).click();
  const note = page.getByRole('alert').filter({ hasText: refused });
  await expect(note).toBeVisible();
  await note.getByRole('button', { name: 'Dismiss' }).click();
  await expect(note).toHaveCount(0);
});

test('starting an export clears the note of an earlier failure', async ({ page }) => {
  await openApp(page, { failures: { import_photos: 'An import is already running.' } });
  await page.getByRole('button', { name: /^Import/ }).click();
  await expect(page.getByText(refused)).toBeVisible();
  await page.getByRole('button', { name: /Export originals/ }).click();
  await page.getByRole('button', { name: 'Choose folder…' }).click();
  await expect(page.getByText(refused)).toHaveCount(0);
});
