import { test, expect, openEmptyApp, mapSettled } from './app';
import { googleStandIn } from './google-stand-in';

// The clear frame with Google's credit lies over the frame with its map. In a dark theme it is only
// clear while it keeps a light page's colour scheme.
test('in the dark theme Google’s map shows through the frame laid over it', async ({ page }) => {
  await page.route('https://www.google.com/maps?**', (route) => route.fulfill({
    contentType: 'text/html',
    // A red page stands for Google's map in the lower frame.
    body: `${googleStandIn()}<script>if (window.name === 'pm-live-map') document.body.style.background = 'red';</script>`,
  }));
  await page.addInitScript(() => {
    localStorage.setItem('pm.basemap', 'google');
    localStorage.setItem('pm.theme', 'dark');
  });
  await openEmptyApp(page, { onlineMaps: 'all', points: [] });
  await expect(page.locator('.embed iframe:not(.loading)')).toHaveCount(2);
  await mapSettled(page);
  const box = (await page.locator('.map').boundingBox())!;
  const shot = await page.screenshot({ clip: { x: box.x + box.width / 3, y: box.y + box.height / 3, width: 1, height: 1 } });
  const pixel = await page.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const context = document.createElement('canvas').getContext('2d')!;
    context.drawImage(image, 0, 0);
    return [...context.getImageData(0, 0, 1, 1).data];
  }, shot.toString('base64'));
  expect(pixel.slice(0, 3)).toEqual([255, 0, 0]);
});
