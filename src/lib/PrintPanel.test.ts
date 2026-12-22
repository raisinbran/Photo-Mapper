// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import PrintPanel from './PrintPanel.svelte';
import { api, type PrintPreview, type PrintRequest } from './api';
import { defaultPrintSettings } from './printJob';
import type { PrintableMap } from './online';

vi.mock('./api', () => ({ api: { preparePrint: vi.fn(), savePrint: vi.fn() } }));

const prepare = vi.mocked(api.preparePrint);
const save = vi.mocked(api.savePrint);
let mounted: ReturnType<typeof render> | undefined;

const req: PrintRequest = {
  title: 'T',
  subtitle: '',
  paper: 'letter',
  landscape: true,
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
  summary: { photos: 3, paths: 0, mapBox: [0, 0, 1, 1], scaleBarM: 100 },
  suggestedName: 'map.pdf',
  bytes: 2048,
  pages: 1,
  checkPages: [],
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
    planPrints: false,
    request,
    onareas,
    ondismiss,
  });
  return { ondismiss, onareas };
}
const q = (sel: string) => mounted!.target.querySelector(sel) as HTMLElement | null;
const button = (label: string) =>
  [...mounted!.target.querySelectorAll('button')].find((b) => b.textContent?.includes(label)) as HTMLButtonElement;

async function toPreview() {
  prepare.mockResolvedValue(page);
  button('Preview page').click();
  await mounted!.settle();
}

beforeEach(() => {
  URL.createObjectURL = vi.fn(() => 'blob:page');
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => {
  mounted?.destroy();
  mounted = undefined;
  vi.clearAllMocks();
});

describe('PrintPanel', () => {
  it('offers the shown map under the page, and asks about MapTiler plans only for MapTiler', async () => {
    mountPanel(undefined, undefined, undefined, { source: 'esri', label: 'Esri World Imagery (your key)', maptiler: false, google: false });
    const text = () => mounted!.target.textContent ?? '';
    expect(text()).toContain('Include the map imagery');
    expect(text()).not.toContain('MapTiler plan');
    mounted!.destroy();
    mountPanel(undefined, undefined, undefined, { source: 'maptiler', label: 'MapTiler satellite (your key)', maptiler: true, google: false });
    expect(text()).toContain('My MapTiler plan includes printing');
    mounted!.destroy();
    mountPanel();
    expect(text()).not.toContain('Include the map imagery');
  });

  it('shows labels and controls only, with no explanation of how the page is made', async () => {
    mountPanel(undefined, undefined, undefined, { source: 'google', label: 'Google satellite', maptiler: false, google: true });
    const text = mounted!.target.textContent ?? '';
    expect(text).toContain('Publish to PDF');
    for (const gone of ['captured', 'non-commercial', 'credit', 'half-inch', 'its own dot', 'orange']) {
      expect(text).not.toContain(gone);
    }
    expect(mounted!.target.querySelectorAll('li, .muted').length).toBe(0);
  });

  it('offers printing several areas from the first step', async () => {
    const { onareas } = mountPanel();
    button('Publish several areas').click();
    expect(onareas).toHaveBeenCalledOnce();
  });

  it('shows the reason instead of preparing when there is nothing to print', async () => {
    mountPanel(() => 'Move the map first.');
    button('Preview page').click();
    await mounted!.settle();
    expect(prepare).not.toHaveBeenCalled();
    expect(mounted!.target.textContent).toContain('Move the map first.');
  });

  it('keeps Save off until the preview image has loaded', async () => {
    mountPanel();
    await toPreview();
    expect(mounted!.target.textContent).toContain('The page shows 3 photos.');
    expect(button('Save PDF').disabled).toBe(true);
    q('img')!.dispatchEvent(new Event('load'));
    await mounted!.settle();
    expect(button('Save PDF').disabled).toBe(false);
  });

  it('says the preview failed, below the page line, and never offers Save', async () => {
    mountPanel();
    await toPreview();
    q('img')!.dispatchEvent(new Event('error'));
    await mounted!.settle();
    const text = mounted!.target.textContent ?? '';
    expect(text).toContain('could not be shown');
    expect(text.indexOf('The page shows')).toBeLessThan(text.indexOf('could not be shown'));
    expect(button('Save PDF').disabled).toBe(true);
  });

  it('returns to the preview when the save dialog is cancelled', async () => {
    mountPanel();
    await toPreview();
    q('img')!.dispatchEvent(new Event('load'));
    await mounted!.settle();
    save.mockResolvedValue(null);
    button('Save PDF').click();
    await mounted!.settle();
    expect(save).toHaveBeenCalledWith(7);
    expect(button('Save PDF').disabled).toBe(false);
  });

  it('reports a saved file', async () => {
    mountPanel();
    await toPreview();
    q('img')!.dispatchEvent(new Event('load'));
    await mounted!.settle();
    save.mockResolvedValue({ fileName: 'map.pdf', bytes: 2048, replaced: false, tempLeft: null });
    button('Save PDF').click();
    await mounted!.settle();
    expect(mounted!.target.textContent).toContain('Saved map.pdf.');
  });

  it('goes back to settings on a preparing error and on Change settings', async () => {
    mountPanel();
    prepare.mockRejectedValue('compose failed');
    button('Preview page').click();
    await mounted!.settle();
    expect(mounted!.target.textContent).toContain('compose failed');
    expect(button('Preview page')).toBeTruthy();
    await toPreview();
    button('Change settings').click();
    await mounted!.settle();
    expect(button('Preview page')).toBeTruthy();
  });

  it('dismisses on Cancel', async () => {
    const { ondismiss } = mountPanel();
    button('Cancel').click();
    expect(ondismiss).toHaveBeenCalledOnce();
  });

  it('captures first when asked to, and makes no page when the capture fails', async () => {
    const order: string[] = [];
    const before = vi.fn(async () => {
      order.push('before');
    });
    prepare.mockImplementation(async () => {
      order.push('prepare');
      return page;
    });
    mounted = render(PrintPanel, {
      settings: defaultPrintSettings(),
      map: null,
      imagery: true,
      planPrints: false,
      request: () => req,
      before,
      onareas: vi.fn(),
      ondismiss: vi.fn(),
    });
    button('Preview page').click();
    await mounted.settle();
    expect(before).toHaveBeenCalledWith(req);
    expect(order).toEqual(['before', 'prepare']);

    mounted.destroy();
    prepare.mockClear();
    mounted = render(PrintPanel, {
      settings: defaultPrintSettings(),
      map: null,
      imagery: true,
      planPrints: false,
      request: () => req,
      before: () => Promise.reject("Google's map did not finish loading."),
      onareas: vi.fn(),
      ondismiss: vi.fn(),
    });
    button('Preview page').click();
    await mounted.settle();
    expect(prepare).not.toHaveBeenCalled();
    expect(mounted.target.textContent).toContain("Google's map did not finish loading.");
  });
});
