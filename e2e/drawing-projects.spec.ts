import { test, expect, openApp } from './app';

const drawing = {
  id: 1, rootId: 1, relPath: 'SYN_site.dxf', sizeBytes: 1000, filePresent: true, stale: false, units: 'meters',
  canOverrideUnits: false, featureCount: 4, bounds: null, warnings: [], visible: true, opacity: 1, layers: [], controls: [],
  registration: null, catalog: null, crsHint: null,
};
const groups = [{ id: 5, kind: 'project' as const, name: 'Bridge', photoIds: [] }];

test('a failed project change says so and leaves the box as saved', async ({ page }) => {
  await openApp(page, { drawings: [drawing], groups, failures: { set_project_drawings: 'Not saved.' } });
  await page.getByRole('button', { name: 'Drawings', exact: true }).click();
  await page.getByText(/^Projects \(0\)/).click();
  const box = page.getByRole('switch', { name: 'Bridge' });
  await box.evaluate((el: HTMLInputElement) => el.click());
  const note = page.getByRole('alert').filter({ hasText: 'The project was not changed' });
  await expect(note).toBeVisible();
  await expect(box).not.toBeChecked();
});
