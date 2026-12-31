// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fromStore, writable } from 'svelte/store';
import { render } from '../test/dom';
import PrintPanel from './PrintPanel.svelte';
import { api, type PrintPreview, type PrintRequest } from './api';
import type { PagesProgress } from './jobProgress';
import { defaultPrintSettings, PREVIEW_DELAY_MS } from './printJob';
import { printableMap, type PrintableMap } from './online';

vi.mock('./api', () => ({ api: { preparePrint: vi.fn(), savePrint: vi.fn() } }));

const prepare = vi.mocked(api.preparePrint);
const save = vi.mocked(api.savePrint);
let mounted: ReturnType<typeof render> | undefined;

const req: PrintRequest = {
  title: 'T',
  subtitle: '',
  paper: 'letter',
  landscape: true,
  bearing: 0,
  margin: '0.5in',
  extent: { west: 0, south: 0, east: 1, north: 1 },
  photos: [],
  drawings: [],
  imagery: null,
};
const page: PrintPreview = {
  token: 7,
  svg: '<svg xmlns="http://www.w3.org/2000/svg"/>',
  widthPt: 792,
  heightPt: 612,
  summary: { photos: 3, paths: 0, mapBox: [0, 0, 1, 1], scaleBarM: 100, highlightsCovering: 0, highlightFrames: [] },
  suggestedName: 'map.pdf',
  bytes: 2048,
  pages: 1,
};

function mountPanel(
  request: () => PrintRequest | string = () => req,
  ondismiss = vi.fn(),
  onareas = vi.fn(),
  map: PrintableMap | null = null,
) {
  mounted = render(PrintPanel, {
    settings: defaultPrintSettings(),
    map,
    imagery: true,
    request,
    onareas,
    ondismiss,
  });
  return { ondismiss, onareas };
}
const q = (sel: string) => mounted!.target.querySelector(sel) as HTMLElement | null;
const button = (label: string) =>
  [...mounted!.target.querySelectorAll('button')].find((b) => b.textContent?.includes(label)) as HTMLButtonElement;

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
/** The preview made after a change: its delay, then the page. */
async function changed() {
  await wait(PREVIEW_DELAY_MS + 30);
  await mounted!.settle();
}
async function imageLoads(kind = 'load') {
  q('img')!.dispatchEvent(new Event(kind));
  await mounted!.settle();
}
/** A panel over a request the test can change, as the settings and the map change it in the app. */
function mountLive(
  first: PrintRequest | string,
  before?: (r: PrintRequest, draft: boolean, onpicture: (done: number, total: number) => void) => Promise<void>,
  captureNote: string | null = null,
) {
  const now = writable(first);
  const current = fromStore(now);
  mounted = render(PrintPanel, {
    settings: defaultPrintSettings(),
    map: null,
    imagery: true,
    request: () => {
      const r = current.current;
      return typeof r === 'string' ? r : { ...r, imagery: r.imagery && { ...r.imagery } };
    },
    before,
    captureNote,
    onareas: vi.fn(),
    ondismiss: vi.fn(),
  });
  return now;
}
const google = (over: Partial<PrintRequest> = {}): PrintRequest => ({ ...req, imagery: { source: 'google' }, ...over });

