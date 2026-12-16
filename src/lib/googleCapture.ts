/**
 * Printing over Google's map. Google offers no tiles the app may fetch, so the map is captured
 * from the app's own window: for each page, the map is moved over the page's area at a whole zoom
 * step, Google's embedded map is left to load, and native code takes a picture of the window and
 * keeps the map's part for that page. Pictures are taken away from Google's own buttons and boxes
 * at the map's edges; Google's credit line is captured once per page from the foot of its map,
 * and printed at the foot of the page's map.
 */
import { api, type GooglePagePlan, type ImageryChoice, type PrintRequest, type PublishRequest } from './api';
import { GOOGLE_MAXZOOM } from './online';

/**
 * Edges of the map, in CSS pixels, that Google's own buttons, boxes and credit may cover; they are
 * never used as imagery. Google's "View larger map" box sits top left, its zoom buttons bottom
 * right and its logo and credit along the foot.
 */
export const CAPTURE_MARGIN = { top: 100, right: 64, bottom: 48, left: 12 } as const;
/** Height of Google's credit line along the foot of its map, in CSS pixels. */
export const CREDIT_HEIGHT = 30;
/** Most pictures for one page, and for one file (as native code allows). */
export const PAGE_SHOTS = 36;
export const FILE_SHOTS = 600;
/** Smallest usable part of the map, in CSS pixels; a smaller window is refused. */
export const MIN_USABLE = { width: 240, height: 160 } as const;
/** The map's world at zoom 0, in CSS pixels (MapLibre's tile size). */
const WORLD = 512;

/** Whether a page's imagery is Google's map, which has to be captured before the page is made. */
export function needsCapture(choice: ImageryChoice | null): boolean {
  return choice?.source === 'google' || choice?.source === 'google-map';
}

const mercX = (lng: number) => (lng + 180) / 360;
const mercY = (lat: number) => {
  const r = (Math.max(-85.05112878, Math.min(85.05112878, lat)) * Math.PI) / 180;
  return (1 - Math.log(Math.tan(Math.PI / 4 + r / 2)) / Math.PI) / 2;
};
const lngOf = (x: number) => x * 360 - 180;
const latOf = (y: number) => (Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180) / Math.PI;

/** Where the map is put for one picture: its centre and whole zoom step. */
export type Shot = { lng: number; lat: number; zoom: number };

/**
 * The pictures one page needs: the deepest zoom (up to Google's last) whose detail matches the
 * page's imagery, or the deepest that keeps within `budget` pictures, and a grid of map centres
 * whose usable parts cover the page's area. `usable` is the usable part's size and `offset` how
 * far its centre sits from the map's centre, both in CSS pixels; `dpr` is device pixels per CSS
 * pixel, which Google's map draws at.
 */
export function planShots(
  page: GooglePagePlan,
  usable: { width: number; height: number },
  offset: { x: number; y: number },
  dpr: number,
  budget: number,
  maxZoom = GOOGLE_MAXZOOM,
): Shot[] {
  const x0 = mercX(page.west);
  const y0 = mercY(page.north);
  const spanX = Math.max(mercX(page.east) - x0, 1e-12);
  const spanY = Math.max(mercY(page.south) - y0, 1e-12);
  const want = Math.max(
    Math.log2(page.width / (dpr * WORLD * spanX)),
    Math.log2(page.height / (dpr * WORLD * spanY)),
  );
  let zoom = Math.max(0, Math.min(maxZoom, Math.ceil(Number.isFinite(want) ? want : 0)));
  for (;;) {
    const world = WORLD * 2 ** zoom;
    const cellX = usable.width / world;
    const cellY = usable.height / world;
    const nx = Math.ceil(spanX / cellX - 1e-9);
    const ny = Math.ceil(spanY / cellY - 1e-9);
    if (nx * ny <= Math.max(1, budget) || zoom === 0) {
      // The grid is centred on the page, so any overhang is shared by both sides.
      const sx = x0 + (spanX - nx * cellX) / 2;
      const sy = y0 + (spanY - ny * cellY) / 2;
      const shots: Shot[] = [];
      for (let j = 0; j < ny; j++) {
        for (let i = 0; i < nx; i++) {
          const cx = sx + (i + 0.5) * cellX - offset.x / world;
          const cy = sy + (j + 0.5) * cellY - offset.y / world;
          shots.push({ lng: lngOf(cx), lat: latOf(Math.max(0, Math.min(1, cy))), zoom });
        }
      }
      return shots;
    }
    zoom -= 1;
  }
}

/** What the capture needs from the map on screen. */
export interface GoogleHost {
  /** The map's box in the window, in CSS pixels. */
  box(): { x: number; y: number; width: number; height: number };
  /** The window's size in CSS pixels. */
  viewport(): [number, number];
  /** Device pixels per CSS pixel. */
  dpr(): number;
  /** Moves the map, then waits for Google's page for that view to load and draw; false on timeout. */
  show(shot: Shot): Promise<boolean>;
  /** The place under a point of the map box, in CSS pixels from its top left. */
  unproject(x: number, y: number): { lng: number; lat: number };
  /** Shows only Google's map and this note while pictures are taken; null shows everything again. */
  capturing(note: string | null): void;
  /** Keeps the camera as it is now; the returned function puts it back. */
  keep(): () => void;
}

/**
 * Captures Google's map under every page of the print `target` names, before it is prepared.
 * Throws a message the person can act on.
 */
export async function captureGoogle(
  host: GoogleHost,
  target: { print: PrintRequest } | { publish: PublishRequest },
): Promise<void> {
  const box = host.box();
  const m = CAPTURE_MARGIN;
  const usable = { width: box.width - m.left - m.right, height: box.height - m.top - m.bottom };
  if (usable.width < MIN_USABLE.width || usable.height < MIN_USABLE.height) {
    throw "The map is too small to capture Google's map from. Make the window larger, then try again.";
  }
  const pages = await api.planGooglePrint(target);
  const offset = {
    x: m.left + usable.width / 2 - box.width / 2,
    y: m.top + usable.height / 2 - box.height / 2,
  };
  const budget = Math.max(1, Math.min(PAGE_SHOTS, Math.floor(FILE_SHOTS / Math.max(1, pages.length))));
  const restore = host.keep();
  try {
    for (const [index, page] of pages.entries()) {
      const shots = planShots(page, usable, offset, host.dpr(), budget);
      for (const [k, shot] of shots.entries()) {
        const which = pages.length > 1 ? ` for page ${index + 1} of ${pages.length}` : '';
        host.capturing(`Capturing Google's map${which}, picture ${k + 1} of ${shots.length}. Keep this window open.`);
        if (!(await host.show(shot))) {
          throw "Google's map did not finish loading. Check the connection, or untick \"Print the map imagery\" and make the page again.";
        }
        const b = host.box();
        const nw = host.unproject(m.left, m.top);
        const se = host.unproject(m.left + usable.width, m.top + usable.height);
        const east = se.lng < nw.lng ? se.lng + 360 : se.lng;
        await api.captureGoogleView({
          page: index,
          rect: [b.x + m.left, b.y + m.top, usable.width, usable.height],
          viewport: host.viewport(),
          bounds: { west: nw.lng, south: se.lat, east, north: nw.lat },
          credit: k === 0 ? [b.x, b.y + b.height - CREDIT_HEIGHT, b.width, CREDIT_HEIGHT] : null,
        });
      }
    }
  } finally {
    host.capturing(null);
    restore();
  }
}
