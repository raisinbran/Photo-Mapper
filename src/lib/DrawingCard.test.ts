// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import DrawingCard from './DrawingCard.svelte';
import type { DrawingInfo } from './api';

vi.mock('./api', () => ({ api: {} }));

function card() {
  const drawing = box({
    id: 1, relPath: 'synthetic.dxf', filePresent: true, revision: 'r1',
    units: 'unitless', canOverrideUnits: true, opacity: 1, controls: [],
    warnings: [], layers: [], registration: null, knownCrs: null, crsHint: null,
  } as unknown as DrawingInfo);
  const onunit = vi.fn();
  const m = render(DrawingCard, {
    get drawing() { return drawing.value; },
    locked: false, projects: [], crs: { list: async () => [] }, onunit,
  } as never);
  const select = m.target.querySelector('select')!;
  function choose(value: string) {
    select.value = value;
    select.dispatchEvent(new Event('change', { bubbles: true }));
  }
  return { ...m, drawing, onunit, select, choose };
}

it('uses the saved DXF choice in the card and CRS picker', async () => {
  const m = card();
  try {
    expect(m.target.textContent).toContain('Choose a DXF unit override');
    m.choose('feet');
    expect(m.onunit).toHaveBeenCalledWith('feet', 'r1');
    m.drawing.value = { ...m.drawing.value, units: 'feet', revision: 'r2' };
    await m.settle();
    expect(m.select.value).toBe('feet');
    expect(m.target.textContent).toContain('international feet (DXF unit override)');
    m.drawing.value = { ...m.drawing.value, canOverrideUnits: false };
    await m.settle();
    expect(m.target.textContent).not.toContain('DXF unit override');
  } finally {
    m.destroy();
  }
});

it('requires confirmation before a unit change removes a placement', async () => {
  const m = card();
  try {
    m.drawing.value = { ...m.drawing.value, knownCrs: { name: 'Synthetic', confirmation: { kind: 'region' } } as DrawingInfo['knownCrs'] };
    await m.settle();
    m.choose('us_survey_feet');
    await m.settle();
    expect(m.onunit).not.toHaveBeenCalled();
    expect(m.target.textContent).toContain('removes this placement');
    [...m.target.querySelectorAll('button')].find(b => b.textContent === 'Change unit')!.click();
    expect(m.onunit).toHaveBeenCalledWith('us_survey_feet', 'r1');
  } finally {
    m.destroy();
  }
});

it('leaves a project box at its saved value when the change fails', async () => {
  const drawing = { id: 1, relPath: 's.dxf', filePresent: true, revision: 'r1', units: 'meters', canOverrideUnits: false, opacity: 1,
    controls: [], warnings: [], layers: [], registration: null, knownCrs: null, crsHint: null } as unknown as DrawingInfo;
  const projects = [{ id: 5, kind: 'project', name: 'Bridge', photoIds: [], drawingIds: [] }];
  const onproject = vi.fn(async () => { throw new Error('refused'); });
  const m = render(DrawingCard, { drawing, projects, onproject, locked: false, crs: { list: async () => [] } } as never);
  try {
    const box = [...m.target.querySelectorAll('input[type=checkbox]')].find((b) => b.closest('label')?.textContent?.includes('Bridge')) as HTMLInputElement;
    expect(box.checked).toBe(false);
    box.checked = true;
    box.dispatchEvent(new Event('change', { bubbles: true }));
    await m.settle();
    expect(onproject).toHaveBeenCalledWith(5, true);
    expect(box.checked).toBe(false);
  } finally {
    m.destroy();
  }
});