beforeEach(() => {
  prepare.mockReset();
  prepare.mockResolvedValue(page);
  URL.createObjectURL = vi.fn(() => 'blob:page');
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => {
  mounted?.destroy();
  mounted = undefined;
  vi.clearAllMocks();
});

describe('PrintPanel', () => {
  it('offers the shown map under the page for every online map, MapTiler included', async () => {
    mountPanel(undefined, undefined, undefined, { source: 'esri', label: 'Esri World Imagery (your key)', maptiler: false, google: false });
    const text = () => mounted!.target.textContent ?? '';
    const printMap = () => mounted!.target.querySelector('input[role="switch"][aria-label="Include the map imagery"]');
    expect(printMap()).not.toBeNull();
    // No permanent description beside the switch (owner, 2026-12-29).
    expect(text()).not.toContain('Include the map imagery');
    expect(text()).not.toContain('MapTiler plan');
    mounted!.destroy();
    for (const source of ['maptiler', 'maptiler-streets'] as const) {
      mountPanel(undefined, undefined, undefined, printableMap(source, null)!);
      expect((printMap() as HTMLInputElement).disabled).toBe(false);
      // The plan box is gone (owner, 2026-12-30): MapTiler prints like the other services.
      expect(text()).not.toContain('plan includes printing');
      mounted!.destroy();
    }
    mountPanel();
    // Greyed, not gone (owner, 2026-12-30).
    expect((printMap() as HTMLInputElement).disabled).toBe(true);
  });

  it('shows labels and controls only, with no explanation of how the page is made', async () => {
    mountPanel(undefined, undefined, undefined, { source: 'google', label: 'Google satellite', maptiler: false, google: true });
    const text = mounted!.target.textContent ?? '';
    expect(text).toContain('Publish');
    for (const gone of ['captured', 'non-commercial', 'credit', 'half-inch', 'its own dot', 'orange']) {
      expect(text).not.toContain(gone);
    }
    expect(mounted!.target.querySelectorAll('li, .muted').length).toBe(0);
  });

  it('offers printing several areas from the first step', async () => {
    const { onareas } = mountPanel();
    button('Several areas').click();
    expect(onareas).toHaveBeenCalledOnce();
  });

  it('makes the preview as it opens, beside the settings, with no step between', async () => {
    mountPanel();
    await mounted!.settle();
    expect(prepare).toHaveBeenCalledOnce();
    expect(q('img')).toBeTruthy();
    expect(q('select')).toBeTruthy();
    expect(button('Preview page')).toBeUndefined();
    expect(button('Change settings')).toBeUndefined();
    expect(mounted!.target.textContent).toContain('3 photos. 2.0 KB PDF.');
  });

  it('shows the reason when there is nothing to print, and the page once there is', async () => {
    const now = mountLive('The map is still moving.');
    await mounted!.settle();
    expect(prepare).not.toHaveBeenCalled();
    expect(mounted!.target.textContent).toContain('The map is still moving.');
    now.set(req);
    await changed();
    expect(prepare).toHaveBeenCalledOnce();
    expect(mounted!.target.textContent).not.toContain('The map is still moving.');
  });

  it('follows each change once it settles, and keeps Save off until the new page is shown', async () => {
    const now = mountLive(req);
    await mounted!.settle();
    expect(button('Save PDF').disabled).toBe(true);
    await imageLoads();
    expect(button('Save PDF').disabled).toBe(false);
    now.set({ ...req, title: 'A' });
    now.set({ ...req, title: 'AB' });
    await mounted!.settle();
    expect(button('Save PDF').disabled).toBe(true);
    prepare.mockResolvedValue({ ...page, token: 8 });
    await changed();
    expect(prepare).toHaveBeenCalledTimes(2);
    expect(prepare).toHaveBeenLastCalledWith(expect.objectContaining({ title: 'AB' }), expect.any(Function));
    expect(button('Save PDF').disabled).toBe(true);
    await imageLoads();
    save.mockResolvedValue(null);
    button('Save PDF').click();
    await mounted!.settle();
    expect(save).toHaveBeenCalledWith(8);
  });

  it('makes one page at a time, and ends on the newest settings', async () => {
    let finish!: (p: PrintPreview) => void;
    prepare.mockReturnValueOnce(new Promise((r) => (finish = r)));
    const now = mountLive(req);
    await mounted!.settle();
    now.set({ ...req, title: 'New' });
    await changed();
    expect(prepare).toHaveBeenCalledOnce();
    finish(page);
    await mounted!.settle();
    await changed();
    expect(prepare).toHaveBeenCalledTimes(2);
    expect(prepare).toHaveBeenLastCalledWith(expect.objectContaining({ title: 'New' }), expect.any(Function));
  });

  it('makes no new page when the map comes back to the same view', async () => {
    const now = mountLive(req);
    await mounted!.settle();
    await imageLoads();
    now.set({ ...req, extent: { ...req.extent, east: 1 + 1e-13 } });
    await changed();
    expect(prepare).toHaveBeenCalledOnce();
    expect(button('Save PDF').disabled).toBe(false);
  });

  it('says the preview failed, never offers Save, and tries again', async () => {
    mountPanel();
    await mounted!.settle();
    await imageLoads('error');
    expect(mounted!.target.textContent).toContain('could not be shown');
    expect(button('Save PDF').disabled).toBe(true);
    button('Try again').click();
    await mounted!.settle();
    await imageLoads();
    expect(prepare).toHaveBeenCalledTimes(2);
    expect(button('Save PDF').disabled).toBe(false);
  });

  it('keeps the preview when the save dialog is cancelled or the save fails', async () => {
    mountPanel();
    await mounted!.settle();
    await imageLoads();
    save.mockResolvedValue(null);
    button('Save PDF').click();
    await mounted!.settle();
    expect(save).toHaveBeenCalledWith(7);
    expect(button('Save PDF').disabled).toBe(false);
    save.mockRejectedValue('disk full');
    button('Save PDF').click();
    await mounted!.settle();
    await changed();
    expect(mounted!.target.textContent).toContain('disk full');
    expect(button('Save PDF').disabled).toBe(false);
    expect(prepare).toHaveBeenCalledOnce();
  });

  it('reports a saved file', async () => {
    mountPanel();
    await mounted!.settle();
    await imageLoads();
    save.mockResolvedValue({ fileName: 'map.pdf', bytes: 2048, replaced: false, tempLeft: null });
    button('Save PDF').click();
    await mounted!.settle();
    expect(mounted!.target.textContent).toContain('Saved map.pdf.');
  });

  it('stays open after saving, with Close to end it', async () => {
    const { ondismiss } = mountPanel();
    await mounted!.settle();
    await imageLoads();
    save.mockResolvedValue({ fileName: 'map.pdf', bytes: 2048, replaced: false, tempLeft: null });
    button('Save PDF').click();
    await mounted!.settle();
    expect(ondismiss).not.toHaveBeenCalled();
    expect(q('.page')).not.toBeNull();
    expect(button('Cancel')).toBeUndefined();
    button('Close').click();
    expect(ondismiss).toHaveBeenCalledOnce();
  });

  it('makes and saves another page after a change that follows a save', async () => {
    const now = mountLive(req);
    await mounted!.settle();
    await imageLoads();
    save.mockResolvedValue({ fileName: 'map.pdf', bytes: 2048, replaced: false, tempLeft: null });
    button('Save PDF').click();
    await mounted!.settle();
    prepare.mockResolvedValue({ ...page, token: 8 });
    now.set({ ...req, title: 'Second' });
    await changed();
    await imageLoads();
    // The message about the earlier file goes with the page it was about.
    expect(mounted!.target.textContent).not.toContain('Saved map.pdf.');
    expect(button('Close')).toBeUndefined();
    button('Save PDF').click();
    await mounted!.settle();
    expect(save.mock.calls).toEqual([[7], [8]]);
  });

  it('shows why a page failed and makes it again only when asked or when something changes', async () => {
    prepare.mockRejectedValue('compose failed');
    const now = mountLive(req);
    await mounted!.settle();
    expect(mounted!.target.textContent).toContain('compose failed');
    now.set({ ...req });
    await changed();
    expect(prepare).toHaveBeenCalledOnce();
    expect(mounted!.target.textContent).toContain('compose failed');
    prepare.mockResolvedValue(page);
    now.set({ ...req, title: 'New' });
    await changed();
    expect(prepare).toHaveBeenCalledTimes(2);
    expect(mounted!.target.textContent).not.toContain('compose failed');
  });

  it('dismisses on Cancel, and makes nothing more', async () => {
    const { ondismiss } = mountPanel();
    button('Cancel').click();
    expect(ondismiss).toHaveBeenCalledOnce();
    mounted!.destroy();
    mounted = undefined;
    await wait(10);
    expect(prepare).not.toHaveBeenCalled();
  });

  it("shows the share done, the time left and the picture being taken, then the page's own share", async () => {
    let onpicture!: (done: number, total: number) => void;
    let captured!: () => void;
    const before = (r: PrintRequest, _draft: boolean, report: (done: number, total: number) => void) => {
      onpicture = report;
      r.imagery!.capture = 1;
      return new Promise<void>((resolve) => (captured = resolve));
    };
    let report!: (p: PagesProgress) => void;
    let made!: (p: PrintPreview) => void;
    prepare.mockImplementation((_r, onProgress) => {
      report = onProgress;
      return new Promise<PrintPreview>((resolve) => (made = resolve));
    });
    const note = "Capturing page 1 of 4, Google: picture 2 of 9. Keep the app open.";
    vi.useFakeTimers();
    try {
      mountLive(google(), before, note);
      await vi.advanceTimersByTimeAsync(0);
      const bar = () => q('.pub-updating')!.textContent!.replace(/\s+/g, ' ');
      expect(bar()).toContain(note);
      onpicture(1, 4);
      await vi.advanceTimersByTimeAsync(10_000);
      expect(bar()).toContain('Getting the map…');
      expect(bar()).toContain('23.7%');
      expect(bar()).toContain('~35 s left');
      captured();
      await vi.advanceTimersByTimeAsync(0);
      report({ stage: 'pages', fraction: 0.5 });
      await vi.advanceTimersByTimeAsync(1_000);
      expect(bar()).toContain('Making the page…');
      expect(bar()).toContain('97.5%');
      // Print work is taken in turns, so this page has to finish for the next test's to start.
      made(page);
      await vi.advanceTimersByTimeAsync(0);
      expect(q('.pub-updating')).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("captures Google's map for a new page shape, not for a new title, and in full only to save", async () => {
    let session = 0;
    const before = vi.fn(async (r: PrintRequest) => {
      r.imagery!.capture = ++session;
    });
    const now = mountLive(google(), before);
    await mounted!.settle();
    expect(before).toHaveBeenLastCalledWith(expect.anything(), true, expect.any(Function));
    now.set(google({ title: 'New' }));
    await changed();
    expect(before).toHaveBeenCalledOnce();
    expect(prepare).toHaveBeenLastCalledWith(expect.objectContaining({ title: 'New', imagery: expect.objectContaining({ capture: 1 }) }), expect.any(Function));
    prepare.mockRejectedValueOnce("Google's map did not cover all of page 1.");
    now.set(google({ title: 'New', paper: 'a4' }));
    await changed();
    expect(before).toHaveBeenCalledTimes(2);
    await imageLoads();

    prepare.mockResolvedValue({ ...page, token: 20 });
    save.mockResolvedValue(null);
    button('Save PDF').click();
    await mounted!.settle();
    expect(before).toHaveBeenCalledTimes(3);
    expect(before).toHaveBeenLastCalledWith(expect.anything(), false, expect.any(Function));
    // The full page is on screen before the save dialog opens.
    expect(save).not.toHaveBeenCalled();
    await imageLoads();
    await wait(40);
    await mounted!.settle();
    expect(save).toHaveBeenCalledWith(20);
    // Those pictures serve the next save too.
    button('Save PDF').click();
    await mounted!.settle();
    expect(before).toHaveBeenCalledTimes(3);
    expect(save).toHaveBeenCalledTimes(2);
  });

  it('uses the pictures held after a small move, and takes new ones when they do not reach', async () => {
    let session = 0;
    const before = vi.fn(async (r: PrintRequest) => {
      r.imagery!.capture = ++session;
    });
    const at = (west: number) => google({ extent: { west, south: 0, east: west + 1, north: 1 } });
    const now = mountLive(at(0), before);
    await mounted!.settle();
    now.set(at(0.05));
    await changed();
    expect(before).toHaveBeenCalledOnce();
    expect(prepare).toHaveBeenLastCalledWith(
      expect.objectContaining({ extent: at(0.05).extent, imagery: expect.objectContaining({ capture: 1 }) }),
      expect.any(Function),
    );
    prepare.mockRejectedValueOnce("Google's map did not cover all of page 1.");
    now.set(at(0.6));
    await changed();
    expect(before).toHaveBeenCalledTimes(2);
    expect(prepare).toHaveBeenLastCalledWith(expect.objectContaining({ imagery: expect.objectContaining({ capture: 2 }) }), expect.any(Function));
    expect(mounted!.target.textContent).not.toContain('did not cover');
    await imageLoads();

    // A save after a small move takes every picture for exactly the page saved.
    now.set(at(0.65));
    await changed();
    await imageLoads();
    expect(before).toHaveBeenCalledTimes(2);
    button('Save PDF').click();
    await mounted!.settle();
    expect(before).toHaveBeenCalledTimes(3);
    expect(before).toHaveBeenLastCalledWith(expect.objectContaining({ extent: at(0.65).extent }), false, expect.any(Function));
    // Pictures for a saved page are not used for another one.
    await imageLoads();
    save.mockResolvedValue(null);
    await wait(40);
    await mounted!.settle();
    now.set(at(0.7));
    await changed();
    expect(before).toHaveBeenCalledTimes(4);
    expect(before).toHaveBeenLastCalledWith(expect.anything(), true, expect.any(Function));
  });

  it('makes no page when a capture fails, and saves nothing when the full one does', async () => {
    const before = vi.fn((r: PrintRequest, draft: boolean) => {
      r.imagery!.capture = 1;
      return draft ? Promise.resolve() : Promise.reject("Google's map did not finish loading.");
    });
    mountLive(google(), before);
    await mounted!.settle();
    await imageLoads();
    button('Save PDF').click();
    await mounted!.settle();
    await changed();
    expect(save).not.toHaveBeenCalled();
    expect(prepare).toHaveBeenCalledOnce();
    expect(mounted!.target.textContent).toContain("Google's map did not finish loading.");
    expect(button('Save PDF').disabled).toBe(true);
    expect(before).toHaveBeenCalledTimes(2);
  });
});
