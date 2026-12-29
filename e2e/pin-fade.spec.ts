import { test, expect, openApp, mapSettled } from './app';

test('a pin that joins another fades out where it stands, and its count fades across', async ({ page }) => {
  // Waiting for the map to settle five times takes most of the usual 30 seconds.
  test.slow();
  await openApp(page);
  await mapSettled(page);
  // Each frame, the opacity of any pin on its way out.
  await page.evaluate(() => {
    const w = window as unknown as { __fades: number[]; __counts?: number };
    w.__fades = [];
    new MutationObserver((changes) => {
      for (const change of changes) for (const node of change.addedNodes) if (node instanceof Element && node.matches('.pm-pin-count')) w.__counts = (w.__counts ?? 0) + 1;
    }).observe(document.body, { childList: true, subtree: true });
    // Only pins seen fully drawn first count, so a new pin still fading in cannot pass for one going.
    const drawn = new WeakSet<Element>();
    const sample = () => {
      for (const pin of document.querySelectorAll('.pm-pin')) {
        const opacity = Number(getComputedStyle(pin.firstElementChild!).opacity) * Number(getComputedStyle(pin).opacity);
        if (!pin.classList.contains('leaving')) {
          if (opacity === 1) drawn.add(pin);
        } else if (drawn.has(pin)) w.__fades.push(opacity);
      }
      requestAnimationFrame(sample);
    };
    sample();
  });
  const before = await page.locator('.pm-pin').count();
  const map = page.locator('.maplibregl-canvas');
  await map.focus();
  for (let i = 0; i < 4; i++) {
    await map.press('-');
    await mapSettled(page);
  }
  await expect.poll(() => page.locator('.pm-pin').count()).toBeLessThan(before);
  await expect(page.locator('.pm-pin.leaving')).toHaveCount(0);
  const fades = await page.evaluate(() => (window as unknown as { __fades: number[] }).__fades);
  expect(fades.some((o) => o > 0.1 && o < 0.9)).toBe(true);
  // A count that changed came in as a new element, which fades in by its own animation.
  expect(await page.evaluate(() => (window as unknown as { __counts?: number }).__counts ?? 0)).toBeGreaterThan(0);
});
