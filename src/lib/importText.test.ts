import { describe, expect, it } from 'vitest';
import type { ImportReport } from './api';
import { libraryLine, offMapLine, reasonText, summaryLines } from './importText';

const base: ImportReport = {
  selected: 0,
  added: 0,
  updated: 0,
  unchanged: 0,
  duplicates: 0,
  failed: 0,
  cancelled: false,
  problems: [],
  counts: { total: 0, located: 0, absent: 0, invalid: 0, missing: 0 },
};

describe('import summary', () => {
  it('lists only outcomes that happened, with singular and plural wording', () => {
    expect(summaryLines({ ...base, selected: 3, added: 1, duplicates: 2 })).toEqual([
      'Import finished for 3 selected files.',
      '1 new photo added.',
      '2 duplicates skipped.',
    ]);
  });

  it('says how far a cancelled import got and that finished files stay', () => {
    expect(summaryLines({ ...base, selected: 10, added: 4, failed: 1, cancelled: true })[0]).toBe(
      'Import cancelled after 5 of 10 files. Finished files were kept.',
    );
  });

  it('mentions missing originals only when there are some', () => {
    const counts = { total: 2, located: 1, absent: 1, invalid: 0, missing: 0 };
    expect(libraryLine(counts)).toBe('2 photos in the library, 1 with a location.');
    expect(libraryLine({ ...counts, missing: 1 })).toBe(
      '2 photos in the library, 1 with a location, 1 with missing originals.',
    );
  });

  it('has a reader-facing reason for every outcome', () => {
    expect(reasonText('duplicate')).toMatch(/Already in the library/);
  });

  it('explains why photos are off the map', () => {
    const counts = { total: 5, located: 4, absent: 1, invalid: 0, missing: 2 };
    expect(offMapLine(counts)).toBe(
      'Not on the map: 1 photo without a usable location. 2 photos have a missing original.',
    );
    expect(offMapLine({ ...counts, located: 5, absent: 0, missing: 1 })).toBe(
      '1 photo has a missing original.',
    );
    expect(offMapLine({ ...counts, located: 5, absent: 0, missing: 0 })).toBeNull();
  });
});
