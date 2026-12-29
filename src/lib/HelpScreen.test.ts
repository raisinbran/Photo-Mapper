// @vitest-environment happy-dom
import { describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import HelpScreen from './HelpScreen.svelte';

vi.mock('maplibre-gl', () => ({ getVersion: () => '0.0.0' }));

const noop = () => {};
const props = () =>
  ({ info: null, readyMs: null, bench: null, benchRunning: false, onrunbench: noop, pictureTiming: null, ontimepictures: noop }) as never;

describe('Help', () => {
  it('says the app is not for distribution, and keeps the bug report details closed', () => {
    const view = render(HelpScreen as never, props());
    const about = view.target.querySelector('#help-about')!.parentElement!;
    expect(about.textContent).toContain('Not for distribution or unauthorized use');
    expect(about.textContent).toContain('Authorized only for its owner, BJC');
    expect(about.querySelector('details')!.open).toBe(false);
    view.destroy();
  });

  it('copies the details as they read on screen', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const view = render(HelpScreen as never, props());
    [...view.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Copy details')!.click();
    await view.settle();
    const copied = writeText.mock.calls[0][0] as string;
    expect(copied).toMatch(/^Photo Mapper -/);
    expect(copied).toContain('Web view: ');
    expect(copied).toContain('Pan and zoom test: Not run');
    view.destroy();
  });

  it('narrows the chapters to the search', async () => {
    const view = render(HelpScreen as never, props());
    const box = view.target.querySelector<HTMLInputElement>('input[type="search"]')!;
    box.value = 'relink';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    await view.settle();
    const rows = [...view.target.querySelectorAll('nav button')].map((b) => b.textContent);
    expect(rows).toContain('Back up, restore and relink');
    expect(rows).not.toContain('About');
    view.destroy();
  });
});
