import { describe, expect, it } from 'vitest';
import { DATE_FORMATS, DEFAULT_DATE_FORMAT, formatDate, parseDate } from './dates.svelte';

describe('date formats', () => {
  it('writes YYYY/MM/DD unless another format is chosen', () => {
    expect(DEFAULT_DATE_FORMAT).toBe('YYYY/MM/DD');
    expect(DATE_FORMATS.map((f) => formatDate('2026-03-05', f))).toEqual([
      '2026/03/05',
      '2026-03-05',
      '03/05/2026',
      '03/05/26',
      '05/03/2026',
      'Mar 05, 2026',
    ]);
    expect(formatDate('Not recorded', 'MM/DD/YY')).toBe('Not recorded');
  });

  it('reads back what it writes, and year-first dates, in every format', () => {
    for (const f of DATE_FORMATS) {
      for (const iso of ['2026-03-05', '2024-02-29', '1999-12-31']) expect(parseDate(formatDate(iso, f), f), f).toBe(iso);
      expect(parseDate('2026/3/5', f)).toBe('2026-03-05');
    }
  });

  it('refuses dates that do not exist or are half typed', () => {
    for (const [text, f] of [
      ['2026/02/29', 'YYYY/MM/DD'],
      ['13/01/2026', 'MM/DD/YYYY'],
      ['03/05/26', 'MM/DD/YYYY'],
      ['03/05', 'MM/DD/YY'],
      ['Foo 5, 2026', 'Mmm D, YYYY'],
      ['03/05/2026', 'YYYY/MM/DD'],
    ] as const) {
      expect(parseDate(text, f), text).toBeNull();
    }
  });
});
