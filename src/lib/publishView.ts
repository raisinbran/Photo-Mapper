/** Where the page sits in the Publish view, and the map box on it. */
import type { Margin, Paper } from './api';
import { metricPaper, paperPoints } from './paper';

/** The composer's title and footer heights, in points. */
const TITLE_PT = 30;
const FOOTER_PT = 44;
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
 * The composer's map box on a page, in points: the room inside the margins and bands, rounded
 * down to eighths of an inch, or whole millimetres on metric paper, and centred in that room.
 * The same sums as `map_frame` in `src-tauri/src/print/mod.rs`.
 */
export function mapWindow(paper: Paper, landscape: boolean, margin: Margin) {
  const [short, long] = paperPoints(paper);
  const [w, h] = landscape ? [long, short] : [short, long];
  const m = marginPt(margin);
  const step = metricPaper(paper) ? 72 / 25.4 : 9;
  const clean = (room: number) => Math.floor(room / step + 1e-6) * step;
  const [aw, ah] = [w - 2 * m, h - 2 * m - TITLE_PT - FOOTER_PT];
  const [width, height] = [clean(aw), clean(ah)];
  return { left: m + (aw - width) / 2, top: m + TITLE_PT + (ah - height) / 2, width, height, page: [w, h] };
}

/**
 * The page fitted into a stage of this size, and the box the composer gives the map, so the live
 * map under the preview shows exactly what the page will. Null until the stage has a size.
 */
export function pageLayout(width: number, height: number, paper: Paper, landscape: boolean, margin: Margin): PageLayout | null {
  const map = mapWindow(paper, landscape, margin);
  const [w, h] = map.page;
  const scale = Math.min((width - 2 * GAP) / w, (height - 2 * GAP - TOOLS) / h);
  if (!(scale > 0)) return null;
  const sheet = {
    width: w * scale,
    height: h * scale,
    left: (width - w * scale) / 2,
    top: GAP + (height - 2 * GAP - TOOLS - h * scale) / 2,
  };
  return {
    sheet,
    map: {
      left: sheet.left + map.left * scale,
      top: sheet.top + map.top * scale,
      width: map.width * scale,
      height: map.height * scale,
    },
  };
}

export const boxStyle = (b: Box) => `left:${b.left}px;top:${b.top}px;width:${b.width}px;height:${b.height}px`;
