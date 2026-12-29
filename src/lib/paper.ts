/**
 * Paper sizes, portrait: the same table as `src-tauri/src/print/paper.rs`, which `paper.test.ts`
 * reads to keep the two in step.
 */

type Unit = 'in' | 'mm';
type Size = { value: string; name: string; unit: Unit | 'pt'; w: number; h: number };

const size = (value: string, name: string, unit: Size['unit'], w: number, h: number): Size => ({ value, name, unit, w, h });

export const PAPER_GROUPS: { label: string; sizes: Size[] }[] = [
  {
    label: 'US office and ANSI',
    sizes: [
      size('letter', 'Letter / ANSI A', 'in', 8.5, 11),
      size('legal', 'Legal', 'in', 8.5, 14),
      size('tabloid', 'Tabloid / ANSI B', 'in', 11, 17),
      size('ansi_c', 'ANSI C', 'in', 17, 22),
      size('ansi_d', 'ANSI D', 'in', 22, 34),
      size('ansi_e', 'ANSI E', 'in', 34, 44),
    ],
  },
  {
    label: 'Architectural',
    sizes: [
      size('arch_a', 'ARCH A', 'in', 9, 12),
      size('arch_b', 'ARCH B', 'in', 12, 18),
      size('arch_c', 'ARCH C', 'in', 18, 24),
      size('arch_d', 'ARCH D', 'in', 24, 36),
      size('arch_e1', 'ARCH E1', 'in', 30, 42),
      size('arch_e', 'ARCH E', 'in', 36, 48),
    ],
  },
  {
    label: 'ISO A',
    sizes: [
      size('a0', 'A0', 'mm', 841, 1189),
      size('a1', 'A1', 'mm', 594, 841),
      size('a2', 'A2', 'mm', 420, 594),
      size('a3', 'A3', 'pt', 841.89, 1190.55),
      size('a4', 'A4', 'pt', 595.28, 841.89),
      size('a5', 'A5', 'mm', 148, 210),
    ],
  },
  {
    label: 'ISO B',
    sizes: [
      size('iso_b0', 'B0', 'mm', 1000, 1414),
      size('iso_b1', 'B1', 'mm', 707, 1000),
      size('iso_b2', 'B2', 'mm', 500, 707),
      size('iso_b3', 'B3', 'mm', 353, 500),
      size('iso_b4', 'B4', 'mm', 250, 353),
      size('iso_b5', 'B5', 'mm', 176, 250),
    ],
  },
  {
    label: 'JIS B',
    sizes: [
      size('jis_b0', 'JIS B0', 'mm', 1030, 1456),
      size('jis_b1', 'JIS B1', 'mm', 728, 1030),
      size('jis_b2', 'JIS B2', 'mm', 515, 728),
      size('jis_b3', 'JIS B3', 'mm', 364, 515),
      size('jis_b4', 'JIS B4', 'mm', 257, 364),
      size('jis_b5', 'JIS B5', 'mm', 182, 257),
    ],
  },
];

/** "Tabloid / ANSI B (11 × 17 in)". The two sizes held in points are labelled in millimetres. */
export function paperLabel(s: Size): string {
  const mm = (pt: number) => Math.round((pt * 25.4) / 72);
  return s.unit === 'pt' ? `${s.name} (${mm(s.w)} × ${mm(s.h)} mm)` : `${s.name} (${s.w} × ${s.h} ${s.unit})`;
}

export const CUSTOM_MIN_IN = 4;
export const CUSTOM_MAX_IN = 200;

export type CustomSize = { width: number; height: number; unit: Unit };

/** The smallest and largest side in a unit, as the person may type them. */
export function customLimits(unit: Unit): [number, number] {
  return unit === 'in' ? [CUSTOM_MIN_IN, CUSTOM_MAX_IN] : [101.6, 5080];
}

export function parseCustom(value: string): CustomSize | null {
  const m = /^custom:([\d.]{1,8})x([\d.]{1,8})(in|mm)$/.exec(value);
  if (!m) return null;
  return { width: Number(m[1]), height: Number(m[2]), unit: m[3] as Unit };
}

/** The stored name of a custom size, or null when a side is out of range. */
export function customPaper({ width, height, unit }: CustomSize): string | null {
  const [min, max] = customLimits(unit);
  const side = (v: number) => (v >= min && v <= max ? String(Math.round(v * 100) / 100) : null);
  const w = side(width);
  const h = side(height);
  return w !== null && h !== null ? `custom:${w}x${h}${unit}` : null;
}

const toPt = (v: number, unit: Size['unit']) => (unit === 'pt' ? v : unit === 'in' ? v * 72 : (v * 72) / 25.4);

/** Whether the size is given in millimetres (the two held in points are). */
export function metricPaper(value: string): boolean {
  const custom = parseCustom(value);
  if (custom) return custom.unit === 'mm';
  const s = PAPER_GROUPS.flatMap((g) => g.sizes).find((s) => s.value === value);
  return !!s && s.unit !== 'in';
}

/** Portrait width and height in points. An unknown name is drawn as Letter. */
export function paperPoints(value: string): [number, number] {
  const custom = parseCustom(value);
  if (custom) {
    const [w, h] = [toPt(custom.width, custom.unit), toPt(custom.height, custom.unit)];
    return [Math.min(w, h), Math.max(w, h)];
  }
  const s = PAPER_GROUPS.flatMap((g) => g.sizes).find((s) => s.value === value);
  return s ? [toPt(s.w, s.unit), toPt(s.h, s.unit)] : [612, 792];
}
