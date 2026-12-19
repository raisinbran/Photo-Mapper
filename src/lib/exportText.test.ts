import { describe, expect, it } from 'vitest';
import type { ExportReport, InterruptedExport } from './api';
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
  const x = (over: Partial<InterruptedExport>): InterruptedExport => ({
    folder: '/out',
    checked: 'done',
    possibleLeftovers: [],
    ...over,
  });

  it('names the folder and never claims which photos were copied', () => {
    const n = interruptedNotice(x({ folder: '/Volumes/Card/Out' }));
    expect(n.text).toBe(
      'The last export, to /Volumes/Card/Out, did not finish because the app stopped while it ran. ' +
        'Each copy it finished was checked before it got its name, but the app cannot tell which copies those were. ' +
        'To finish, export again, review the name conflicts it shows, and check the skipped and failed photos in the result: ' +
        'skipping protects a file already in the folder, which may be a different photo with the same name.',
    );
    expect(n.text).not.toContain('copied whole');
    expect(n.names).toEqual([]);
  });

  it('lists look-alike files without claiming the app made them or deleting them', () => {
    const one = interruptedNotice(x({ possibleLeftovers: ['.pm-export-9-1-0.part'] }));
    expect(one.names).toEqual(['.pm-export-9-1-0.part']);
    expect(one.text).toContain('1 file in that folder is named like the unfinished copies');
    expect(one.text).toContain('The app has not touched it: a name does not prove this app made a file.');
    expect(one.text).toContain('Exports, backups, publishing and restore all use names like this.');
    expect(one.text).toContain('no export, backup, publish or restore is running, delete it yourself');
    expect(interruptedNotice(x({ possibleLeftovers: ['a', 'b'] })).text).toContain('2 files in that folder are named');
  });

  it('never implies a folder it could not check is clean', () => {
    expect(interruptedNotice(x({ checked: 'partly' })).text).toContain('this list may be incomplete');
    expect(interruptedNotice(x({ checked: 'folderUnavailable' })).text).toContain('could not be opened');
    const unread = interruptedNotice(x({ folder: null, checked: 'markerUnreadable' }));
    expect(unread.text.startsWith('The last export did not finish')).toBe(true);
    expect(unread.text).toContain('could not read which folder');
  });
});
