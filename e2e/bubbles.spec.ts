import { test, expect, openApp, clickPhotoOnMap, PIN_MIDDLE } from './app';
import type { Locator } from '@playwright/test';

/** Middle of the pointer minus middle of the target, in px. */
async function offCentre(bubble: Locator, targetX: number) {
  const box = (await bubble.locator('.pm-arrow').boundingBox())!;
  return box.x + box.width / 2 - targetX;
}

const middle = async (l: Locator) => {
  const b = (await l.boundingBox())!;
  return b.x + b.width / 2;
};

test('a tooltip points at the middle of its control, also next to the window edge', async ({ page }) => {
  await openApp(page);
  const publish = page.getByRole('button', { name: 'Publish' });
  await publish.hover();
  const tip = page.getByRole('tooltip');
  await expect(tip).toBeVisible();
  await expect(tip).toHaveAttribute('data-side', 'below');
  expect(Math.abs(await offCentre(tip, await middle(publish)))).toBeLessThan(1);
});

test('the zoom buttons use the app tooltip, beside them', async ({ page }) => {
  await openApp(page);
  const zoom = page.getByRole('button', { name: 'Zoom in' });
  await expect(zoom).not.toHaveAttribute('title');
  await zoom.hover();
  const tip = page.getByRole('tooltip');
  await expect(tip).toHaveText('Zoom in');
  await expect(tip).toHaveAttribute('data-side', 'right');
  const t = (await tip.locator('.pm-arrow').boundingBox())!;
  const z = (await zoom.boundingBox())!;
  expect(Math.abs(t.y + t.height / 2 - (z.y + z.height / 2))).toBeLessThan(1);
});

test("a photo card's pointer aims at its marker", async ({ page }) => {
  await openApp(page);
  // Flies to the photo, so its marker is in the middle of the map.
  await clickPhotoOnMap(page, /SYN_0001/);
  const map = (await page.locator('.maplibregl-canvas').boundingBox())!;
  const x = map.x + map.width / 2;
  await page.mouse.move(x + 60, map.y + map.height / 2 + 60);
  await page.mouse.move(x, map.y + map.height / 2 - PIN_MIDDLE);
  const card = page.locator('.hover');
  await expect(card).toBeVisible();
  expect(Math.abs(await offCentre(card, x))).toBeLessThan(2);
});

test('a switched-off Zoom to drawing still says why', async ({ page }) => {
  const drawing = {
    id: 1, relPath: 'synthetic.dxf', filePresent: true, revision: 'r1', display: 'd1', featureCount: 1,
    units: 'meters', canOverrideUnits: false, visible: true, opacity: 1, bounds: [0, 0, 1, 1],
    controls: [], warnings: [], layers: [], registration: null, knownCrs: null, crsHint: null,
  };
  await openApp(page, { drawings: [drawing] });
  await page.getByRole('button', { name: 'Drawings', exact: true }).click();
  const zoom = page.getByRole('button', { name: 'Zoom to drawing' });
  await expect(zoom).toBeDisabled();
  await zoom.scrollIntoViewIfNeeded();
  const box = (await zoom.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  const tip = page.getByRole('tooltip');
  await expect(tip).toHaveText('Place the drawing and show at least one layer first');
  await page.mouse.move(0, 0);
  await expect(tip).toBeHidden();
});

test('Pin size changes the pins on the map and is kept', async ({ page }) => {
  await openApp(page);
  const picture = page.locator('.pm-pin').first();
  await expect(picture).toBeVisible();
  const width = async () => (await picture.boundingBox())!.width;
  expect(await width()).toBeCloseTo(56, 0);
  const slider = page.getByRole('slider', { name: 'Pin size' });
  await slider.fill('1.4');
  await expect.poll(width).toBeCloseTo(78.4, 0);
  await page.reload();
  await expect(slider).toHaveValue('1.4');
});
