import { describe, expect, it } from 'vitest';
import { readyText } from './readyText';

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
