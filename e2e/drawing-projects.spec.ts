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

const placed = (id: number, relPath: string) => ({
  ...drawing, id, relPath, registration: { origin: [0, 0], a: [1, 0], b: [0, 1], scale: 1, rotationDeg: 0, residualsM: [0, 0], rmsM: 0, maxM: 0, redundant: 0 }, revision: `r${id}`, display: `d${id}`,
});

test('Publish waits for the drawings of a newly chosen project', async ({ page }) => {
  await openApp(page, {
    drawings: [placed(1, 'A_site.dxf'), placed(2, 'B_site.dxf')],
    groups: [
      { id: 5, kind: 'project' as const, name: 'Bridge', photoIds: [], drawingIds: [2] },
      { id: 6, kind: 'project' as const, name: 'Harbour', photoIds: [], drawingIds: [1] },
    ],
  });
  const publish = page.getByRole('button', { name: 'Publish', exact: true });
  // Start on A's project, so B's drawing is not loaded yet.
  await page.getByRole('button', { name: 'More filters' }).click();
  await page.getByLabel('Project').selectOption({ label: 'Harbour' });
  await expect(publish).toBeEnabled();
  // Hold the geometry of B's drawing, then choose B's project.
  await page.evaluate(() => {
    const w = window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: { id?: number }) => Promise<unknown> }; __release: () => void };
    const real = w.__TAURI_INTERNALS__.invoke.bind(w.__TAURI_INTERNALS__);
    const gate = new Promise<void>((r) => (w.__release = r));
    w.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
      if (cmd === 'drawing_map_geometry' && args?.id === 2) await gate;
      return real(cmd, args);
    };
  });
  await page.getByLabel('Project').selectOption({ label: 'Bridge' });
  await expect(publish).toBeDisabled();
  await page.evaluate(() => (window as unknown as { __release: () => void }).__release());
  await expect(publish).toBeEnabled();
});

test('a saved change whose reload fails says the boxes may be out of date', async ({ page }) => {
  await openApp(page, { drawings: [drawing], groups });
  await page.getByRole('button', { name: 'Drawings', exact: true }).click();
  await page.getByText(/^Projects \(0\)/).click();
  // The write will work; the reload after it will not.
  await page.evaluate(() => {
    const w = window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } };
    const real = w.__TAURI_INTERNALS__.invoke.bind(w.__TAURI_INTERNALS__);
    w.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
      if (cmd === 'list_groups') throw 'offline';
      return real(cmd, args);
    };
  });
  const box = page.getByRole('switch', { name: 'Bridge' });
  await box.evaluate((el: HTMLInputElement) => el.click());
  const note = page.getByRole('alert').filter({ hasText: 'The change was saved, but the list of projects could not be reloaded' });
  await expect(note).toBeVisible();
  await expect(box).not.toBeChecked();
});

const placedTwo = {
  drawings: [placed(1, 'A_site.dxf'), placed(2, 'B_site.dxf')],
  groups: [
    { id: 5, kind: 'project' as const, name: 'Bridge', photoIds: [], drawingIds: [2] },
    { id: 6, kind: 'project' as const, name: 'Harbour', photoIds: [], drawingIds: [1] },
  ],
};
const failOn = (page: import('@playwright/test').Page, cmd: string) =>
  page.evaluate((c) => {
    const w = window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> }; __fail: Set<string> };
    if (!w.__fail) {
      w.__fail = new Set();
      const real = w.__TAURI_INTERNALS__.invoke.bind(w.__TAURI_INTERNALS__);
      w.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (w.__fail.has(cmd)) throw 'offline';
        return real(cmd, args);
      };
    }
    w.__fail.add(c);
  }, cmd);
const healed = (page: import('@playwright/test').Page, cmd: string) =>
  page.evaluate((c) => (window as unknown as { __fail: Set<string> }).__fail.delete(c), cmd);

test('Publish stays off after a saved change whose project reload failed, and comes back once it reloads', async ({ page }) => {
  await openApp(page, placedTwo);
  const publish = page.getByRole('button', { name: 'Publish', exact: true });
  await expect(publish).toBeEnabled();
  await page.getByRole('button', { name: 'Drawings', exact: true }).click();
  await page.getByText(/^Projects \(1\)/).first().click();
  await failOn(page, 'list_groups');
  await page.getByRole('switch', { name: 'Bridge' }).first().evaluate((el: HTMLInputElement) => el.click());
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await expect(publish).toBeDisabled();
  await healed(page, 'list_groups');
  // Leaving and coming back reads the projects again.
  await page.getByRole('button', { name: 'Drawings', exact: true }).click();
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await expect(publish).toBeEnabled();
});

test('Publish stays off when the drawing list cannot be read after choosing a project', async ({ page }) => {
  await openApp(page, placedTwo);
  const publish = page.getByRole('button', { name: 'Publish', exact: true });
  await expect(publish).toBeEnabled();
  await failOn(page, 'list_drawings');
  await page.getByRole('button', { name: 'More filters' }).click();
  await page.getByLabel('Project').selectOption({ label: 'Bridge' });
  await expect(publish).toBeDisabled();
  // The map keeps its last drawings, and says they may be out of date.
  await expect(page.getByText('the drawings on the map may be out of date')).toBeVisible();
  await healed(page, 'list_drawings');
  await page.getByRole('button', { name: 'Drawings', exact: true }).click();
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await expect(publish).toBeEnabled();
});

test('Publish stays off while the project list is being read after a saved change', async ({ page }) => {
  await openApp(page, placedTwo);
  const publish = page.getByRole('button', { name: 'Publish', exact: true });
  await expect(publish).toBeEnabled();
  await page.getByRole('button', { name: 'Drawings', exact: true }).click();
  await page.getByText(/^Projects \(1\)/).first().click();
  // The write will work; the read after it is held.
  await page.evaluate(() => {
    const w = window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> }; __release: () => void };
    const real = w.__TAURI_INTERNALS__.invoke.bind(w.__TAURI_INTERNALS__);
    const gate = new Promise<void>((r) => (w.__release = r));
    w.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
      if (cmd === 'list_groups') await gate;
      return real(cmd, args);
    };
  });
  await page.getByRole('switch', { name: 'Bridge' }).first().evaluate((el: HTMLInputElement) => el.click());
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await expect(publish).toBeDisabled();
  await page.evaluate(() => (window as unknown as { __release: () => void }).__release());
  await expect(publish).toBeEnabled();
});
