// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import KnownCrsPicker from './KnownCrsPicker.svelte';
import type { CrsDef, CrsSuggestions, DrawingInfo } from './api';

vi.mock('./api', () => ({ api: {} }));

const drawing = { id: 1, revision: 'r1', units: 'us_survey_feet', knownCrs: null, crsHint: null } as unknown as DrawingInfo;
const answer: CrsSuggestions = {
  note: null,
  items: [
    {
      code: 'EPSG:2236',
      plain: 'Florida East, US survey feet',
      name: 'NAD83 / Florida East (US survey feet)',
      also: [{ code: 'EPSG:2881', name: 'NAD83(HARN) / Florida East (US survey feet)' }],
      readAs: 'us_survey_feet',
      unitsGuessed: false,
      distanceKm: 0.4,
      close: true,
      why: 'Read as US survey feet, it puts the drawing 0.4 km from the nearest photo with a location.',
      datumNote: 'No datum grid is applied.',
    },
  ],
};
let mounted: ReturnType<typeof render> | undefined;
afterEach(() => {
  mounted?.destroy();
  mounted = undefined;
});

const def = (code: string, name: string): CrsDef => ({
  code,
  name,
  unit: 'us_survey_feet',
  area: [-82.33, 24.41, -79.97, 30.83],
  datumNote: null,
});
const catalog = [
  def('EPSG:2236', 'NAD83 / Florida East (US survey feet)'),
  def('EPSG:2881', 'NAD83(HARN) / Florida East (US survey feet)'),
  def('EPSG:2260', 'NAD83 / New York East (ftUS)'),
  def('EPSG:3424', 'NAD83 / New Jersey (ftUS)'),
];

function mountPicker(
  fromPhotos: () => Promise<CrsSuggestions>,
  extra: Partial<{ suggest: () => Promise<CrsDef[]>; place: ReturnType<typeof vi.fn>; drawing: { value: DrawingInfo } }> = {},
) {
  const d = extra.drawing ?? box(drawing);
  const place = extra.place ?? vi.fn();
  mounted = render(KnownCrsPicker, {
    get drawing() {
      return d.value;
    },
    locked: false,
    crs: { list: async () => catalog, suggest: extra.suggest ?? (async () => []), place, fromPhotos },
  } as never);
  return { m: mounted, place, d };
}
const button = (m: NonNullable<typeof mounted>) =>
  [...m.target.querySelectorAll('button')].find((b) => b.textContent?.includes('Suggest from my photos'))!;

