// Times the filter path in bench runs. Kept free of Svelte and MapLibre so the sequencing can be
// tested with fakes: a sample counts only if it started from a confirmed settled map, the map
// settled again, and the photo counts came out as intended.

export type Step = 'hide' | 'restore';

export type FilterBenchDeps = {
  now: () => number;
  /** True once the map is confirmed settled and warm; false if it did not settle in time. */
  baseline: () => Promise<boolean>;
  /** Called before the change; resolves true when the map next settles, false on timeout. */
  mapSettledAfterChange: () => Promise<boolean>;
  /** Applies the filter for this step. */
  change: (step: Step) => void;
  /** Resolves when the list and counts are updated on screen. */
  uiUpdated: () => Promise<void>;
  /** True when the visible counts are what the step should produce. */
  countsOk: (step: Step) => boolean;
  /** False if something else could have distorted timing, such as online tiles being on. */
  isolated: () => boolean;
};

export type FilterBenchResult = {
  /** Median ms from the filter change to the list and counts being updated; -1 with no valid sample. */
  uiP50Ms: number;
  /** Median ms from the filter change to the map settling again; -1 with no valid sample. */
  idleP50Ms: number;
  valid: number;
  total: number;
};

const median = (xs: number[]) => {
  if (xs.length === 0) return -1;
  const s = [...xs].sort((a, b) => a - b);
  const mid = s.length >> 1;
  return s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2;
};

export async function runFilterBench(deps: FilterBenchDeps, cycles = 5): Promise<FilterBenchResult> {
  const ui: number[] = [];
  const idle: number[] = [];
  let total = 0;
  for (let c = 0; c < cycles; c++) {
    for (const step of ['hide', 'restore'] as const) {
      total++;
      if (!deps.isolated() || !(await deps.baseline())) {
        // Still apply the step so the next sample starts from the state it expects.
        deps.change(step);
        await deps.uiUpdated();
        continue;
      }
      const t0 = deps.now();
      const settled = deps.mapSettledAfterChange();
      deps.change(step);
      await deps.uiUpdated();
      const uiMs = deps.now() - t0;
      const mapOk = await settled;
      const idleMs = deps.now() - t0;
      if (mapOk && deps.countsOk(step)) {
        ui.push(uiMs);
        idle.push(idleMs);
      }
    }
  }
  return { uiP50Ms: median(ui), idleP50Ms: median(idle), valid: ui.length, total };
}
