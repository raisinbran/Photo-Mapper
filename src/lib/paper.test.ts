import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { customPaper, PAPER_GROUPS, paperLabel, paperPoints, parseCustom } from './paper';

const sizes = PAPER_GROUPS.flatMap((g) => g.sizes);

describe('paper sizes', () => {
  it('match the table the composer draws from', () => {
    const rust = readFileSync(join(__dirname, '../../src-tauri/src/print/paper.rs'), 'utf8');
    const composer = [...rust.matchAll(/^ {4}\w+ "(\w+)" (inch|mm|pt) ([\d.]+) ([\d.]+);$/gm)].map((m) => [
      m[1],
      m[2] === 'inch' ? 'in' : m[2],
      Number(m[3]),
      Number(m[4]),
    ]);
    expect(composer.length).toBeGreaterThanOrEqual(30);
    expect(sizes.map((s) => [s.value, s.unit, s.w, s.h])).toEqual(composer);
  });

  it('are labelled with their dimensions', () => {
    const label = (v: string) => paperLabel(sizes.find((s) => s.value === v)!);
    expect(label('tabloid')).toBe('Tabloid / ANSI B (11 × 17 in)');
    expect(label('a4')).toBe('A4 (210 × 297 mm)');
  });

  it('read and write a custom size within 4 to 200 inches', () => {
    expect(customPaper({ width: 36, height: 24, unit: 'in' })).toBe('custom:36x24in');
    expect(parseCustom('custom:36x24in')).toEqual({ width: 36, height: 24, unit: 'in' });
    expect(paperPoints('custom:36x24in')).toEqual([1728, 2592]);
    expect(customPaper({ width: 600.456, height: 900, unit: 'mm' })).toBe('custom:600.46x900mm');
    expect(customPaper({ width: 3.9, height: 10, unit: 'in' })).toBeNull();
    expect(customPaper({ width: 10, height: 201, unit: 'in' })).toBeNull();
    expect(customPaper({ width: NaN, height: 10, unit: 'in' })).toBeNull();
    expect(parseCustom('a4')).toBeNull();
  });
});
