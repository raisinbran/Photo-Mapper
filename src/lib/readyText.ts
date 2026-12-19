/**
 * The "Map usable after" line in Settings > Diagnostics. The map is made again when the library
 * changes (the sample points give way to imported photos), so a reading from page start alone
 * also counts the time before that, such as a whole import. Both are shown.
 */
export function readyText(readyMs: number | null, startedMs: number | null): string {
  if (readyMs === null) return 'Not ready';
  const fromPage = `${Math.round(readyMs)} ms from page start`;
  if (startedMs === null) return fromPage;
  return `${Math.round(Math.max(0, readyMs - startedMs))} ms after the map started, ${fromPage}`;
}
