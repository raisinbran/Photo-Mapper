// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import { scaleOf } from './printAreas';
import PrintAreasPanel from './PrintAreasPanel.svelte';
import { api, type PrintArea, type PrintPreview, type PrintSet, type PublishRequest } from './api';
import type { CameraState } from './printJob';
import { noFilters } from './filters';

vi.mock('./api', () => ({
  api: {
    listPrintSets: vi.fn(),
    savePrintSetView: vi.fn(),
    setPrintSetProject: vi.fn(),
    createPrintSet: vi.fn(),
    renamePrintSet: vi.fn(),
    deletePrintSet: vi.fn(),
    addPrintArea: vi.fn(),
    updatePrintArea: vi.fn(),
    deletePrintArea: vi.fn(),
    duplicatePrintArea: vi.fn(),
    reorderPrintAreas: vi.fn(),
    preparePublish: vi.fn(),
    printPagePreview: vi.fn(),
    savePrint: vi.fn(),
  },
}));
const m = vi.mocked(api);

const area = (id: number, over: Partial<PrintArea> = {}): PrintArea => ({
  id,
  setId: 1,
  name: `Area ${id}`,
  extent: { west: 0, south: 0, east: 1, north: 1 },
  paper: 'letter',
  landscape: true,
  margin: '0.5in',
  scale: null,
  bearing: 0,
  included: true,
  revision: id * 10,
  ...over,
});
const site: PrintSet = { id: 1, name: 'Site', project: null, view: null, areas: [area(1), area(2, { included: false }), area(3)] };
const file: PrintPreview = {
  token: 9,
  svg: '<svg xmlns="http://www.w3.org/2000/svg"/>',
  widthPt: 792,
  heightPt: 612,
  summary: { photos: 1, paths: 0, mapBox: [0, 0, 1, 1], scaleBarM: 10, highlightsCovering: 0, highlightFrames: [] },
  suggestedName: 'Site.pdf',
  bytes: 4096,
  pages: 3,
};
const still: CameraState = { moving: false, bearing: 0, pitch: 0, bounds: { west: 10, south: 20, east: 11, north: 21 } };

let mounted: ReturnType<typeof render> | undefined;
async function mountPanel(
  camera: CameraState | null = still,
  before?: (r: PublishRequest, onpicture: (done: number, total: number) => void) => Promise<void>,
) {
  const calls = { onshow: vi.fn(), ondismiss: vi.fn() };
  mounted = render(PrintAreasPanel, {
    host: null,
    camera: () => camera,
    content: () => ({ photos: [{ id: 5, lon: 0.5, lat: 0.5 }], drawings: [], imagery: { source: 'usgs' } }),
    map: { source: 'usgs', label: 'Aerial photos (USGS, detailed in US only)', maptiler: false, google: false },
    imagery: true,
    before,
    ...calls,
  });
  await mounted.settle();
  return calls;
}
const text = () => mounted!.target.textContent ?? '';
const button = (label: string) =>
  [...mounted!.target.querySelectorAll('button')].find((b) => b.textContent?.trim().startsWith(label)) as HTMLButtonElement;
const imageLoads = (kind: 'load' | 'error' = 'load') => mounted!.target.querySelector('img')!.dispatchEvent(new Event(kind));
const labelled = (label: string) => mounted!.target.querySelector(`[aria-label="${label}"]`) as HTMLElement;

beforeEach(() => {
  let made = 0;
  URL.createObjectURL = vi.fn(() => `blob:page-${++made}`);
  URL.revokeObjectURL = vi.fn();
  m.listPrintSets.mockResolvedValue([site]);
});
afterEach(() => {
  mounted?.destroy();
  mounted = undefined;
  vi.clearAllMocks();
});

