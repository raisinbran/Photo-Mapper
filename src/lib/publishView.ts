/** Where the page sits in the Publish view, and the map box on it. */
import type { Margin, Paper } from './api';

/** Paper sizes in points, portrait, as the composer uses them (`src-tauri/src/print/mod.rs`). */
const SIZES: Record<Paper, [number, number]> = {
  letter: [612, 792],
  legal: [612, 1008],
  tabloid: [792, 1224],
  a4: [595.28, 841.89],
  a3: [841.89, 1190.55],
};
/** The composer's title and footer heights, in points. */
const TITLE_PT = 30;
const FOOTER_PT = 26;
/** Room kept around the page, and under it for the map buttons, in CSS pixels. */
const GAP = 24;
const TOOLS = 48;

export type Box = { left: number; top: number; width: number; height: number };
export type PageLayout = { sheet: Box; map: Box };

export function marginPt(m: Margin): number {
  const value = parseFloat(m);
  return m.endsWith('in') ? value * 72 : (value * 72) / 25.4;
}

/**
 * The page fitted into a stage of this size, and the box the composer gives the map, so the live
 * map under the preview shows exactly what the page will. Null until the stage has a size.
 */
export function pageLayout(width: number, height: number, paper: Paper, landscape: boolean, margin: Margin): PageLayout | null {
  const [short, long] = SIZES[paper];
  const [w, h] = landscape ? [long, short] : [short, long];
  const scale = Math.min((width - 2 * GAP) / w, (height - 2 * GAP - TOOLS) / h);
  if (!(scale > 0)) return null;
  const sheet = {
    width: w * scale,
    height: h * scale,
    left: (width - w * scale) / 2,
    top: GAP + (height - 2 * GAP - TOOLS - h * scale) / 2,
  };
  const m = marginPt(margin);
  return {
    sheet,
    map: {
      left: sheet.left + m * scale,
      top: sheet.top + (m + TITLE_PT) * scale,
      width: (w - 2 * m) * scale,
      height: (h - 2 * m - TITLE_PT - FOOTER_PT) * scale,
    },
  };
}

export const boxStyle = (b: Box) => `left:${b.left}px;top:${b.top}px;width:${b.width}px;height:${b.height}px`;
