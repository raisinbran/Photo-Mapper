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

/** What the running panel shows. Before the first event the folder picker is still open. */
export function runningView(progress: { done: number; total: number } | null): {
  stage: 'choosing' | 'copying';
  canCancel: boolean;
} {
  return progress ? { stage: 'copying', canCancel: true } : { stage: 'choosing', canCancel: false };
}

export type JobState = {
  importing: boolean;
  exportStage: 'confirm' | 'running' | 'done' | null;
  /** A source-folder relink is running (it changes where originals are read from). */
  relinking?: boolean;
  /** A library backup's folder picker or copy is running. */
  backingUp?: boolean;
  /** A restore backup picker or staging is running. */
  restoring?: boolean;
};

/** Import and export never overlap: either one blocks the other from starting. */
export const canStartImport = (s: JobState): boolean =>
  !s.importing && s.exportStage === null && !s.relinking;
export const canOpenExport = (s: JobState): boolean =>
  !s.importing && s.exportStage === null && !s.relinking;
/** A relink never overlaps an import or an export, or another relink. */
export const canRelink = (s: JobState): boolean =>
  !s.importing && s.exportStage === null && !s.relinking && !s.backingUp && !s.restoring;
/** Native pickers for backup and restore never overlap a relink picker, in either direction. */
export const canBackup = (s: JobState): boolean => !s.backingUp && !s.relinking;
export const canChooseRestore = (s: JobState): boolean => !s.restoring && !s.relinking;
/** Starting needs a confirmed selection that still has something to copy. */
export const canStartExport = (s: JobState, snapshot: ExportSnapshot): boolean =>
  !s.importing && !s.relinking && s.exportStage === 'confirm' && snapshot.items.length > 0;
