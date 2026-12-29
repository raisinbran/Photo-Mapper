import { describe, expect, it } from 'vitest';
import { captureProgress, estimateLeftMs, formatPercent, formatTimeLeft, nextProgress, pagesProgress } from './jobProgress';

describe('the whole job', () => {
  it('is what native code reports when nothing was captured first', () => {
    expect(pagesProgress({ stage: 'map', fraction: 0.4 }, false)).toEqual({ label: 'Getting the map…', fraction: 0.4 });
    expect(pagesProgress({ stage: 'pages', fraction: 0.9 }, false)).toEqual({ label: 'Making the pages…', fraction: 0.9 });
  });

  it('runs on from a capture of Google’s map to the pages without going back or finishing early', () => {
    const all = [
      captureProgress(0, 3),
      captureProgress(1, 3),
      captureProgress(3, 3),
      pagesProgress({ stage: 'pages', fraction: 0 }, true),
      pagesProgress({ stage: 'pages', fraction: 0.8 }, true),
    ].map((p) => p.fraction);
    expect(all[0]).toBe(0);
    expect(all).toEqual([...all].sort((a, b) => a - b));
    expect(all.at(-1)).toBeLessThan(1);
    expect(captureProgress(0, 0).fraction).toBe(0);
  });

  it('never goes back', () => {
    const at = (fraction: number) => ({ label: 'x', fraction });
    expect(nextProgress(null, at(0.2))).toEqual(at(0.2));
    expect(nextProgress(at(0.5), at(0.6))).toEqual(at(0.6));
    expect(nextProgress(at(0.5), { label: 'y', fraction: 0.4 })).toEqual({ label: 'y', fraction: 0.5 });
  });
});

describe('formatPercent', () => {
  it('shows tenths, rounded down, so only a finished job reads 100', () => {
    expect(formatPercent(0)).toBe('0.0%');
    expect(formatPercent(0.4239)).toBe('42.3%');
    expect(formatPercent(0.29)).toBe('29.0%');
    expect(formatPercent(0.9999)).toBe('99.9%');
    expect(formatPercent(1)).toBe('100.0%');
    expect(formatPercent(NaN)).toBe('0.0%');
  });
});

describe('estimateLeftMs', () => {
  it('waits for 3 seconds and 3 percent, then goes by the speed so far', () => {
    expect(estimateLeftMs(0.5, 2_999)).toBeNull();
    expect(estimateLeftMs(0.029, 60_000)).toBeNull();
    expect(estimateLeftMs(0.25, 10_000)).toBe(30_000);
    expect(estimateLeftMs(1, 10_000)).toBe(0);
  });
});

describe('formatTimeLeft', () => {
  it('gives seconds in fives, then minutes, then hours', () => {
    expect(formatTimeLeft(0)).toBe('<5 s left');
    expect(formatTimeLeft(5_000)).toBe('<5 s left');
    expect(formatTimeLeft(21_000)).toBe('~25 s left');
    expect(formatTimeLeft(55_000)).toBe('~55 s left');
    expect(formatTimeLeft(56_000)).toBe('~1 min left');
    expect(formatTimeLeft(150_000)).toBe('~3 min left');
    expect(formatTimeLeft(72 * 60_000)).toBe('~1 h 12 min left');
    expect(formatTimeLeft(120 * 60_000)).toBe('~2 h left');
  });
});
