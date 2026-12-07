import { describe, expect, it } from 'vitest';
import { chooseRestore, discardRestore, idleRestore, refreshRestore, restoreLines } from './restoreJob';

const calls = (over: Partial<Parameters<typeof chooseRestore>[1]> = {}) => ({
  load: async () => ({ staged: null, applied: null }),
  stage: async () => ({ photos: 3, tempLeft: null }),
  discard: async () => {},
  ...over,
});

describe('restore state', () => {
  it('stages a backup, tells the person to restart, and can discard it', async () => {
    const v = idleRestore();
    await chooseRestore(v, calls());
    expect(v.state.staged).toEqual({ photos: 3, tempLeft: null });
    expect(restoreLines(v)[0]).toContain('Quit and reopen the app');
    expect(restoreLines(v)[0]).toContain('kept aside, not deleted');
    await discardRestore(v, calls());
    expect(v.state.staged).toBeNull();
    expect(restoreLines(v)).toEqual([]);
  });

  it('keeps the state when the picker is closed and shows errors', async () => {
    const v = idleRestore();
    await chooseRestore(v, calls({ stage: async () => null }));
    expect(v.state.staged).toBeNull();
    expect(v.error).toBeNull();
    await chooseRestore(v, calls({ stage: () => Promise.reject('That file is not a Photo Mapper library backup.') }));
    expect(v.error).toBe('That file is not a Photo Mapper library backup.');
    expect(v.busy).toBe(false);
  });

  it('refuses overlapping actions', async () => {
    const v = idleRestore();
    let n = 0;
    let release: (x: { photos: number; tempLeft: string | null } | null) => void = () => {};
    const slow = calls({ stage: () => ((n += 1), new Promise((r) => (release = r))) });
    const first = chooseRestore(v, slow);
    await chooseRestore(v, slow);
    expect(n).toBe(1);
    release({ photos: 1, tempLeft: null });
    await first;
    expect(v.state.staged).toEqual({ photos: 1, tempLeft: null });
  });

  it('reports a restore applied at start with where the old library went', async () => {
    const v = idleRestore();
    await refreshRestore(v, calls({ load: async () => ({ staged: null, applied: { photos: 1, previous: 'previous-20261207T010203Z' } }) }));
    expect(restoreLines(v)[0]).toBe(
      'Restored a backup with 1 photo when the app started. Your previous library was kept in the folder previous-20261207T010203Z inside the library folder.',
    );
  });

  it('names a temporary copy that could not be removed', async () => {
    const v = idleRestore();
    await chooseRestore(v, calls({ stage: async () => ({ photos: 2, tempLeft: '.pm-export-1-2-3.part' }) }));
    expect(restoreLines(v)[0]).toContain('named .pm-export-1-2-3.part');
    expect(restoreLines(v)[0]).toContain('delete it');
  });
});
