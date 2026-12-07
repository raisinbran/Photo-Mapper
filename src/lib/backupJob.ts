import type { BackupInfo } from './api';
import { backupLine } from './backupText';

/** Owned by the app, not by the Settings screen, so leaving and returning keeps it. */
export type BackupState = { running: boolean; note: { text: string; error: boolean } | null };

export const idleBackup = (): BackupState => ({ running: false, note: null });

/** Starts a backup unless one is already running; the outcome stays in `state` for any screen. */
export async function runBackup(state: BackupState, call: () => Promise<BackupInfo | null>): Promise<void> {
  if (state.running) return;
  state.running = true;
  state.note = null;
  try {
    const info = await call();
    if (info) state.note = { text: backupLine(info), error: false };
  } catch (e) {
    state.note = { text: `${e}`, error: true };
  } finally {
    state.running = false;
  }
}
