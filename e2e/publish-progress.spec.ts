import { test, expect, openApp } from './app';

const area = (id: number, name: string) => ({
  id, setId: 1, name, extent: { west: -73.91, south: 40.69, east: -73.89, north: 40.71 },
  paper: 'letter', landscape: true, margin: '0.5in', scale: null, included: true, revision: 1,
});
const printSets = [{ id: 1, name: 'Site sheets', project: null, view: null, areas: [area(1, 'North'), area(2, 'South')] }];

/** Reports progress from the mocked native side, or answers with the pages. */
type Making = { __pm: { making: { report: (p: { stage: string; fraction: number }) => void; finish: () => void } } };

for (const reducedMotion of ['no-preference', 'reduce'] as const) {
  test(`the pages being made show their share done and the time left (motion: ${reducedMotion})`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion });
    await openApp(page, { printSets });
    const report = (stage: string, fraction: number) =>
      page.evaluate((p) => (window as unknown as Making).__pm.making.report(p), { stage, fraction });
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await page.getByRole('button', { name: 'Several areas' }).click();
    await page.getByRole('button', { name: 'Preview 3 pages' }).click();
    const bar = page.getByRole('progressbar', { name: 'Making the pages' });
    await expect(bar).toBeVisible();
    // Nothing is known yet, and the bar claims nothing.
    await expect(bar).not.toHaveAttribute('aria-valuenow', /./);

    const share = bar.locator('.share');
    const track = (await bar.boundingBox())!.width;
    const row = page.locator('.job');
    const size = async () => (await row.boundingBox())!;
    const before = await size();
    await report('map', 0.25);
    await expect(bar).toHaveAttribute('aria-valuenow', '25');
    await expect(row).toContainText('25.0%');
    await expect(row).toContainText('Getting the map…');
    await expect.poll(async () => (await share.boundingBox())!.width / track).toBeCloseTo(0.25, 2);
    // The streak of light over the filled part, or nothing moving where motion is unwanted.
    const light = await share.evaluate((el) => {
      const s = getComputedStyle(el, '::after');
      return s.display === 'none' ? 'none' : s.animationName;
    });
    if (reducedMotion === 'reduce') expect(light).toBe('none');
    else expect(light).toContain('sheen');
    // Never a transform: the Mac's web view keeps its percentages at the width the bar began with.
    expect(await share.evaluate((el) => getComputedStyle(el, '::after').transform)).toBe('none');

    // After 3 seconds the speed so far gives the time left.
    await expect(row).toContainText('Estimating…');
    await expect(row).toContainText(/~\d+ s left/, { timeout: 8_000 });
    await report('pages', 0.625);
    await expect(row).toContainText('62.5%');
    await expect(row).toContainText('Making the pages…');
    // A late, lower report never takes it back.
    await report('pages', 0.5);
    await expect(row).toContainText('62.5%');
    expect(await size()).toEqual(before);

    await page.evaluate(() => (window as unknown as Making).__pm.making.finish());
    await expect(bar).toHaveCount(0);
    await expect(page.getByText('Page 1 of 3: Key page')).toBeVisible();
  });
}
