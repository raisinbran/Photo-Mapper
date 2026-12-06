import { describe, expect, it } from 'vitest';
import { runFilterBench, type FilterBenchDeps, type Step } from './filterBench';

function make(over: Partial<FilterBenchDeps> = {}) {
  const log: string[] = [];
  let t = 0;
  const deps: FilterBenchDeps = {
    now: () => (t += 10),
    baseline: async () => (log.push('baseline'), true),
    mapSettledAfterChange: () => (log.push('arm'), Promise.resolve(true)),
    change: (s: Step) => void log.push(`change ${s}`),
    uiUpdated: async () => void log.push('ui'),
    countsOk: () => true,
    isolated: () => true,
    ...over,
  };
  return { deps, log };
}

describe('runFilterBench', () => {
  it('confirms a settled baseline, arms the idle wait, then changes, for every sample', async () => {
    const { deps, log } = make();
    const r = await runFilterBench(deps, 1);
    expect(log).toEqual(['baseline', 'arm', 'change hide', 'ui', 'baseline', 'arm', 'change restore', 'ui']);
    expect(r.valid).toBe(2);
    expect(r.total).toBe(2);
    expect(r.uiP50Ms).toBeGreaterThan(0);
    expect(r.idleP50Ms).toBeGreaterThanOrEqual(r.uiP50Ms);
  });
  it('discards a sample whose baseline did not settle, but still applies the step', async () => {
    let n = 0;
    const { deps, log } = make({ baseline: async () => ++n !== 1 });
    const r = await runFilterBench(deps, 1);
    expect(r.valid).toBe(1);
    expect(r.total).toBe(2);
    expect(log.filter((l) => l.startsWith('change'))).toEqual(['change hide', 'change restore']);
  });
  it('discards a sample when the map never settles after the change', async () => {
    const { deps } = make({ mapSettledAfterChange: () => Promise.resolve(false) });
    const r = await runFilterBench(deps, 2);
    expect(r).toMatchObject({ valid: 0, total: 4, uiP50Ms: -1, idleP50Ms: -1 });
  });
  it('discards a sample whose counts are not what the step should produce', async () => {
    const { deps } = make({ countsOk: (s) => s !== 'restore' });
    const r = await runFilterBench(deps, 3);
    expect(r.valid).toBe(3);
    expect(r.total).toBe(6);
  });
  it('takes no samples when the run is not isolated (for example online tiles on)', async () => {
    const { deps, log } = make({ isolated: () => false });
    const r = await runFilterBench(deps, 1);
    expect(r.valid).toBe(0);
    expect(log).not.toContain('baseline');
  });
  it('reports the median of the valid samples', async () => {
    const steps = [10, 30, 20];
    let i = 0;
    let clock = 0;
    const { deps } = make({
      now: () => {
        // Each sample reads the clock twice before and once after, so advance in sample-sized jumps.
        return clock;
      },
      change: () => {
        clock += steps[i++ % 3];
      },
    });
    const r = await runFilterBench(deps, 3);
    expect(r.valid).toBe(6);
    expect(r.uiP50Ms).toBe(20);
  });
});
