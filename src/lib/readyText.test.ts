import { describe, expect, it } from 'vitest';
import { mapReady, mapStarted, readyText, type Readiness } from './readyText';

describe('Map usable after', () => {
  it('says when the map is not ready', () => {
    expect(readyText(null, null)).toBe('Not ready');
    expect(readyText(null, 300)).toBe('Not ready');
  });

  it('times a map made at launch from its start and from page start', () => {
    expect(readyText(725.4, 310.2)).toBe('415 ms after the map started, 725 ms from page start');
  });

  it('keeps an import before the map was made out of the map\'s own time', () => {
    // The Mac V1 run (#219): the map was made again after a 1,000-photo import.
    expect(readyText(58_800, 57_900)).toBe('900 ms after the map started, 58800 ms from page start');
  });

  it('falls back to page start when the start is unknown', () => {
    expect(readyText(725, null)).toBe('725 ms from page start');
  });
});

describe('the map shown now (review P228-READY-1)', () => {
  it('shows no earlier map\'s time while a remade map loads', () => {
    let r: Readiness = mapStarted(300);
    r = mapReady(r, 725, 300);
    expect(readyText(r.readyMs, r.startedMs)).toBe('425 ms after the map started, 725 ms from page start');
    // The library changes and the map is made again: until it is idle, nothing is ready.
    r = mapStarted(57_900);
    expect(readyText(r.readyMs, r.startedMs)).toBe('Not ready');
    r = mapReady(r, 58_800, 57_900);
    expect(readyText(r.readyMs, r.startedMs)).toBe('900 ms after the map started, 58800 ms from page start');
  });

  it('ignores a ready report from a map that has been replaced', () => {
    const r = mapStarted(57_900);
    expect(mapReady(r, 725, 300)).toBe(r);
  });
});