describe('PrintAreasPanel', () => {
  it('lists the first set’s areas in sheet order and counts the pages to publish', async () => {
    await mountPanel();
    const rows = [...mounted!.target.querySelectorAll('.areas li')].map((li) => li.textContent);
    expect(rows[0]).toContain('1. Area 1');
    expect(rows[2]).toContain('3. Area 3');
    // Two included areas and the key page.
    expect(button('Preview 3 pages')).toBeTruthy();
    expect((mounted!.target.querySelector('input[type=text]') as HTMLInputElement).value).toBe('Site');
  });

  it('adds the map’s current view with the paper and scale of the area chosen last, in the view’s own orientation', async () => {
    m.addPrintArea.mockResolvedValue(area(4));
    await mountPanel();
    (mounted!.target.querySelectorAll('.areas .name')[0] as HTMLElement).click();
    await mounted!.settle();
    button('Add current view').click();
    await mounted!.settle();
    expect(m.addPrintArea).toHaveBeenCalledWith(1, {
      name: 'Area 4',
      // The largest box of the page's shape inside the view: narrower, never larger.
      extent: { west: expect.closeTo(10.0489, 3), south: 20, east: expect.closeTo(10.9511, 3), north: 21 },
      paper: 'letter',
      // A degree of latitude at 20° N is taller on the map than a degree of longitude is wide.
      landscape: false,
      margin: '0.5in',
      scale: null,
      bearing: 0,
      included: true,
    });
    expect(m.listPrintSets).toHaveBeenCalledTimes(2);
  });

  it('refuses the current view while the map is moving', async () => {
    await mountPanel({ ...still, moving: true });
    button('Add current view').click();
    await mounted!.settle();
    expect(m.addPrintArea).not.toHaveBeenCalled();
    expect(text()).toContain('The map is still moving.');
  });

  it('asks before deleting a set, and keeps it on Keep', async () => {
    await mountPanel();
    button('Delete set').click();
    await mounted!.settle();
    expect(text()).toContain('Delete “Site” and its 3 areas?');
    button('Keep').click();
    await mounted!.settle();
    expect(m.deletePrintSet).not.toHaveBeenCalled();
    button('Delete set').click();
    await mounted!.settle();
    ([...mounted!.target.querySelectorAll('.confirm button')].find((b) => b.textContent === 'Delete') as HTMLElement).click();
    await mounted!.settle();
    expect(m.deletePrintSet).toHaveBeenCalledWith(1);
  });

  it('reorders, leaves out and changes the scale and margins of an area', async () => {
    m.updatePrintArea.mockImplementation(async (id, a) => ({ ...area(id), ...a }));
    await mountPanel();
    labelled('Move Area 1 down').click();
    await mounted!.settle();
    expect(m.reorderPrintAreas).toHaveBeenCalledWith(1, [2, 1, 3]);
    (labelled('Include Area 3') as HTMLInputElement).click();
    await mounted!.settle();
    expect(m.updatePrintArea).toHaveBeenLastCalledWith(3, expect.objectContaining({ included: false }));
    (mounted!.target.querySelectorAll('.areas .name')[0] as HTMLElement).click();
    await mounted!.settle();
    // A typed scale sizes the area about its middle and leaves it free to resize.
    const scale = [...mounted!.target.querySelectorAll('label')]
      .find((l) => l.textContent?.includes('Scale: 1 inch in feet'))!
      .querySelector('input')!;
    scale.value = '40';
    scale.dispatchEvent(new Event('change', { bubbles: true }));
    await mounted!.settle();
    const sent = m.updatePrintArea.mock.lastCall![1];
    expect(sent.scale).toBeNull();
    expect(scaleOf(sent.extent, sent)).toBeCloseTo(480, 6);
    expect((sent.extent.west + sent.extent.east) / 2).toBeCloseTo((area(1).extent.west + area(1).extent.east) / 2, 9);
    const margins = [...mounted!.target.querySelectorAll('select')].find((s) => s.querySelector('option[value="25mm"]'))!;
    margins.value = '25mm';
    margins.dispatchEvent(new Event('change', { bubbles: true }));
    await mounted!.settle();
    expect(m.updatePrintArea).toHaveBeenLastCalledWith(1, expect.objectContaining({ margin: '25mm' }));
  });

  it('publishes the included areas, pages through the file and saves the file it showed', async () => {
    m.preparePublish.mockResolvedValue(file);
    m.printPagePreview.mockResolvedValue({ svg: '<svg/>', widthPt: 612, heightPt: 792, summary: file.summary });
    m.savePrint.mockResolvedValue({ fileName: 'Site.pdf', bytes: 4096, replaced: false, tempLeft: null });
    await mountPanel();
    button('Preview 3 pages').click();
    await mounted!.settle();
    expect(m.preparePublish).toHaveBeenCalledWith({
      setId: 1,
      title: 'Site',
      keyPage: { paper: 'letter', landscape: true, margin: '0.5in' },
      areas: [
        { id: 1, revision: 10 },
        { id: 3, revision: 30 },
      ],
      photos: [{ id: 5, lon: 0.5, lat: 0.5 }],
      drawings: [],
      imagery: { source: 'usgs' },
      items: { count: true, dateRange: false, printed: null, revised: null, notes: null, caption: null, logos: [], logoSize: 'medium', places: { count: 'left', dateRange: 'left', printed: 'left', revised: 'left' }, pictures: true, photoPages: false, highlights: [], highlightStyle: 'off', highlightSide: 'right', keepClear: true, highlightSpots: [], pinSize: 1, dateFormat: 'YYYY/MM/DD' },
    }, expect.any(Function));
    expect(text()).toContain('Page 1 of 3: Key page');
    expect(text()).toContain('Viewed 0 of 3 pages.');
    expect(button('Save PDF').disabled).toBe(true);
    // Moving on before the first page is drawn counts nothing.
    button('Next').click();
    await mounted!.settle();
    expect(m.printPagePreview).toHaveBeenCalledWith(9, 1);
    expect(text()).toContain('Page 2 of 3: Sheet 1: Area 1');
    expect(text()).toContain('Viewed 0 of 3 pages.');
    imageLoads();
    await mounted!.settle();
    expect(text()).toContain('Viewed 1 of 3 pages.');
    button('Save PDF').click();
    await mounted!.settle();
    expect(m.savePrint).toHaveBeenCalledWith(9);
    expect(text()).toContain('Saved Site.pdf.');
    // The pages stay, to be looked through and saved again.
    expect(text()).toContain('Page 2 of 3: Sheet 1: Area 1');
    button('Save PDF').click();
    await mounted!.settle();
    expect(m.savePrint).toHaveBeenCalledTimes(2);
    expect(button('Close')).not.toBeUndefined();
    button('Place areas').click();
    await mounted!.settle();
    expect(button('Preview 3 pages').disabled).toBe(false);
  });

  it('fills the bar with what native code reports, starting empty each time', async () => {
    let finish = (_: PrintPreview) => {};
    m.preparePublish.mockImplementation(() => new Promise((resolve) => (finish = resolve)));
    await mountPanel();
    const bar = () => labelled('Making the pages');
    const start = async () => {
      button('Preview 3 pages').click();
      await mounted!.settle();
      expect(bar().getAttribute('role')).toBe('progressbar');
      expect(bar().hasAttribute('aria-valuenow')).toBe(false);
      return m.preparePublish.mock.lastCall![1];
    };
    const report = await start();
    report({ stage: 'map', fraction: 0.42 });
    await mounted!.settle();
    expect(bar().getAttribute('aria-valuenow')).toBe('42');
    expect(text()).toContain('42.0%');
    expect(text()).toContain('Getting the map…');
    finish(file);
    await mounted!.settle();
    expect(bar()).toBeNull();
    expect(text()).toContain('Page 1 of 3');
    button('Place areas').click();
    await mounted!.settle();
    await start();
    // Pages are made one file at a time, so an unfinished one would hold up the next test.
    finish(file);
    await mounted!.settle();
  });

  it('counts a capture of Google’s map as part of the work', async () => {
    let finish = (_: PrintPreview) => {};
    m.preparePublish.mockImplementation(() => new Promise((resolve) => (finish = resolve)));
    let captured = () => {};
    await mountPanel(still, async (_, onpicture) => {
      onpicture(1, 2);
      await new Promise<void>((resolve) => (captured = resolve));
      onpicture(2, 2);
    });
    button('Preview 3 pages').click();
    await mounted!.settle();
    expect(labelled('Making the pages').getAttribute('aria-valuenow')).toBe('47');
    captured();
    await mounted!.settle();
    m.preparePublish.mock.lastCall![1]({ stage: 'pages', fraction: 0.5 });
    await mounted!.settle();
    expect(labelled('Making the pages').getAttribute('aria-valuenow')).toBe('97');
    finish(file);
    await mounted!.settle();
  });

  it('says so when the sets cannot be read again after a refused publish', async () => {
    m.preparePublish.mockRejectedValue('The print set changed.');
    m.listPrintSets.mockResolvedValueOnce([site]).mockRejectedValueOnce('locked');
    await mountPanel();
    button('Preview 3 pages').click();
    await mounted!.settle();
    expect(text()).toContain('The print set changed.');
    expect(text()).toContain('could not be read (locked)');
    expect(button('Preview 3 pages').disabled).toBe(true);
  });

  it('shows why a publish was refused and reads the sets again', async () => {
    m.preparePublish.mockRejectedValue("The print set's areas changed since it was shown. Refresh and try again.");
    await mountPanel();
    button('Preview 3 pages').click();
    await mounted!.settle();
    expect(text()).toContain('changed since it was shown');
    expect(m.listPrintSets).toHaveBeenCalledTimes(2);
    expect(button('Preview 3 pages')).toBeTruthy();
  });

  it('shows the stored name again when a new name is refused', async () => {
    m.renamePrintSet.mockRejectedValue('A print set already has that name.');
    await mountPanel();
    const name = mounted!.target.querySelector('input[type=text]') as HTMLInputElement;
    name.value = 'Other';
    name.dispatchEvent(new Event('change', { bubbles: true }));
    await mounted!.settle();
    expect(m.renamePrintSet).toHaveBeenCalledWith(1, 'Other');
    expect(text()).toContain('A print set already has that name.');
    expect((mounted!.target.querySelector('input[type=text]') as HTMLInputElement).value).toBe('Site');
  });

  it('counts a page only once its image is drawn, and keeps Save off on a page that failed', async () => {
    m.preparePublish.mockResolvedValue(file);
    m.printPagePreview.mockResolvedValue({ svg: '<svg/>', widthPt: 612, heightPt: 792, summary: file.summary });
    await mountPanel();
    button('Preview 3 pages').click();
    await mounted!.settle();
    imageLoads('error');
    await mounted!.settle();
    expect(text()).toContain('This page could not be shown');
    expect(text()).toContain('Viewed 0 of 3 pages.');
    expect(button('Save PDF').disabled).toBe(true);
    button('Try this page again').click();
    await mounted!.settle();
    expect(m.printPagePreview).toHaveBeenLastCalledWith(9, 0);
    imageLoads();
    await mounted!.settle();
    expect(button('Save PDF').disabled).toBe(false);
    button('Next').click();
    await mounted!.settle();
    // A new page starts not shown, whatever the last one did.
    expect(button('Save PDF').disabled).toBe(true);
    imageLoads('error');
    await mounted!.settle();
    expect(button('Save PDF').disabled).toBe(true);
    const stale = mounted!.target.querySelector('img')!;
    button('Previous').click();
    await mounted!.settle();
    // The image of the page just left finishing late changes nothing.
    stale.dispatchEvent(new Event('load'));
    await mounted!.settle();
    expect(button('Save PDF').disabled).toBe(true);
    imageLoads();
    await mounted!.settle();
    expect(text()).toContain('Viewed 1 of 3 pages.');
    expect(button('Save PDF').disabled).toBe(false);
  });

  it('never deletes a set other than the one the question named', async () => {
    const other: PrintSet = { id: 2, name: 'Yard', project: null, view: null, areas: [area(8, { setId: 2 })] };
    m.listPrintSets.mockResolvedValue([site, other]);
    await mountPanel();
    button('Delete set').click();
    await mounted!.settle();
    expect(text()).toContain('Delete “Site” and its 3 areas?');
    const picker = mounted!.target.querySelectorAll('select')[1] as HTMLSelectElement;
    picker.value = '2';
    picker.dispatchEvent(new Event('change', { bubbles: true }));
    await mounted!.settle();
    expect(text()).not.toContain('Delete “');
    expect(mounted!.target.querySelector('.confirm')).toBeNull();
    picker.value = '1';
    picker.dispatchEvent(new Event('change', { bubbles: true }));
    await mounted!.settle();
    // Coming back does not bring the old question back.
    expect(mounted!.target.querySelector('.confirm')).toBeNull();
    expect(m.deletePrintSet).not.toHaveBeenCalled();
  });

  it('keeps editing off after a change is saved but the list could not be read, until a reload works', async () => {
    m.updatePrintArea.mockResolvedValue(area(1, { paper: 'a3' }));
    m.listPrintSets.mockResolvedValueOnce([site]).mockRejectedValueOnce('disk busy');
    await mountPanel();
    (labelled('Include Area 1') as HTMLInputElement).click();
    await mounted!.settle();
    expect(text()).toContain('Your change was saved, but the sheet sets could not be read again (disk busy).');
    expect((labelled('Include Area 3') as HTMLInputElement).disabled).toBe(true);
    expect(button('Add current view').disabled).toBe(true);
    expect(button('Preview 3 pages').disabled).toBe(true);
    (labelled('Include Area 3') as HTMLInputElement).click();
    await mounted!.settle();
    expect(m.updatePrintArea).toHaveBeenCalledOnce();
    button('Reload sheet sets').click();
    await mounted!.settle();
    expect(button('Add current view').disabled).toBe(false);
    expect(mounted!.target.querySelector('[class="error"]')).toBeNull();
  });

  it('offers a reload when the sets cannot be read at first', async () => {
    m.listPrintSets.mockRejectedValueOnce('locked');
    await mountPanel();
    expect(text()).toContain('The sheet sets could not be read (locked).');
    expect(button('Add current view').disabled).toBe(true);
    button('Reload sheet sets').click();
    await mounted!.settle();
    expect(text()).toContain('1. Area 1');
    expect(button('Add current view').disabled).toBe(false);
  });

  it('drops a pending delete question when its own set changes, so the text never goes stale', async () => {
    const one: PrintSet = { id: 1, name: 'Site', project: null, view: null, areas: [area(1)] };
    const two: PrintSet = { id: 1, name: 'Site', project: null, view: null, areas: [area(1), area(4)] };
    m.listPrintSets.mockResolvedValueOnce([one]).mockResolvedValue([two]);
    m.addPrintArea.mockResolvedValue(area(4));
    await mountPanel();
    button('Delete set').click();
    await mounted!.settle();
    expect(text()).toContain('Delete “Site” and its 1 area?');
    button('Add current view').click();
    await mounted!.settle();
    expect(m.addPrintArea).toHaveBeenCalled();
    expect(text()).not.toContain('Delete “Site”');
    expect(mounted!.target.querySelector('.confirm')).toBeNull();
    expect(m.deletePrintSet).not.toHaveBeenCalled();
    // Asked again, the question counts what is stored now.
    button('Delete set').click();
    await mounted!.settle();
    expect(text()).toContain('Delete “Site” and its 2 areas?');
  });

  it('drops a pending delete question when the set is renamed or the pages are made', async () => {
    m.renamePrintSet.mockResolvedValue(undefined as never);
    m.preparePublish.mockResolvedValue(file);
    m.printPagePreview.mockResolvedValue({ svg: '<svg/>', widthPt: 792, heightPt: 612 } as never);
    await mountPanel();
    button('Delete set').click();
    await mounted!.settle();
    const name = mounted!.target.querySelector('input[type=text]') as HTMLInputElement;
    name.value = 'Renamed';
    name.dispatchEvent(new Event('change', { bubbles: true }));
    await mounted!.settle();
    expect(m.renamePrintSet).toHaveBeenCalledWith(1, 'Renamed');
    expect(mounted!.target.querySelector('.confirm')).toBeNull();
    button('Delete set').click();
    await mounted!.settle();
    button('Preview 3 pages').click();
    await mounted!.settle();
    button('Place areas').click();
    await mounted!.settle();
    expect(mounted!.target.querySelector('.confirm')).toBeNull();
    expect(m.deletePrintSet).not.toHaveBeenCalled();
  });

  it('keeps Cancel off while a two-step add and its re-read are under way', async () => {
    let created!: (s: PrintSet) => void;
    let added!: (a: PrintArea) => void;
    m.listPrintSets.mockResolvedValueOnce([]);
    m.createPrintSet.mockReturnValue(new Promise((r) => (created = r)));
    m.addPrintArea.mockReturnValue(new Promise((r) => (added = r)));
    let reread!: (e: unknown) => void;
    m.listPrintSets.mockReturnValueOnce(new Promise((_, no) => (reread = no)));
    const calls = await mountPanel();
    expect(button('Cancel').disabled).toBe(false);
    button('Add current view').click();
    await mounted!.settle();
    expect(button('Cancel').disabled).toBe(true);
    created({ id: 7, name: 'Sheet set 1', project: null, view: null, areas: [] });
    await mounted!.settle();
    expect(button('Cancel').disabled).toBe(true);
    added(area(1, { setId: 7 }));
    await mounted!.settle();
    expect(m.listPrintSets).toHaveBeenCalledTimes(2);
    expect(button('Cancel').disabled).toBe(true);
    button('Cancel').click();
    expect(calls.ondismiss).not.toHaveBeenCalled();
    // A failed re-read ends the work: Cancel and the reload come back.
    reread('locked');
    await mounted!.settle();
    expect(button('Cancel').disabled).toBe(false);
    expect(text()).toContain('Your change was saved, but the sheet sets could not be read again (locked).');
    expect(button('Reload sheet sets')).toBeTruthy();
    button('Cancel').click();
    expect(calls.ondismiss).toHaveBeenCalledTimes(1);
  });

  it('starts a set with the first area when there is none yet', async () => {
    m.listPrintSets.mockResolvedValue([]);
    m.createPrintSet.mockResolvedValue({ id: 7, name: 'Sheet set 1', project: null, view: null, areas: [] });
    m.addPrintArea.mockResolvedValue(area(1, { setId: 7 }));
    await mountPanel();
    expect(text()).toContain('No sets yet');
    button('Add current view').click();
    await mounted!.settle();
    expect(m.createPrintSet).toHaveBeenCalledWith('Sheet set 1', null);
    expect(m.addPrintArea).toHaveBeenCalledWith(7, expect.objectContaining({ name: 'Area 1' }));
  });

  it('lists the sets of the project the filter is on, and a search narrows them', async () => {
    const set = (id: number, name: string, project: number | null): PrintSet => ({ id, name, project, view: null, areas: [area(id * 10, { setId: id })] });
    m.listPrintSets.mockResolvedValue([set(1, 'Final', 4), set(2, 'Final', 5), set(3, 'Draft plan', 4), set(4, 'Loose', null)]);
    mounted = render(PrintAreasPanel, {
      host: null,
      camera: () => still,
      content: () => ({ photos: [], drawings: [], imagery: null }),
      map: null,
      imagery: false,
      projects: [
        { id: 4, name: 'North' },
        { id: 5, name: 'South' },
      ],
      filters: { ...noFilters, project: 4 },
      onshow: vi.fn(),
      ondismiss: vi.fn(),
    });
    await mounted.settle();
    const picker = () => mounted!.target.querySelectorAll('select')[1] as HTMLSelectElement;
    const names = () => [...picker().options].map((o) => o.textContent);
    // Only North's sets are listed.
    expect(names()).toEqual(['Final', 'Draft plan']);
    expect(text()).toContain('Sheet set (2 of 4)');
    // Another project's sets, then every set, by the scope.
    const scope = mounted.target.querySelectorAll('select')[0] as HTMLSelectElement;
    scope.value = 'all';
    scope.dispatchEvent(new Event('change', { bubbles: true }));
    await mounted.settle();
    expect(names()).toEqual(['Final', 'Final', 'Draft plan', 'Loose']);
    // Searching keeps the matches, and the chosen set stays in the list.
    const box = mounted.target.querySelector('input[type="search"]') as HTMLInputElement;
    box.value = 'LOOS';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    await mounted.settle();
    expect(names()).toEqual(['Final', 'Loose']);
  });

  it('puts a new set in the project the list is on', async () => {
    m.listPrintSets.mockResolvedValue([site]);
    m.createPrintSet.mockResolvedValue({ id: 8, name: 'Sheet set 2', project: 5, view: null, areas: [] });
    mounted = render(PrintAreasPanel, {
      host: null,
      camera: () => still,
      content: () => ({ photos: [], drawings: [], imagery: null }),
      map: null,
      imagery: false,
      projects: [{ id: 5, name: 'South' }],
      filters: { ...noFilters, project: 5 },
      onshow: vi.fn(),
      ondismiss: vi.fn(),
    });
    await mounted.settle();
    button('New set').click();
    await mounted.settle();
    expect(m.createPrintSet).toHaveBeenCalledWith('Sheet set 1', 5);
  });

  it('goes back to the areas when the photos change after the pages were made', async () => {
    const shown = box([{ id: 5, lon: 0.5, lat: 0.5 }]);
    m.preparePublish.mockResolvedValue(file);
    mounted = render(PrintAreasPanel, {
      host: null,
      camera: () => still,
      content: () => ({ photos: shown.value, drawings: [], imagery: null }),
      map: null,
      imagery: false,
      onshow: vi.fn(),
      ondismiss: vi.fn(),
    });
    await mounted.settle();
    button('Preview 3 pages').click();
    await mounted.settle();
    expect(mounted.target.querySelector('img')).toBeTruthy();
    shown.value = [];
    await mounted.settle();
    expect(mounted.target.querySelector('img')).toBeNull();
    expect(text()).toContain('The photos or map changed. Preview the pages again.');
  });
});
