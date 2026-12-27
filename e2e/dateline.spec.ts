import { test, expect, openApp, calls, mapSettled } from './app';
import type { FixturePoint } from './fixtures';

// Synthetic points: two either side of the 180° meridian, about 11 km apart.
const at = (id: number, lon: number): FixturePoint => ({
  id, label: `SYN_${id}.jpg`, lon, lat: -16.85, flagged: false, missing: false, rev: `rev${id}`, camera: null, taken: null,
});

type Sent = { request: { extent: { west: number; east: number }; photos: unknown[] } }[];

test('photos either side of the 180° meridian are framed together, at start and by Fit all photos', async ({ page }) => {
  await openApp(page, { points: [at(1, -179.95), at(2, 179.95)] });
  await mapSettled(page);
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  const sent = async () => (await calls(page, 'prepare_print')) as Sent;
  const lastSpan = async () => {
    const e = (await sent()).at(-1)?.request.extent;
    // The page holds the meridian and both photos, and is nowhere near the whole world.
    return e && e.west < 179.95 && e.east > 180.05 ? e.east - e.west : Infinity;
  };
  await expect.poll(lastSpan).toBeLessThan(2);

  await page.getByRole('button', { name: 'Zoom out' }).click();
  await page.getByRole('button', { name: 'Zoom out' }).click();
  await expect.poll(lastSpan).toBeGreaterThan(0.3);
  const out = await lastSpan();
  await page.getByRole('button', { name: 'Fit all photos' }).click();
  await expect.poll(lastSpan).toBeLessThan(out);
  expect((await sent()).at(-1)!.request.photos).toHaveLength(2);
});
