import { test, expect, openApp, calls } from './app';

// Google's page is stood in for by one that paints nothing but a colour. These check the order and
// timing of the page a print's pictures are taken of, and that the app stays in use meanwhile.

test('the view for a print loads pages ahead, unseen, and shows each one alone once it has had time to draw', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: '<body style="margin:0;background:#246">' }));
  await page.goto('/google-view.html');
  type View = { pmShow: (map: string, shots: { lng: number; lat: number; zoom: number }[]) => boolean | 'hidden' };
  const shot = (i: number) => ({ lng: -82 + i * 0.1, lat: 29.65, zoom: 16 });
  const show = (ids: number[]) => page.evaluate((s) => (window as unknown as View).pmShow('google', s), ids.map(shot));
  const state = () =>
    page.locator('iframe').evaluateAll((els) =>
      (els as HTMLIFrameElement[]).map((f) => ({ lng: Number(new URL(f.src).searchParams.get('ll')!.split(',')[1]), seen: f.style.opacity === '1', name: f.name })),
    );

  const start = Date.now();
  expect(await show([0, 1, 2])).toBe(false);
  expect(await state()).toHaveLength(3);
  expect((await state()).filter((f) => f.seen)).toHaveLength(0);
  await expect.poll(() => show([0, 1, 2]), { intervals: [50] }).toBe(true);
  expect(Date.now() - start).toBeGreaterThanOrEqual(1890);
  let seen = (await state()).filter((f) => f.seen);
  expect(seen).toHaveLength(1);
  expect(seen[0].lng).toBeCloseTo(shot(0).lng, 2);
  // A print's pages keep Google's controls: only a page named "pm-live" has them hidden.
  expect(seen[0].name).toBe('');

  // Covered or minimized, the view draws nothing: its picture is not offered until it is back and
  // has had its time to draw again.
  const cover = (hidden: boolean) =>
    page.evaluate((h) => {
      Object.defineProperty(document, 'hidden', { get: () => h, configurable: true });
      document.dispatchEvent(new Event('visibilitychange'));
    }, hidden);
  await cover(true);
  expect(await show([0, 1, 2])).toBe('hidden');
  await cover(false);
  const back = Date.now();
  await expect.poll(() => show([0, 1, 2]), { intervals: [50] }).toBe(true);
  expect(Date.now() - back).toBeGreaterThanOrEqual(1890);

  // The next one has had its time to draw already, so only needs to be on screen a moment.
  const next = Date.now();
  await expect.poll(() => show([1, 2, 3]), { intervals: [50] }).toBe(true);
  expect(Date.now() - next).toBeLessThan(1500);
  const after = await state();
  expect(after).toHaveLength(3);
  seen = after.filter((f) => f.seen);
  expect(seen).toHaveLength(1);
  expect(seen[0].lng).toBeCloseTo(shot(1).lng, 2);
});

test('the app stays in use while pictures of Google’s map are taken', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: '' }));
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
  await openApp(page, { onlineMaps: 'all', failures: { prepare_print: 'captured' } });
  await page.evaluate(() => {
    const pm = (window as unknown as { __pm: { googlePages: unknown[]; googleShowMs: number } }).__pm;
    pm.googlePages = Array.from({ length: 40 }, () => ({ west: -82, east: -81.999, north: 29.651, south: 29.65, width: 100, height: 100 }));
    pm.googleShowMs = 200;
  });
  await page.getByRole('button', { name: 'Publish' }).click();
  const note = page.getByRole('status').filter({ hasText: /Capturing .*Google/ });
  await expect(note).toBeVisible();
  await expect(page.getByRole('dialog', { name: 'Publish map to PDF' })).toBeVisible();
  // Leaving Publish ends the capture and closes the view.
  await page.getByRole('button', { name: 'Map', exact: true }).click();
  await expect(note).toBeHidden();
  await expect.poll(async () => (await calls(page, 'end_google_print')).length).toBeGreaterThan(0);
});

test('a capture for several areas is left like any other, with Cancel', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) => route.fulfill({ contentType: 'text/html', body: '' }));
  await page.addInitScript(() => localStorage.setItem('pm.basemap', 'google'));
  const area = { id: 1, setId: 1, revision: 1, name: 'Sheet', extent: { west: -82, east: -81.999, north: 29.651, south: 29.65 }, paper: 'letter', landscape: true, margin: 36, scale: null, included: true };
  await openApp(page, { onlineMaps: 'all', printSets: [{ id: 1, name: 'Site sheets', project: null, view: null, areas: [area] }] });
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await page.getByRole('button', { name: 'Several areas' }).click();
  await page.evaluate(() => {
    const pm = (window as unknown as { __pm: { googlePages: unknown[]; googleShowMs: number } }).__pm;
    pm.googlePages = Array.from({ length: 40 }, () => ({ west: -82, east: -81.999, north: 29.651, south: 29.65, width: 100, height: 100 }));
    pm.googleShowMs = 200;
  });
  const note = page.getByRole('status').filter({ hasText: /Capturing .*Google/ });
  await expect(note).toBeHidden();
  await page.getByRole('button', { name: /^Preview \d*/ }).click();
  await expect(note).toBeVisible();
  // The bar fills as the pictures are taken.
  const bar = page.getByRole('progressbar', { name: 'Making the pages' });
  await expect.poll(async () => Number(await bar.getAttribute('aria-valuenow'))).toBeGreaterThan(3);
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(note).toBeHidden();
  expect(await calls(page, 'prepare_publish')).toHaveLength(0);
});
