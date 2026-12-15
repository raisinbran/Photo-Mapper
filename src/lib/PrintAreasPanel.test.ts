// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import PrintAreasPanel from './PrintAreasPanel.svelte';
import { api, type PrintArea, type PrintPreview, type PrintSet } from './api';
import type { CameraState } from './printJob';

vi.mock('./api', () => ({
  api: {
    listPrintSets: vi.fn(),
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
  scale: null,
  included: true,
  revision: id * 10,
  ...over,
});
const site: PrintSet = { id: 1, name: 'Site', areas: [area(1), area(2, { included: false }), area(3)] };
const file: PrintPreview = {
  token: 9,
  svg: '<svg xmlns="http://www.w3.org/2000/svg"/>',
  widthPt: 792,
  heightPt: 612,
  summary: { photos: 1, paths: 0, mapBox: [0, 0, 1, 1], scaleBarM: 10 },
  suggestedName: 'Site.pdf',
  bytes: 4096,
  pages: 3,
};
const still: CameraState = { moving: false, bearing: 0, pitch: 0, bounds: { west: 10, south: 20, east: 11, north: 21 } };

let mounted: ReturnType<typeof render> | undefined;
async function mountPanel(camera: CameraState | null = still) {
  const calls = { onshow: vi.fn(), ondismiss: vi.fn() };
  mounted = render(PrintAreasPanel, {
    host: null,
    camera: () => camera,
    content: () => ({ photos: [{ id: 5, lon: 0.5, lat: 0.5 }], drawings: [] }),
    ...calls,
  });
  await mounted.settle();
  return calls;
}
const text = () => mounted!.target.textContent ?? '';
const button = (label: string) =>
  [...mounted!.target.querySelectorAll('button')].find((b) => b.textContent?.trim().startsWith(label)) as HTMLButtonElement;
const labelled = (label: string) => mounted!.target.querySelector(`[aria-label="${label}"]`) as HTMLElement;

beforeEach(() => {
  URL.createObjectURL = vi.fn(() => 'blob:page');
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

  it('adds the map’s current view with the page settings of the area chosen last', async () => {
    m.addPrintArea.mockResolvedValue(area(4));
    await mountPanel();
    (mounted!.target.querySelectorAll('.areas .name')[0] as HTMLElement).click();
    await mounted!.settle();
    button('Add current view').click();
    await mounted!.settle();
    expect(m.addPrintArea).toHaveBeenCalledWith(1, {
      name: 'Area 4',
      extent: { west: 10, south: 20, east: 11, north: 21 },
      paper: 'letter',
      landscape: true,
      scale: null,
      included: true,
    });
    expect(m.listPrintSets).toHaveBeenCalledTimes(2);
  });

  it('refuses the current view while the map is moving', async () => {
    await mountPanel({ ...still, moving: true });
    button('Add current view').click();
    await mounted!.settle();
    expect(m.addPrintArea).not.toHaveBeenCalled();
    expect(text()).toContain('The map is still moving. Try again once it stops.');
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

  it('reorders, leaves out and changes the scale of an area', async () => {
    m.updatePrintArea.mockImplementation(async (id, a) => ({ ...area(id), ...a }));
    await mountPanel();
    labelled('Move Area 1 down').click();
    await mounted!.settle();
    expect(m.reorderPrintAreas).toHaveBeenCalledWith(1, [2, 1, 3]);
    (labelled('Print Area 3') as HTMLInputElement).click();
    await mounted!.settle();
    expect(m.updatePrintArea).toHaveBeenLastCalledWith(3, expect.objectContaining({ included: false }));
    (mounted!.target.querySelectorAll('.areas .name')[0] as HTMLElement).click();
    await mounted!.settle();
    const scale = [...mounted!.target.querySelectorAll('select')].find((s) => s.querySelector('option[value=fit]'))!;
    scale.value = '480';
    scale.dispatchEvent(new Event('change', { bubbles: true }));
    await mounted!.settle();
    expect(m.updatePrintArea).toHaveBeenLastCalledWith(1, expect.objectContaining({ scale: 480 }));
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
      keyPage: { paper: 'letter', landscape: true },
      areas: [
        { id: 1, revision: 10 },
        { id: 3, revision: 30 },
      ],
      photos: [{ id: 5, lon: 0.5, lat: 0.5 }],
      drawings: [],
    });
    expect(text()).toContain('Page 1 of 3: Key page');
    expect(button('Save PDF').disabled).toBe(true);
    button('Next').click();
    await mounted!.settle();
    expect(m.printPagePreview).toHaveBeenCalledWith(9, 1);
    expect(text()).toContain('Page 2 of 3: Sheet 1: Area 1');
    expect(text()).toContain('You have looked at 2 of 3 pages.');
    mounted!.target.querySelector('img')!.dispatchEvent(new Event('load'));
    await mounted!.settle();
    button('Save PDF').click();
    await mounted!.settle();
    expect(m.savePrint).toHaveBeenCalledWith(9);
    expect(text()).toContain('Saved Site.pdf.');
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

  it('starts a set with the first area when there is none yet', async () => {
    m.listPrintSets.mockResolvedValue([]);
    m.createPrintSet.mockResolvedValue({ id: 7, name: 'Print set 1', areas: [] });
    m.addPrintArea.mockResolvedValue(area(1, { setId: 7 }));
    await mountPanel();
    expect(text()).toContain('No sets yet');
    button('Add current view').click();
    await mounted!.settle();
    expect(m.createPrintSet).toHaveBeenCalledWith('Print set 1');
    expect(m.addPrintArea).toHaveBeenCalledWith(7, expect.objectContaining({ name: 'Area 1' }));
  });
});
