import { describe, expect, it } from 'vitest';
import type { BackupInfo } from './api';
import { idleBackup, runBackup } from './backupJob';

const info: BackupInfo = { fileName: 'b.sqlite3', photos: 2, bytes: 4096, tempLeft: false };

describe('backup job state', () => {
  it('survives leaving and re-entering Settings, and refuses a second start while pending', async () => {
    const state = idleBackup(); // owned by the app
    let finish: (v: BackupInfo | null) => void = () => {};
    let calls = 0;
    const call = () => {
      calls += 1;
      return new Promise<BackupInfo | null>((resolve) => (finish = resolve));
    };
    const first = runBackup(state, call);
    // Settings unmounts and mounts again: it reads the same state and sees the job still running.
    expect(state.running).toBe(true);
    await runBackup(state, call);
    expect(calls).toBe(1);
    finish(info);
    await first;
    expect(state.running).toBe(false);
    expect(state.note?.error).toBe(false);
    expect(state.note?.text).toContain('b.sqlite3');
  });

  it('keeps an error after navigation and allows a new backup afterwards', async () => {
    const state = idleBackup();
    await runBackup(state, () => Promise.reject('The folder does not exist.'));
    expect(state.note).toEqual({ text: 'The folder does not exist.', error: true });
    await runBackup(state, () => Promise.resolve(null));
    expect(state.note).toBeNull();
  });
});
