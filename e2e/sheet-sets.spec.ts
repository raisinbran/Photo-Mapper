import { test, expect, openApp, calls } from './app';

const view = {
  title: 'North site',
  basemap: 'usgs',
  imagery: true,
  filters: { camera: '', from: '', to: '', undated: 'hide', tags: [], search: 'SYN_000', area: null },
  items: {
    count: true,
    dateRange: false,
    printDate: true,
    revised: '',
    caption: '',
    notes: '',
    corner: 'topLeft',
    logos: ['off', 'off', 'off'],
    logoSize: 'medium',
    places: { count: 'left', dateRange: 'left', printed: 'right', revised: 'left' },
    pictures: true,
    photoPages: false,
    highlightStyle: 'off',
    highlightSide: 'right',
    keepClear: true,
    highlights: [],
    highlightSpots: [],
  },
};

test('a sheet set brings back its title and filters, and keeps a change', async ({ page }) => {
  await openApp(page, { printSets: [{ id: 1, name: 'Site sheets', project: null, view, areas: [] }] });
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await page.getByRole('button', { name: 'Several areas' }).click();
  await expect(page.getByLabel('Sheet set')).toHaveValue('1');
  await expect(page.getByPlaceholder('Search file names')).toHaveValue('SYN_000');
  await page.waitForTimeout(900);
  expect(await calls(page, 'save_print_set_view')).toHaveLength(0);

  await page.getByPlaceholder('Search file names').fill('SYN_0001');
  await expect.poll(async () => (await calls(page, 'save_print_set_view')).length).toBe(1);
  const [sent] = (await calls(page, 'save_print_set_view')) as { id: number; view: typeof view }[];
  expect(sent.id).toBe(1);
  expect(sent.view).toEqual({ ...view, filters: { ...view.filters, search: 'SYN_0001' } });
});

test('taking a sheet set out of its project also lifts the project filter', async ({ page }) => {
  await openApp(page, {
    groups: [{ id: 7, kind: 'project', name: 'North', photoIds: [1] }],
    printSets: [{ id: 1, name: 'Site sheets', project: null, view: null, areas: [] }],
  });
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await page.getByRole('button', { name: 'Several areas' }).click();
  const ofSet = page.getByRole('combobox', { name: 'Project' }).filter({ hasText: 'No project' });
  await ofSet.selectOption('7');
  await expect(page.getByRole('button', { name: 'More filters (1 on)' })).toBeVisible();
  await ofSet.selectOption('');
  await expect(page.getByRole('button', { name: 'More filters', exact: true })).toBeVisible();
});
