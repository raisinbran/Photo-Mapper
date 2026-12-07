import { describe, expect, it } from 'vitest';
import { backupLine } from './backupText';

describe('backup message', () => {
  it('names the file, counts and says originals are not included', () => {
    expect(backupLine({ fileName: 'b.sqlite3', photos: 1, bytes: 40960, tempLeft: null })).toBe(
      'Saved b.sqlite3 (1 photo, 40 KiB) and checked it. Your original photos are not in it.',
    );
    expect(backupLine({ fileName: 'b.sqlite3', photos: 3, bytes: 5 * 1048576, tempLeft: null })).toContain('3 photos, 5.0 MiB');
  });

  it('warns when a temporary copy of the private data could not be removed', () => {
    const line = backupLine({ fileName: 'b.sqlite3', photos: 1, bytes: 2048, tempLeft: '.pm-export-1-2-3.part' });
    expect(line).toContain('named .pm-export-1-2-3.part');
    expect(line).toContain('delete it');
  });
});
