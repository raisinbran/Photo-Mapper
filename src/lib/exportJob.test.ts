import { describe, expect, it } from 'vitest';
import type { ExportReport, Point } from './api';
import {
  canOpenExport,
  canStartExport,
  canRunExport,
  effectivePolicy,
  policyNotes,
  summarizePreview,
  willCopy,
  canBackup,
  canChooseRestore,
  canRelink,
  canRemovePhotos,
  canStartImport,
  resultRows,
  runningView,
  snapshotForExport,
} from './exportJob';

const pt = (id: number, label: string, missing = false): Point => ({
  id,
  label,
  lon: 1,
  lat: 2,
  flagged: false,
  missing,
  rev: 'r',
  camera: null,
  taken: null,
});

describe('export snapshot', () => {
  it('keeps the confirmed photos and counts known-missing originals separately', () => {
    const listed = [pt(1, 'a.jpg'), pt(2, 'b.jpg', true), pt(3, 'c.jpg')];
    const snap = snapshotForExport(listed);
    expect(snap).toEqual({
      items: [
        { id: 1, label: 'a.jpg' },
        { id: 3, label: 'c.jpg' },
      ],
      missing: 1,
    });
    // Changing the list afterwards does not change what was confirmed.
    listed.pop();
    expect(snap.items).toHaveLength(2);
  });
});

describe('per-file results', () => {
  it('names each photo, its outcome and any saved name', () => {
    const snap = snapshotForExport([pt(1, 'a.jpg'), pt(2, 'b.jpg'), pt(3, 'c.jpg'), pt(4, 'd.jpg')]);
    const report: ExportReport = {
      copied: 2,
      replaced: 0,
      skipped: 1,
      failed: 1,
      notStarted: 0,
      cancelled: false,
      leftoverTemps: [],
      results: [
        { id: 1, outcome: 'copied', savedAs: 'a.jpg', tempLeft: null },
        { id: 2, outcome: 'copied', savedAs: 'b (2).jpg', tempLeft: '.pm-export-1-2-3.part' },
        { id: 3, outcome: 'skippedExists', savedAs: null, tempLeft: null },
        { id: 4, outcome: 'sourceChanged', savedAs: null, tempLeft: null },
      ],
    };
    expect(resultRows(report, snap).map((r) => `${r.label}: ${r.text}`)).toEqual([
      'a.jpg: Copied',
      'b.jpg: Copied as b (2).jpg (temporary file .pm-export-1-2-3.part could not be removed from the folder)',
      'c.jpg: Skipped: a file with this name, or one this folder treats as the same name, was already there',
      'd.jpg: Not copied: the original changed since import',
    ]);
  });
});

describe('running state', () => {
  it('shows Cancel as soon as the first (0 of N) event arrives, not only after a file finishes', () => {
    expect(runningView(null)).toEqual({ stage: 'choosing', canCancel: false });
    expect(runningView({ done: 0, total: 5 })).toEqual({ stage: 'copying', canCancel: true });
  });
});

describe('job gating', () => {
  it('lets photos be removed only while no import, export, relink, backup or restore runs', () => {
    const idle = { importing: false, exportStage: null } as const;
    expect(canRemovePhotos(idle)).toBe(true);
    for (const busy of [
      { importing: true },
      { exportStage: 'confirm' as const },
      { relinking: true },
      { backingUp: true },
      { restoring: true },
    ]) {
      expect(canRemovePhotos({ ...idle, ...busy }), JSON.stringify(busy)).toBe(false);
    }
  });
  it('keeps export, import and relink from starting while photos are removed or reloading', () => {
    const removing = { importing: false, exportStage: null, removing: true } as const;
    expect(canOpenExport(removing)).toBe(false);
    expect(canStartImport(removing)).toBe(false);
    expect(canRelink(removing)).toBe(false);
    expect(canRemovePhotos(removing)).toBe(false);
  });
  it('keeps export and removal off while the list may show removed photos, but lets a reload job run', () => {
    const stale = { importing: false, exportStage: null, listStale: true } as const;
    expect(canOpenExport(stale)).toBe(false);
    expect(canRemovePhotos(stale)).toBe(false);
    // Import and relink reload the list themselves, which can clear the problem.
    expect(canStartImport(stale)).toBe(true);
    expect(canRelink(stale)).toBe(true);
  });
  it('keeps relink and the backup and restore pickers from overlapping, both ways', () => {
    const idle = { importing: false, exportStage: null } as const;
    expect(canRelink({ ...idle, backingUp: true })).toBe(false);
    expect(canRelink({ ...idle, restoring: true })).toBe(false);
    expect(canBackup({ ...idle, relinking: true })).toBe(false);
    expect(canChooseRestore({ ...idle, relinking: true })).toBe(false);
    expect(canBackup({ ...idle, restoring: true })).toBe(true);
    expect(canBackup(idle) && canChooseRestore(idle) && canRelink(idle)).toBe(true);
  });
  it('keeps relink, import and export from overlapping', () => {
    const idle = { importing: false, exportStage: null, relinking: false } as const;
    expect(canRelink(idle)).toBe(true);
    expect(canRelink({ ...idle, importing: true })).toBe(false);
    expect(canRelink({ ...idle, exportStage: 'confirm' })).toBe(false);
    expect(canRelink({ ...idle, exportStage: 'running' })).toBe(false);
    expect(canRelink({ ...idle, relinking: true })).toBe(false);
    expect(canStartImport({ ...idle, relinking: true })).toBe(false);
    expect(canOpenExport({ ...idle, relinking: true })).toBe(false);
  });
  const snap = snapshotForExport([pt(1, 'a.jpg')]);
  it('never overlaps import and export', () => {
    for (const exportStage of ['confirm', 'running', 'review', 'done'] as const) {
      expect(canStartImport({ importing: false, exportStage })).toBe(false);
      expect(canOpenExport({ importing: false, exportStage })).toBe(false);
    }
    expect(canStartImport({ importing: false, exportStage: null })).toBe(true);
    expect(canOpenExport({ importing: true, exportStage: null })).toBe(false);
  });
  it('starts an export only from a confirmed, non-empty selection and not during an import', () => {
    expect(canStartExport({ importing: false, exportStage: 'confirm' }, snap)).toBe(true);
    expect(canStartExport({ importing: true, exportStage: 'confirm' }, snap)).toBe(false);
    expect(canStartExport({ importing: false, exportStage: 'running' }, snap)).toBe(false);
    expect(canStartExport({ importing: false, exportStage: 'confirm' }, snapshotForExport([]))).toBe(false);
  });
});

