import { test, expect, openApp, mapSettled } from './app';

// Greyed controls stay in place and say why (owner, 2026-12-30).

test('a greyed map can be reached by keyboard, says why and cannot be picked', async ({ page }) => {
  await openApp(page, { onlineMaps: 'all' });
  const picker = page.getByRole('combobox', { name: 'Online map' });
  const was = await picker.inputValue();
  await picker.focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('End');
  await expect(page.getByRole('tooltip')).toHaveText('Unset: add your source in Settings.');
  await page.keyboard.press('Enter');
  await expect(picker).toHaveValue(was);
});

test('a greyed Publish control says what to do first', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  const hover = async (name: string) => {
    const control = page.getByRole('combobox', { name });
    await expect(control).toBeDisabled();
    await control.scrollIntoViewIfNeeded();
    const box = (await control.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  };
  await hover('Notes position');
  await expect(page.getByRole('tooltip')).toHaveText('Empty: type a note first.');
  await hover('Place of the print date');
  await expect(page.getByRole('tooltip')).toHaveText('Off: turn on Print date first.');
  // Once it can be used, it says nothing.
  await page.getByLabel('Notes on the map').fill('Synthetic note');
  await page.getByRole('combobox', { name: 'Notes position' }).hover();
  await expect(page.getByRole('tooltip')).toBeHidden();
});

test('the reason a control is greyed can be reached by keyboard', async ({ page }) => {
  await openApp(page);
  await mapSettled(page);
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await page.getByLabel('Notes on the map').focus();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('group', { name: 'Empty: type a note first.' })).toBeFocused();
  await expect(page.getByRole('tooltip')).toHaveText('Empty: type a note first.');
  // Freed, the control takes the focus itself.
  await page.getByLabel('Notes on the map').fill('Synthetic note');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('combobox', { name: 'Notes position' })).toBeFocused();
});
