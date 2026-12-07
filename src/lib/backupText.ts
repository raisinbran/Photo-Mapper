import type { BackupInfo } from './api';

/** The sentence shown after a backup was written. */
export function backupLine(b: BackupInfo): string {
  const photos = `${b.photos} ${b.photos === 1 ? 'photo' : 'photos'}`;
  const size = b.bytes < 1048576 ? `${Math.max(1, Math.round(b.bytes / 1024))} KiB` : `${(b.bytes / 1048576).toFixed(1)} MiB`;
  const left = b.tempLeft
    ? ' A temporary copy could not be removed from that folder (a file starting with .pm-export-); delete it by hand, because it holds the same private data.'
    : '';
  return `Saved ${b.fileName} (${photos}, ${size}) and checked it. Your original photos are not in it.${left}`;
}
