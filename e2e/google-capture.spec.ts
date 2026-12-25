import { test, expect, openApp, calls } from './app';

// Google's page is stood in for by one that paints its own address as a colour, so a picture shows
// which page was on screen. These check the order and timing of a capture, not Google's drawing.
const PICTURES = 8;

// The second case holds back the map's look at its new size, as a slow machine does: Publish then
// meets a view still settling on Google's grid, which it must neither print nor leave off the grid.
for (const settle of [200, 700]) test(`a capture loads pages ahead, unseen, and shows each one alone for its own picture (resize settles in ${settle} ms)`, async ({ page }) => {
  await page.addInitScript((ms) => {
    const real = window.setTimeout.bind(window);
    window.setTimeout = ((f: TimerHandler, d?: number, ...a: unknown[]) => real(f, d === 200 ? ms : d, ...a)) as typeof window.setTimeout;
  }, settle);
  await page.route('https://www.google.com/maps?**', async (route) => {
    await new Promise((r) => setTimeout(r, 250));
    await route.fulfill({ contentType: 'text/html', body: '<body style="margin:0;background:#246">' });
  });
  await page.addInitScript(() => {
    localStorage.setItem('pm.basemap', 'google');
    if (window !== window.top) return;
    const w = window as unknown as { __loaded: Record<string, number>; __shots: unknown[]; __most: number };
    w.__loaded = {};
    w.__shots = [];
    w.__most = 0;
    document.addEventListener(
      'load',
      (e) => {
        if (e.target instanceof HTMLIFrameElement) w.__loaded[e.target.src] = performance.now();
      },
      true,
    );
  });
  await openApp(page, { onlineMaps: 'all', failures: { prepare_print: 'captured' } });
  await expect(page.locator('.embed iframe:not(.loading)')).toHaveCount(1);

  await page.evaluate((n) => {
    type Pm = { googlePages: unknown[]; calls: { push: (c: { cmd: string }) => number } };
    const w = window as unknown as { __pm: Pm; __loaded: Record<string, number>; __shots: unknown[]; __most: number };
    // One small page, one picture, each a little further east.
    w.__pm.googlePages = Array.from({ length: n }, (_, i) => ({
      west: -82 + i * 0.1, east: -81.999 + i * 0.1, north: 29.651, south: 29.65, width: 100, height: 100,
    }));
    const push = w.__pm.calls.push.bind(w.__pm.calls);
    w.__pm.calls.push = (c) => {
      if (c.cmd === 'capture_google_view') {
        const frames = [...document.querySelectorAll<HTMLIFrameElement>('.embed iframe')];
        const seen = frames.filter((f) => {
          const s = getComputedStyle(f);
          return s.visibility === 'visible' && s.opacity !== '0';
        });
        w.__most = Math.max(w.__most, frames.length);
        w.__shots.push({ seen: seen.map((f) => f.src), age: performance.now() - w.__loaded[seen[0]?.src], at: performance.now() });
      }
      return push(c);
    };
  }, PICTURES);
  await page.getByRole('button', { name: 'Publish' }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'captured' })).toBeVisible({ timeout: 40_000 });

  const { shots, most } = await page.evaluate(() => {
    const w = window as unknown as { __shots: { seen: string[]; age: number; at: number }[]; __most: number };
    return { shots: w.__shots, most: w.__most };
  });
  const places = (await calls(page, 'capture_google_view')) as { capture: { bounds: { west: number; east: number } } }[];
  // A second capture means the page's request changed: the requests say how.
  const plans = JSON.stringify(await calls(page, 'plan_google_print'));
  expect(shots, plans).toHaveLength(PICTURES);
  expect(most).toBe(4);
  shots.forEach((s, i) => {
    expect(s.seen, `pages on screen in picture ${i + 1}`).toHaveLength(1);
    expect(s.age, `time to draw before picture ${i + 1}`).toBeGreaterThanOrEqual(1890);
    const lng = Number(new URL(s.seen[0]).searchParams.get('ll')!.split(',')[1]);
    const { west, east } = places[i].capture.bounds;
    expect(lng, `page on screen in picture ${i + 1}`).toBeGreaterThan(west);
    expect(lng, `page on screen in picture ${i + 1}`).toBeLessThan(east);
  });
  expect(new Set(shots.map((s) => s.seen[0])).size).toBe(PICTURES);
  // The waits overlap: one after another they take over 2 s a picture.
  const each = (shots[PICTURES - 1].at - shots[0].at) / (PICTURES - 1);
  expect(each).toBeLessThan(1500);
  // The map going back where it was does not start the failed capture again.
  await page.waitForTimeout(1500);
  expect(await calls(page, 'plan_google_print')).toHaveLength(1);
  // Nothing loaded ahead stays behind.
  await expect(page.locator('.embed iframe')).toHaveCount(1);
});
