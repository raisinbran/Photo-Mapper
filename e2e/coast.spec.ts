import { test, expect, openApp, calls } from './app';

test('where the aerial photos are empty the map shows their zoom 8 picture, only for that map', async ({ page }) => {
  await openApp(page, { tiles: 'coast' });
  const map = page.locator('.maplibregl-canvas');
  /** The colour drawn near the map's top right corner, clear of the pins and controls. */
  const corner = async () => {
    const box = (await map.boundingBox())!;
    const shot = await page.screenshot({ clip: { x: box.x + box.width - 60, y: box.y + 40, width: 1, height: 1 } });
    return page.evaluate(async (data) => {
      const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
      const ink = new OffscreenCanvas(1, 1).getContext('2d')!;
      ink.drawImage(image, 0, 0);
      return Array.from(ink.getImageData(0, 0, 1, 1).data.slice(0, 3));
    }, shot.toString('base64'));
  };
  await expect.poll(corner).toEqual([0, 0, 255]);
  // The photos frame the map well past zoom 8, so the detail asked for is deeper than the picture.
  const asked = (await calls(page, 'online_tile')) as { source: string; z: number }[];
  expect(asked.some((t) => t.z > 9)).toBe(true);
  expect(asked.some((t) => t.z === 8)).toBe(true);

  const type = page.getByRole('combobox', { name: 'Online map' });
  await type.selectOption('eox2016');
  await expect.poll(corner).not.toEqual([0, 0, 255]);
  await type.selectOption('usgs');
  await expect.poll(corner).toEqual([0, 0, 255]);
});
