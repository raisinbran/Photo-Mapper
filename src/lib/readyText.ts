/**
 * The "Map usable after" line in Help > About > Details for bug reports. The map is made again when the library
 * changes (the sample points give way to imported photos), so a reading from page start alone
 * also counts the time before that, such as a whole import. Both are shown.
 */
export function readyText(readyMs: number | null, startedMs: number | null): string {
  if (readyMs === null) return 'Not ready';
  const fromPage = `${Math.round(readyMs)} ms from page start`;
  if (startedMs === null) return fromPage;
  return `${Math.round(Math.max(0, readyMs - startedMs))} ms after the map started, ${fromPage}`;
}

/** The map shown now: when it was made and when it was first idle, in ms from page start. */
export type Readiness = { readyMs: number | null; startedMs: number | null };

/** A map was made: nothing is ready yet, so no earlier map's time is shown for it. */
export function mapStarted(startedMs: number): Readiness {
  return { readyMs: null, startedMs };
}

/** A map reports ready. A report from a map that has since been replaced changes nothing. */
export function mapReady(now: Readiness, readyMs: number, startedMs: number): Readiness {
  return now.startedMs === startedMs ? { readyMs, startedMs } : now;
}
