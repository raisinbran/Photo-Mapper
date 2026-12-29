import { test, expect, openApp, mapSettled } from './app';
import { POINTS } from './fixtures';

// Two photos about 70 m apart, one north of the other, so its pin is partly behind the other's.
const [south, north] = [
  { ...POINTS[0], lon: -100, lat: 40 },
  { ...POINTS[1], lon: -100, lat: 40.00065 },
];

test('pointing at a pin behind another brings it forward, and a click selects it with no card', async ({ page }) => {
  await openApp(page, { points: [south, north] });
  const pins = page.locator('.pm-pin');
  await expect(pins).toHaveCount(2);
  await mapSettled(page);
  const [a, b] = [(await pins.nth(0).boundingBox())!, (await pins.nth(1).boundingBox())!];
  const [front, back] = a.y > b.y ? [a, b] : [b, a];
  // The two pictures overlap, or the test would show nothing.
  expect(front.y - back.y).toBeGreaterThan(10);
  expect(front.y - back.y).toBeLessThan(45);
  const shared = { x: front.x + front.width / 2, y: front.y + 5 };
  // Which pin takes the mouse at a place: 'back' is the one higher on screen.
  const at = (p: { x: number; y: number }) =>
    page.evaluate(({ x, y }) => {
      const hit = document.elementFromPoint(x, y)?.closest('.pm-pin');
      const tops = [...document.querySelectorAll('.pm-pin')].map((el) => el.getBoundingClientRect().top);
      return hit ? (hit.getBoundingClientRect().top < Math.max(...tops) - 5 ? 'back' : 'front') : null;
    }, p);
  expect(await at(shared)).toBe('front');
  // Point at the part of the back pin that shows.
  const bare = { x: back.x + back.width / 2, y: back.y + 6 };
  await page.mouse.move(bare.x, bare.y);
  await expect.poll(() => at(shared)).toBe('back');
  const shadows = () => page.evaluate(() => [...document.querySelectorAll('.pm-pin')].map((el) => getComputedStyle(el).filter));
  await expect.poll(async () => new Set(await shadows()).size).toBe(2);
  await expect(page.locator('.hover')).toHaveCount(0);
  await page.mouse.click(bare.x, bare.y);
  await expect(page.locator('.sel-label')).toBeVisible();
  // The selected pin stays in front until a click on the bare map puts the pins back in order.
  await page.mouse.move(back.x - 200, back.y - 100);
  await expect.poll(() => at(shared)).toBe('back');
  await page.mouse.click(back.x - 200, back.y - 100);
  await expect.poll(() => at(shared)).toBe('front');
});
