// @vitest-environment happy-dom
import { describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { render } from '../test/dom';
import Settings from './Settings.svelte';

vi.mock('maplibre-gl', () => ({ getVersion: () => '0.0.0' }));

const noop = () => {};
const props = () =>
  ({
    theme: 'system',
    info: null,
    online: false,
    streetOnly: false,
    onsetonline: noop,
    onlineError: null,
    custom: null,
    customError: null,
    customBusy: false,
    onsavecustom: async () => true,
    // Own-key props from the Google/Esri/MapTiler map PR; unused until that PR is also merged.
    keys: { esri: false, maptiler: false },
    keyError: null,
    keyBusy: false,
    onsavekey: async () => true,
    onremovekey: noop,
    onremovecustom: noop,
    onclearcache: async () => ({ files: 0, bytes: 0 }),
    backup: { running: false, note: null },
    onbackup: noop,
    restore: { busy: false, state: { staged: null }, error: null },
    relink: { roots: [], listError: null, note: null },
    onrelink: noop,
    canrelink: true,
    canbackup: true,
    canchooserestore: true,
    onchooserestore: noop,
    ondiscardrestore: noop,
    contents: '',
    readyMs: null,
    bench: null,
    benchRunning: false,
    onrunbench: noop,
    pictureTiming: null,
    ontimepictures: noop,
  }) as unknown as Parameters<typeof render<Record<string, unknown>>>[1];

describe('Settings layout', () => {
  it('has a group list that names every section and marks the first as current', () => {
    const view = render(Settings as never, props());
    const rows = [...view.target.querySelectorAll<HTMLButtonElement>('nav[aria-label="Settings groups"] button')];
    const sections = [...view.target.querySelectorAll('section[aria-labelledby]')].map((s) => s.getAttribute('aria-labelledby'));
    expect(rows.map((r) => r.textContent?.trim())).toEqual(['Appearance', 'Online map', 'Library', 'Diagnostics', 'About']);
    expect(sections).toEqual(['appearance', 'online', 'library', 'diagnostics', 'about']);
    expect(rows.map((r) => r.getAttribute('aria-current'))).toEqual(['true', null, null, null, null]);
    view.destroy();
  });

  it('keeps every paragraph short, and says what a map service sees next to the switch', () => {
    const view = render(Settings as never, props());
    const words = (e: Element) => (e.textContent ?? '').trim().split(/\s+/).length;
    for (const p of view.target.querySelectorAll('p')) expect(words(p), p.textContent ?? '').toBeLessThanOrEqual(45);
    const online = view.target.querySelector('section[aria-labelledby="online"]')!;
    const first = online.querySelector('p')!.textContent!.replace(/\s+/g, ' ');
    expect(first).toContain('sees your network address and the area you view');
    // The credits the map services ask for stay in Settings, folded away.
    const credits = online.querySelector('details')!;
    expect(credits.open).toBe(false);
    for (const c of ['USGS The National Map', 'EOX IT Services GmbH', 'CC BY 4.0', 'OpenStreetMap contributors']) expect(credits.textContent).toContain(c);
    view.destroy();
  });

  it('marks a group current and scrolls to its section when its row is clicked', () => {
    const view = render(Settings as never, props());
    const target = document.getElementById('library')!.closest('section')!;
    const scroll = vi.fn();
    target.scrollIntoView = scroll;
    const rows = [...view.target.querySelectorAll<HTMLButtonElement>('nav button')];
    rows[2].click();
    flushSync();
    expect(scroll).toHaveBeenCalledOnce();
    expect(rows.map((r) => r.getAttribute('aria-current'))).toEqual([null, null, 'true', null, null]);
    view.destroy();
  });

  describe.each([false, true])('a click on Diagnostics when the scroll is clamped (reduced motion %s)', (reduced) => {
    it('keeps Diagnostics current through the scroll event, until the person scrolls', () => {
      window.matchMedia = ((q: string) => ({ matches: reduced && q.includes('reduce') })) as never;
      const view = render(Settings as never, props());
      const rows = [...view.target.querySelectorAll<HTMLButtonElement>('nav button')];
      const behavior: unknown[] = [];
      document.getElementById('diagnostics')!.closest('section')!.scrollIntoView = ((o: ScrollIntoViewOptions) => {
        behavior.push(o.behavior);
      }) as never;
      // The panel is already at its end: Diagnostics and About fit below the top, so the click clamps.
      const panel = view.target.querySelector<HTMLElement>('.content')!;
      Object.defineProperties(panel, {
        scrollTop: { value: 400, configurable: true },
        clientHeight: { value: 300, configurable: true },
        scrollHeight: { value: 700, configurable: true },
      });
      const current = () => rows.map((r) => r.getAttribute('aria-current'));

      rows[3].click();
      flushSync();
      expect(behavior).toEqual([reduced ? 'auto' : 'smooth']);
      panel.dispatchEvent(new Event('scroll'));
      flushSync();
      expect(current()).toEqual([null, null, null, 'true', null]);

      // Once the person scrolls themselves, the position decides again: at the end, that is About.
      panel.dispatchEvent(new Event('wheel'));
      panel.dispatchEvent(new Event('scroll'));
      flushSync();
      expect(current()).toEqual([null, null, null, null, 'true']);
      view.destroy();
    });
  });
});

describe('Settings About', () => {
  it('says the app is not for distribution and is authorized only for its owner', () => {
    const view = render(Settings as never, props());
    const text = view.target.querySelector('#about')?.parentElement?.textContent ?? '';
    expect(text).toContain('Not for distribution or unauthorized use');
    expect(text).toContain('Authorized only for its owner, BJC');
    view.destroy();
  });
});

describe('Hover card test', () => {
  it('starts and stops recording, and shows what the map recorded', async () => {
    const { hoverTiming } = await import('./hoverTiming.svelte');
    const view = render(Settings as never, props());
    const button = (t: string) => [...view.target.querySelectorAll('button')].find((b) => b.textContent?.trim() === t);
    const row = () => [...view.target.querySelectorAll('dt')].find((d) => d.textContent === 'Hover card test')!.nextElementSibling!.textContent!.replace(/\s+/g, ' ');
    try {
      expect(row()).toContain('Not run');
      button('Time hover cards')!.click();
      flushSync();
      expect(row()).toContain('Recording.');
      hoverTiming.begin(1, 0);
      hoverTiming.shown(1, true, 40);
      hoverTiming.begin(2, 100);
      hoverTiming.end();
      flushSync();
      expect(row()).toContain('Picture already in memory: median 40.0 ms, 95th percentile 40.0 ms, slowest 40.0 ms, over 1 cards.');
      expect(row()).toContain('Picture read when the card opened: no cards.');
      expect(row()).toContain('1 closed before the picture showed, 0 with no picture to time.');
      button('Stop timing hover cards')!.click();
      flushSync();
      expect(row()).not.toContain('Recording.');
      expect(row()).toContain('over 1 cards');
    } finally {
      hoverTiming.stop();
      view.destroy();
    }
  });
});