describe('KnownCrsPicker suggestions', () => {
  it('shows a plain name, a reason and the datum choices after asking', async () => {
    const { m } = mountPicker(async () => answer);
    expect(m.target.textContent).not.toContain('Florida East');
    button(m).click();
    await m.settle();
    expect(m.target.textContent).toContain('Florida East, US survey feet');
    expect(m.target.textContent).toContain('Close fit');
    expect(m.target.textContent).toContain('0.4 km from the nearest photo');
    const radios = [...m.target.querySelectorAll<HTMLInputElement>('input[type="radio"][name^="datum-"]')];
    expect(radios.map((r) => r.value)).toEqual(['EPSG:2236', 'EPSG:2881']);
    expect(m.target.textContent).toContain('NAD83(HARN)');
    // Asking never places the drawing: placing still needs its own confirmation.
    expect(m.target.textContent).toContain('not proof');
  });

  it('shows the reason when nothing fits, and an error when the lookup fails', async () => {
    const { m } = mountPicker(async () => ({ items: [], note: 'No photo in the library has a location yet.' }));
    button(m).click();
    await m.settle();
    expect(m.target.textContent).toContain('No photo in the library has a location yet.');
    m.destroy();
    const { m: f } = mountPicker(async () => Promise.reject('library busy'));
    button(f).click();
    await f.settle();
    expect(f.target.textContent).toContain('library busy');
  });

  it('a region lookup started while the photo lookup is pending does not strand it', async () => {
    let finish!: (a: CrsSuggestions) => void;
    const { m } = mountPicker(() => new Promise((r) => (finish = r)), { suggest: async () => catalog });
    button(m).click();
    await m.settle();
    expect(button(m).disabled).toBe(true);
    const inputs = [...m.target.querySelectorAll<HTMLInputElement>('input[aria-label^="Region"]')];
    ['-80.3', '26.0', '-80.0', '26.3'].forEach((v, i) => {
      inputs[i].value = v;
      inputs[i].dispatchEvent(new Event('input', { bubbles: true }));
    });
    [...m.target.querySelectorAll('button')].find((b) => b.textContent?.includes('Suggest systems for this region'))!.click();
    await m.settle();
    finish(answer);
    await m.settle();
    expect(button(m).disabled).toBe(false);
    expect(m.target.textContent).toContain('Florida East, US survey feet');
  });

  it('drops suggestions, and ignores a lookup in flight, when the drawing is reloaded', async () => {
    let finish!: (a: CrsSuggestions) => void;
    const calls: (() => Promise<CrsSuggestions>)[] = [async () => answer, () => new Promise((r) => (finish = r))];
    const d = box(drawing);
    const { m } = mountPicker(() => calls.shift()!(), { drawing: d });
    button(m).click();
    await m.settle();
    expect(m.target.textContent).toContain('Florida East, US survey feet');
    d.value = { ...drawing, revision: 'r2' } as DrawingInfo;
    await m.settle();
    expect(m.target.textContent).not.toContain('Florida East, US survey feet');
    // A lookup for the old numbers that answers after a reload shows nothing.
    button(m).click();
    await m.settle();
    d.value = { ...drawing, revision: 'r3' } as DrawingInfo;
    await m.settle();
    finish(answer);
    await m.settle();
    expect(m.target.textContent).not.toContain('Florida East, US survey feet');
    expect(button(m).disabled).toBe(false);
  });

  it('choosing an offered datum still needs an explicit placement with a region', async () => {
    const place = vi.fn().mockResolvedValue({});
    const { m } = mountPicker(async () => answer, { place });
    button(m).click();
    await m.settle();
    const harn = m.target.querySelector<HTMLInputElement>('input[type="radio"][value="EPSG:2881"]')!;
    harn.click();
    harn.dispatchEvent(new Event('change', { bubbles: true }));
    await m.settle();
    expect(place).not.toHaveBeenCalled();
    const inputs = [...m.target.querySelectorAll<HTMLInputElement>('input[aria-label^="Region"]')];
    ['-80.3', '26.0', '-80.0', '26.3'].forEach((v, i) => {
      inputs[i].value = v;
      inputs[i].dispatchEvent(new Event('input', { bubbles: true }));
    });
    [...m.target.querySelectorAll('button')].find((b) => b.textContent?.includes('Place with this system'))!.click();
    await m.settle();
    expect(place).toHaveBeenCalledWith(
      'EPSG:2881',
      { kind: 'region', region: [-80.3, 26.0, -80.0, 26.3] },
      'r1',
    );
  });

  it('cannot change the datum while a placement is running', async () => {
    let finish!: (v: object) => void;
    const place = vi.fn(() => new Promise((r) => (finish = r)));
    const { m } = mountPicker(async () => answer, { place });
    button(m).click();
    await m.settle();
    m.target.querySelector<HTMLInputElement>('input[type="radio"][value="EPSG:2236"]')!.click();
    await m.settle();
    const inputs = [...m.target.querySelectorAll<HTMLInputElement>('input[aria-label^="Region"]')];
    ['-80.3', '26.0', '-80.0', '26.3'].forEach((v, i) => {
      inputs[i].value = v;
      inputs[i].dispatchEvent(new Event('input', { bubbles: true }));
    });
    [...m.target.querySelectorAll('button')].find((b) => b.textContent?.includes('Place with this system'))!.click();
    await m.settle();
    expect(m.target.querySelector<HTMLInputElement>('input[type="radio"][value="EPSG:2881"]')!.disabled).toBe(true);
    finish({});
    await m.settle();
    expect(m.target.querySelector<HTMLInputElement>('input[type="radio"][value="EPSG:2881"]')!.disabled).toBe(false);
  });

  it('keeps New Jersey and New York East apart and submits the exact code chosen', async () => {
    const place = vi.fn().mockResolvedValue({});
    const shared: CrsSuggestions = {
      note: null,
      items: [
        {
          ...answer.items[0],
          code: 'EPSG:2260',
          plain: 'New York East, US survey feet',
          name: 'NAD83 / New York East (ftUS)',
          also: [{ code: 'EPSG:3424', name: 'NAD83 / New Jersey (ftUS)' }],
        },
      ],
    };
    const { m } = mountPicker(async () => shared, { place });
    button(m).click();
    await m.settle();
    const labels = [...m.target.querySelectorAll('label.check')].map((l) => l.textContent?.trim());
    expect(labels).toContain('NAD83 / New Jersey (ftUS) (EPSG:3424)');
    expect(labels).toContain('NAD83 / New York East (ftUS) (EPSG:2260)');
    m.target.querySelector<HTMLInputElement>('input[type="radio"][value="EPSG:3424"]')!.click();
    await m.settle();
    const inputs = [...m.target.querySelectorAll<HTMLInputElement>('input[aria-label^="Region"]')];
    ['-74.4', '40.9', '-74.0', '41.1'].forEach((v, i) => {
      inputs[i].value = v;
      inputs[i].dispatchEvent(new Event('input', { bubbles: true }));
    });
    [...m.target.querySelectorAll('button')].find((b) => b.textContent?.includes('Place with this system'))!.click();
    await m.settle();
    expect(place).toHaveBeenCalledWith('EPSG:3424', { kind: 'region', region: [-74.4, 40.9, -74.0, 41.1] }, 'r1');
  });
});
