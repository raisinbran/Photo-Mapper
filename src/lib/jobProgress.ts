/**
 * What the bar over the Publish view says while the pages are made: the share done and the time
 * left, both from work the app has really finished (see `src-tauri/src/print/progress.rs`).
 */

/** How far native code has come with the pages: the stage, and the share of its work done. */
export type PagesProgress = { stage: 'map' | 'pages'; fraction: number };

/**
 * The part of the whole that capturing Google's map takes. Each of its pictures waits a second or
 * more for Google's page to draw; making the pages from them takes a moment.
 */
export const CAPTURE_SHARE = 0.95;

export type JobProgress = { label: string; fraction: number };

const GETTING_MAP = 'Getting the map…';

/** The whole job once `done` of `total` pictures of Google's map are taken. */
export function captureProgress(done: number, total: number): JobProgress {
  return { label: GETTING_MAP, fraction: total > 0 ? (CAPTURE_SHARE * done) / total : 0 };
}

/** The whole job from what native code reports, after a capture of Google's map or without one. */
export function pagesProgress(p: PagesProgress, captured: boolean, onePage = false): JobProgress {
  const from = captured ? CAPTURE_SHARE : 0;
  return {
    label: p.stage === 'map' ? GETTING_MAP : onePage ? 'Making the page…' : 'Making the pages…',
    fraction: from + (1 - from) * p.fraction,
  };
}

/** The newer report, or the shown one's share if the newer says less: the bar never goes back. */
export function nextProgress(shown: JobProgress | null, report: JobProgress): JobProgress {
  return shown && report.fraction < shown.fraction ? { ...report, fraction: shown.fraction } : report;
}

/** "42.3%", rounded down so it never says more than is done. */
export function formatPercent(fraction: number): string {
  const clamped = Number.isFinite(fraction) ? Math.min(1, Math.max(0, fraction)) : 0;
  return `${(Math.floor(clamped * 1000 + 1e-9) / 10).toFixed(1)}%`;
}

/**
 * The job must be this far in, and have run this long, before its speed says anything about the
 * rest. Scribe waits 30 seconds, for work of many minutes; pages often take less than that in all.
 */
export const ESTIMATE_MIN_FRACTION = 0.03;
export const ESTIMATE_MIN_MS = 3_000;

/** Time left at the speed so far, or null while there is too little to judge it from. */
export function estimateLeftMs(fraction: number, elapsedMs: number): number | null {
  if (!(fraction >= ESTIMATE_MIN_FRACTION) || !(elapsedMs >= ESTIMATE_MIN_MS)) return null;
  return (elapsedMs / fraction) * Math.max(0, 1 - fraction);
}

/**
 * "~2 min left", "~25 s left", "<5 s left". The tilde marks an estimate. Seconds go in steps of
 * five, so the text does not flicker with every report.
 */
export function formatTimeLeft(ms: number): string {
  const seconds = Math.ceil(ms / 5_000) * 5;
  if (seconds <= 5) return '<5 s left';
  if (seconds < 60) return `~${seconds} s left`;
  const minutes = Math.round(ms / 60_000);
  if (minutes < 60) return `~${Math.max(1, minutes)} min left`;
  const rest = minutes % 60;
  return `~${Math.floor(minutes / 60)} h${rest ? ` ${rest} min` : ''} left`;
}
