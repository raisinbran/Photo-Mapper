import type { ExportOutcome, ExportReport, Point } from './api';

/** The photos an export was confirmed for. Later filter, scope or import changes never alter it. */
export type ExportSnapshot = {
  items: { id: number; label: string }[];
  /** Listed photos left out because their original is known to be missing. */
  missing: number;
};

export function snapshotForExport(listed: Point[]): ExportSnapshot {
  const present = listed.filter((p) => !p.missing);
  return {
    items: present.map((p) => ({ id: p.id, label: p.label })),
    missing: listed.length - present.length,
  };
}

const OUTCOME_TEXT: Record<ExportOutcome, string> = {
  copied: 'Copied',
  skippedExists: 'Skipped: a file with this name was already there',
  sourceUnavailable: 'Not copied: the original could not be read',
  sourceChanged: 'Not copied: the original changed since import',
  writeFailed: 'Not copied: could not be written to the folder',
  notStarted: 'Not started (export was cancelled)',
};

export type ResultRow = { id: number; label: string; text: string };

/** One row per confirmed photo, in order, with the saved name for copies. */
export function resultRows(report: ExportReport, snapshot: ExportSnapshot): ResultRow[] {
  const labels = new Map(snapshot.items.map((i) => [i.id, i.label]));
  return report.results.map((r) => {
    const label = labels.get(r.id) ?? `Photo ${r.id}`;
    const saved = r.outcome === 'copied' && r.savedAs && r.savedAs !== label ? ` as ${r.savedAs}` : '';
    const note = r.tempLeft ? ' (a temporary file could not be removed from the folder)' : '';
    return { id: r.id, label, text: `${OUTCOME_TEXT[r.outcome]}${saved}${note}` };
  });
}
