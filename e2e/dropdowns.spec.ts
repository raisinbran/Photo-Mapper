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

const drawing = {
  id: 1, rootId: 1, relPath: 'SYN_site.dxf', sizeBytes: 1000, filePresent: true, stale: false, units: 'unitless',
  canOverrideUnits: true, featureCount: 4, bounds: null, warnings: [], visible: true, opacity: 1, layers: [], controls: [],
  registration: null, catalog: null, crsHint: null,
};

test('the drawing unit dropdown looks like the other dropdowns', async ({ page }) => {
  await openApp(page, { drawings: [drawing] });
  const look = (el: Element) => {
    const s = getComputedStyle(el);
    return [s.height, s.borderTopWidth, s.borderTopColor, s.borderTopLeftRadius, s.paddingLeft, s.backgroundColor];
  };
  await page.getByRole('button', { name: 'Photos', exact: true }).click();
  const sort = await page.locator('.photos').getByRole('combobox', { name: 'Sort' }).evaluate(look);
  await page.getByRole('button', { name: 'Drawings', exact: true }).click();
  const unit = page.getByRole('combobox', { name: 'DXF unit override' });
  expect(await unit.evaluate(look)).toEqual(sort);
  await page.screenshot({ path: 'test-results/drawing-unit.png' });
});
