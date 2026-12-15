import { describe, expect, it } from 'vitest';
import type { ExportReport } from './api';
import { exportLines, interruptedNotice, leftoverNotice, tempLeftNotice } from './exportText';

const r = (over: Partial<ExportReport>, outcomes: ExportReport['results'][number]['outcome'][]): ExportReport => ({
  copied: 0,
  replaced: 0,
  skipped: 0,
  failed: 0,
  notStarted: 0,
  cancelled: false,
  results: outcomes.map((outcome, id) => ({ id, outcome, savedAs: null, tempLeft: null })),
  leftoverTemps: [],
  ...over,
});

describe('export summary', () => {
  it('reports only what happened', () => {
    expect(exportLines(r({ copied: 1 }, ['copied']))).toEqual(['Export finished: 1 of 1 original copied.']);
  });

  it('explains each kind of problem', () => {
    const lines = exportLines(
      r({ copied: 1, skipped: 1, failed: 3 }, [
        'copied',
        'skippedExists',
        'sourceUnavailable',
        'sourceChanged',
        'writeFailed',
      ]),
    );
    expect(lines).toEqual([
      'Export finished: 1 of 5 originals copied.',
      '1 photo skipped and the file in the folder left as it was.',
      '1 original could not be read (moved, deleted or no permission).',
      '1 original changed since import and was not copied.',
      '1 file could not be written to the folder.',
    ]);
  });

  it('counts replaced files as copied and says they were replaced', () => {
    expect(exportLines(r({ copied: 1, replaced: 2 }, ['copied', 'replaced', 'replaced']))).toEqual([
      'Export finished: 3 of 3 originals copied.',
      'Replaced 2 files that already existed in the folder, as you chose.',
    ]);
  });

  it('says a cancelled export kept finished copies', () => {
    expect(exportLines(r({ copied: 1, cancelled: true, notStarted: 2 }, ['copied', 'notStarted', 'notStarted']))).toEqual([
      'Export cancelled. 1 original copied before it stopped.',
      '2 photos not started.',
    ]);
  });
});

describe('leftover temporary files', () => {
  it('shows nothing when none were found', () => {
    expect(leftoverNotice(r({}, []))).toBeNull();
  });

  it('lists names and does not claim the app made them', () => {
    const n = leftoverNotice(r({ leftoverTemps: ['.pm-export-1-2-3.part', '.pm-export-4-5-6.part'] }, []));
    expect(n?.names).toEqual(['.pm-export-1-2-3.part', '.pm-export-4-5-6.part']);
    expect(n?.text).toContain('2 files in this folder have names like');
    expect(n?.text).toContain('does not prove this app made the file');
    expect(n?.text).toContain('export-limits.md');
  });

  it('uses the singular for one file', () => {
    expect(leftoverNotice(r({ leftoverTemps: ['.pm-export-1-2-3.part'] }, []))?.text).toContain(
      '1 file in this folder has a name like',
    );
  });
});

describe('temporary files this export could not remove', () => {
  const withLeft = (...names: (string | null)[]): ExportReport => ({
    ...r({}, []),
    results: names.map((tempLeft, id) => ({ id, outcome: 'copied' as const, savedAs: 'a.jpg', tempLeft })),
  });

  it('shows nothing when every temporary file was removed', () => {
    expect(tempLeftNotice(withLeft(null, null))).toBeNull();
  });

  it('names each file and says it can hold private data', () => {
    const n = tempLeftNotice(withLeft(null, '.pm-export-1-2-3.part', '.pm-export-4-5-6.part'));
    expect(n?.names).toEqual(['.pm-export-1-2-3.part', '.pm-export-4-5-6.part']);
    expect(n?.text).toContain('2 temporary files');
    expect(n?.text).toContain('same private data');
  });

  it('uses the singular for one file', () => {
    expect(tempLeftNotice(withLeft('.pm-export-1-2-3.part'))?.text).toContain('It can hold');
  });
});

describe('an export the app was stopped in the middle of', () => {
  it('names the folder and says finished copies are complete', () => {
    const n = interruptedNotice({ folder: '/Volumes/Card/Out', removed: 0, left: [] });
    expect(n.text).toBe(
      'The last export, to /Volumes/Card/Out, did not finish because the app stopped while it ran. ' +
        'Copies it had finished are complete; run the export again to copy the rest.',
    );
    expect(n.names).toEqual([]);
  });

  it('says how many unfinished copies were removed', () => {
    expect(interruptedNotice({ folder: '/out', removed: 1, left: [] }).text).toContain(
      '1 unfinished temporary file from that export was removed.',
    );
    expect(interruptedNotice({ folder: '/out', removed: 3, left: [] }).text).toContain(
      '3 unfinished temporary files from that export were removed.',
    );
  });

  it('asks the person to delete copies it could not remove, by name', () => {
    const n = interruptedNotice({ folder: '/out', removed: 0, left: ['.pm-export-9-1-0.part'] });
    expect(n.names).toEqual(['.pm-export-9-1-0.part']);
    expect(n.text).toContain('1 unfinished temporary file could not be removed. It can hold');
    expect(n.text).toContain('delete it yourself');
  });

  it('still reports the stop when the folder could not be read back', () => {
    const n = interruptedNotice({ folder: null, removed: 0, left: [] });
    expect(n.text.startsWith('The last export did not finish')).toBe(true);
  });
});
