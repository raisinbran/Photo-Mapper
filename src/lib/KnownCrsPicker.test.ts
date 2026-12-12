// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import KnownCrsPicker from './KnownCrsPicker.svelte';
import type { CrsSuggestions, DrawingInfo } from './api';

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

function mountPicker(fromPhotos: () => Promise<CrsSuggestions>, d = drawing) {
  mounted = render(KnownCrsPicker, {
    drawing: d,
    locked: false,
    crs: { list: async () => [], suggest: async () => [], place: vi.fn(), fromPhotos },
  });
  return mounted;
}
const button = (m: NonNullable<typeof mounted>) =>
  [...m.target.querySelectorAll('button')].find((b) => b.textContent?.includes('Suggest from my photos'))!;

describe('KnownCrsPicker suggestions', () => {
  it('shows a plain name, a reason and the datum choices after asking', async () => {
    const m = mountPicker(async () => answer);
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
    const m = mountPicker(async () => ({ items: [], note: 'No photo in the library has a location yet.' }));
    button(m).click();
    await m.settle();
    expect(m.target.textContent).toContain('No photo in the library has a location yet.');
    m.destroy();
    const f = mountPicker(async () => Promise.reject('library busy'));
    button(f).click();
    await f.settle();
    expect(f.target.textContent).toContain('library busy');
  });
});
