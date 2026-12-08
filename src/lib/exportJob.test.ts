import { describe, expect, it } from 'vitest';
import type { ExportReport, Point } from './api';
import {
  canOpenExport,
  canStartExport,
  canRunExport,
  effectivePolicy,
  summarizePreview,
  canBackup,
  canChooseRestore,
  canRelink,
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
      results: [
        { id: 1, outcome: 'copied', savedAs: 'a.jpg', tempLeft: false },
        { id: 2, outcome: 'copied', savedAs: 'b (2).jpg', tempLeft: true },
        { id: 3, outcome: 'skippedExists', savedAs: null, tempLeft: false },
        { id: 4, outcome: 'sourceChanged', savedAs: null, tempLeft: false },
      ],
    };
    expect(resultRows(report, snap).map((r) => `${r.label}: ${r.text}`)).toEqual([
      'a.jpg: Copied',
      'b.jpg: Copied as b (2).jpg (a temporary file could not be removed from the folder)',
      'c.jpg: Skipped: a file with this name was already there',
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
  const c = (id: number, kind: 'identical' | 'different' | 'notAFile') => ({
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
    expect(s).toEqual({ fresh: 1, identical: 1, different: 2, blocked: 1, sharedNames: 1, canReplace: true });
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
});
