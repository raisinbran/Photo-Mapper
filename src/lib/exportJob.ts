import type { ConflictPolicy, ExportOutcome, ExportPreview, ExportReport, Point } from './api';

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
  replaced: 'Replaced the file that was there',
  skippedChanged: 'Skipped: the file in the folder changed after the preview',
  skippedExists: 'Skipped: a file with this name, or one this folder treats as the same name, was already there',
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
    const note = r.tempLeft ? ` (temporary file ${r.tempLeft} could not be removed from the folder)` : '';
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
  exportStage: 'confirm' | 'running' | 'review' | 'done' | null;
  /** A source-folder relink is running (it changes where originals are read from). */
  relinking?: boolean;
  /** A library backup's folder picker or copy is running. */
  backingUp?: boolean;
  /** A restore backup picker or staging is running. */
  restoring?: boolean;
  /** Photos are being removed, or the list is reloading after a removal. */
  removing?: boolean;
  /** No list load has applied since a removal, so the list may still show removed photos. */
  listStale?: boolean;
};

/** Import and export never overlap: either one blocks the other from starting. */
export const canStartImport = (s: JobState): boolean =>
  !s.importing && s.exportStage === null && !s.relinking && !s.removing;
/** An export never opens on a list that a removal is still changing, or that may show removed photos. */
export const canOpenExport = (s: JobState): boolean =>
  !s.importing && s.exportStage === null && !s.relinking && !s.removing && !s.listStale;
/** A relink never overlaps an import or an export, or another relink. */
export const canRelink = (s: JobState): boolean =>
  !s.importing && s.exportStage === null && !s.relinking && !s.backingUp && !s.restoring && !s.removing;
/**
 * Removing photos waits for every job that reads the library's photos or their files, and for a
 * list that may still show photos already removed.
 */
export const canRemovePhotos = (s: JobState): boolean =>
  !s.importing &&
  s.exportStage === null &&
  !s.relinking &&
  !s.backingUp &&
  !s.restoring &&
  !s.removing &&
  !s.listStale;
/** Native pickers for backup and restore never overlap a relink picker, in either direction. */
export const canBackup = (s: JobState): boolean => !s.backingUp && !s.relinking;
export const canChooseRestore = (s: JobState): boolean => !s.restoring && !s.relinking;
/** Starting needs a confirmed selection that still has something to copy. */
export const canStartExport = (s: JobState, snapshot: ExportSnapshot): boolean =>
  !s.importing && !s.relinking && s.exportStage === 'confirm' && snapshot.items.length > 0;
/** Choosing a folder and running the copy are separate steps; the second needs a preview. */
export const canRunExport = (s: JobState, snapshot: ExportSnapshot): boolean =>
  !s.importing && !s.relinking && s.exportStage === 'review' && snapshot.items.length > 0;

export type PreviewSummary = {
  /** Photos with no file of that name in the folder. */
  fresh: number;
  identical: number;
  different: number;
  /** Folders, links or unreadable files at a name: never replaced. */
  blocked: number;
  sharedNames: number;
  /** Replace is offered only when some existing file differs. */
  canReplace: boolean;
  /** Skip and Keep both matter whenever any name is taken or shared. */
  hasConflicts: boolean;
};

export function summarizePreview(p: ExportPreview): PreviewSummary {
  const n = (k: string) => p.conflicts.filter((c) => c.kind === k).length;
  const different = n('different');
  return {
    fresh: p.total - p.conflicts.length - p.sharedNames,
    identical: n('identical'),
    different,
    blocked: n('notAFile') + n('unverifiable'),
    sharedNames: p.sharedNames,
    canReplace: different > 0,
    hasConflicts: p.conflicts.length + p.sharedNames > 0,
  };
}

/** How many files the export will write under the chosen policy; the review headline must match the copy step. */
export function willCopy(s: PreviewSummary, policy: ConflictPolicy): number {
  if (policy === 'rename') return s.fresh + s.identical + s.different + s.blocked + s.sharedNames;
  if (policy === 'replace') return s.fresh + s.different + s.sharedNames;
  return s.fresh;
}

/** What each kind of conflict will do under the chosen policy; only kinds that occur are listed. */
export function policyNotes(s: PreviewSummary, policy: ConflictPolicy): string[] {
  const keepBoth = policy === 'rename';
  const notes: string[] = [];
  const num = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  if (s.different > 0) {
    notes.push(
      policy === 'replace'
        ? `${num(s.different, 'file', 'files')} with different contents will be replaced.`
        : keepBoth
          ? `${num(s.different, 'photo', 'photos')} with a different file of that name saved as “name (2)”.`
          : `${num(s.different, 'photo', 'photos')} with a different file of that name skipped; the file there stays.`,
    );
  }
  if (s.identical > 0) {
    notes.push(
      keepBoth
        ? `${num(s.identical, 'photo', 'photos')} already there with identical contents saved again as “name (2)”.`
        : `${s.identical} already there with identical contents, left alone.`,
    );
  }
  if (s.blocked > 0) {
    notes.push(
      keepBoth
        ? `${num(s.blocked, 'photo', 'photos')} matching a folder, link, read-only or unreadable file saved as “name (2)”.`
        : `${s.blocked} match a folder, link, read-only or unreadable file; skipped and never replaced.`,
    );
  }
  if (s.sharedNames > 0) {
    notes.push(
      policy === 'skip'
        ? `${s.sharedNames} share a name with an earlier photo in this export and are skipped.`
        : `${s.sharedNames} share a name with an earlier photo in this export and are saved as “name (2)”.`,
    );
  }
  return notes;
}

/** Replace is never the default and falls back to Skip when it is not on offer. */
export function effectivePolicy(choice: ConflictPolicy, s: PreviewSummary): ConflictPolicy {
  return choice === 'replace' && !s.canReplace ? 'skip' : choice;
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(1)} MB`;
}