describe('conflict preview', () => {
  const c = (id: number, kind: 'identical' | 'different' | 'notAFile' | 'unverifiable') => ({
    id,
    name: `${id}.jpg`,
    kind,
    existingBytes: 1,
    newBytes: 2,
  });

  it('summarises what the folder already holds', () => {
    const s = summarizePreview({
      total: 6,
      conflicts: [c(1, 'identical'), c(2, 'different'), c(3, 'different'), c(4, 'notAFile')],
      sharedNames: 1,
    });
    expect(s).toEqual({
      fresh: 1,
      identical: 1,
      different: 2,
      blocked: 1,
      sharedNames: 1,
      canReplace: true,
      hasConflicts: true,
    });
  });

  it('counts the files each policy will write, so the headline matches the copy step', () => {
    const s = summarizePreview({
      total: 18,
      conflicts: [c(1, 'identical'), c(2, 'different'), c(3, 'notAFile')],
      sharedNames: 0,
    });
    expect(s.fresh).toBe(15);
    expect(willCopy(s, 'skip')).toBe(15);
    expect(willCopy(s, 'rename')).toBe(18);
    expect(willCopy(s, 'replace')).toBe(16);
  });

  it('offers replace only when an existing file differs, and never by default', () => {
    const none = summarizePreview({ total: 2, conflicts: [c(1, 'identical')], sharedNames: 0 });
    expect(none.canReplace).toBe(false);
    expect(effectivePolicy('replace', none)).toBe('skip');
    const some = summarizePreview({ total: 2, conflicts: [c(1, 'different')], sharedNames: 0 });
    expect(effectivePolicy('replace', some)).toBe('replace');
    expect(effectivePolicy('rename', none)).toBe('rename');
  });

  it('runs only from the review step', () => {
    const snap = snapshotForExport([pt(1, 'a.jpg')]);
    expect(canRunExport({ importing: false, exportStage: 'review' }, snap)).toBe(true);
    expect(canRunExport({ importing: false, exportStage: 'confirm' }, snap)).toBe(false);
    expect(canRunExport({ importing: true, exportStage: 'review' }, snap)).toBe(false);
  });

  it('offers skip and keep both for any conflict, replace only for different files', () => {
    for (const p of [
      { total: 1, conflicts: [c(1, 'identical')], sharedNames: 0 },
      { total: 1, conflicts: [c(1, 'notAFile')], sharedNames: 0 },
      { total: 1, conflicts: [c(1, 'unverifiable')], sharedNames: 0 },
      { total: 2, conflicts: [], sharedNames: 1 },
    ]) {
      const s = summarizePreview(p);
      expect(s.hasConflicts).toBe(true);
      expect(s.canReplace).toBe(false);
    }
    expect(summarizePreview({ total: 1, conflicts: [], sharedNames: 0 }).hasConflicts).toBe(false);
    expect(summarizePreview({ total: 1, conflicts: [c(1, 'unverifiable')], sharedNames: 0 }).blocked).toBe(1);
  });

  it('words each conflict by the chosen policy', () => {
    const s = summarizePreview({
      total: 5,
      conflicts: [c(1, 'identical'), c(2, 'different'), c(3, 'notAFile')],
      sharedNames: 1,
    });
    const skip = policyNotes(s, 'skip').join(' ');
    expect(skip).toContain('1 share a name with an earlier photo in this export and are skipped');
    expect(skip).not.toContain('name (2)');
    const both = policyNotes(s, 'rename').join(' ');
    expect(both).toContain('identical contents saved again as “name (2)”');
    expect(both).toContain('share a name with an earlier photo in this export and are saved as “name (2)”');
    const rep = policyNotes(s, 'replace').join(' ');
    expect(rep).toContain('1 file with different contents will be replaced');
    expect(rep).toContain('left alone');
    expect(rep).toContain('never replaced');
  });
});
