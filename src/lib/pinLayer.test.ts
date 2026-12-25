// @vitest-environment happy-dom
import { describe, expect, it, vi } from 'vitest';
import { buildPinElement, fillPinElement, COUNT_FADE_MS } from './pinLayer';
import type { Pin } from './pins';

describe('a pin count that changes', () => {
  const photo = (id: number) => ({ id, lon: 0, lat: 0, rev: null, label: `p${id}` }) as Pin['members'][number];
  const pin = (n: number): Pin => ({ id: 1, lon: 0, lat: 0, front: 1, members: Array.from({ length: n }, (_, i) => photo(i + 1)) });

  it('keeps the old number for its fade beside the new one', () => {
    vi.useFakeTimers();
    const e = buildPinElement();
    const texts = (of: string) => [...e.el.querySelectorAll(of)].map((n) => n.textContent);
    fillPinElement(e, pin(51), undefined, null);
    expect(texts('.pm-pin-count-going')).toEqual([]);
    fillPinElement(e, pin(28), undefined, null);
    expect(texts('.pm-pin-count')).toEqual(['28']);
    expect(texts('.pm-pin-count-going')).toEqual(['51']);
    vi.advanceTimersByTime(COUNT_FADE_MS);
    expect(texts('.pm-pin-count-going')).toEqual([]);
    fillPinElement(e, pin(1), undefined, null);
    expect(e.badge.hidden).toBe(true);
    expect(texts('.pm-pin-count-going')).toEqual(['28']);
    vi.useRealTimers();
  });
});
