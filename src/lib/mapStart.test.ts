import { describe, expect, it, vi } from 'vitest';
import { createStartGuard } from './mapStart';

describe('createStartGuard', () => {
  it('shows an error that persists past the grace period', () => {
    vi.useFakeTimers();
    const shown: (string | null)[] = [];
    const g = createStartGuard((m) => shown.push(m), 1000);
    g.error('boom');
    vi.advanceTimersByTime(999);
    expect(shown).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(shown).toEqual(['boom']);
    vi.useRealTimers();
  });

  it('never shows an error when the map loads within the grace period', () => {
    vi.useFakeTimers();
    const shown: (string | null)[] = [];
    const g = createStartGuard((m) => shown.push(m), 1000);
    g.error('cancelled by a resize');
    g.loaded();
    vi.advanceTimersByTime(5000);
    expect(shown).toEqual([null]);
    vi.useRealTimers();
  });

  it('clears an error that was already shown when the map loads late', () => {
    vi.useFakeTimers();
    const shown: (string | null)[] = [];
    const g = createStartGuard((m) => shown.push(m), 1000);
    g.error('slow');
    vi.advanceTimersByTime(1000);
    g.loaded();
    expect(shown).toEqual(['slow', null]);
    g.error('after load');
    vi.advanceTimersByTime(5000);
    expect(shown).toEqual(['slow', null]);
    vi.useRealTimers();
  });

  it('shows nothing after dispose', () => {
    vi.useFakeTimers();
    const shown: (string | null)[] = [];
    const g = createStartGuard((m) => shown.push(m), 1000);
    g.error('x');
    g.dispose();
    vi.advanceTimersByTime(5000);
    expect(shown).toEqual([]);
    vi.useRealTimers();
  });

  it('is not postponed by repeated errors', () => {
    vi.useFakeTimers();
    const shown: (string | null)[] = [];
    const g = createStartGuard((m) => shown.push(m), 1000);
    g.error('first');
    for (let i = 0; i < 9; i++) {
      vi.advanceTimersByTime(100);
      g.error('again');
    }
    vi.advanceTimersByTime(100);
    expect(shown).toEqual(['first']);
    vi.useRealTimers();
  });
});
