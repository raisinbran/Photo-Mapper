import type { BackupInfo } from './api';

/** The sentence shown after a backup was written. */
export function backupLine(b: BackupInfo): string {
  const photos = `${b.photos} ${b.photos === 1 ? 'photo' : 'photos'}`;
  const size = b.bytes < 1048576 ? `${Math.max(1, Math.round(b.bytes / 1024))} KiB` : `${(b.bytes / 1048576).toFixed(1)} MiB`;
  const left = b.tempLeft
    ? ` A temporary copy named ${b.tempLeft} could not be removed from that folder. It holds the same private data, so delete it.`
    : '';
  return `Saved ${b.fileName} (${photos}, ${size}) and checked it. Your original photos are not in it.${left}`;
}
