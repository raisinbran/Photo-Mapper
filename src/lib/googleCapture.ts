/**
 * Printing over Google's map. Google offers no tiles the app may fetch, so the map is captured
 * from the app's own window: for each page, the map is moved over the page's area at a whole zoom
 * step, Google's embedded map is left to load, and native code takes a picture of the window and
 * keeps the map's part for that page. Native code chooses that part, away from Google's own
 * buttons and boxes at the map's edges, and keeps Google's credit line from the foot of every
 * picture; it prints one, with Google's name, over the bottom right of the page's map.
 */
import { api, type GoogleFrame, type GooglePagePlan, type ImageryChoice, type PrintRequest, type PublishRequest } from './api';
import { EMBED_TOP_CUT, leftCut } from './embedCover';
import { EMBED_GRID, GOOGLE_MAXZOOM, googleMaxZoom, type GoogleMap } from './online';

/** Most pictures for a page of the live preview: about the map as it is on screen, in seconds. */
export const DRAFT_SHOTS = 4;
/** Most pictures for one page, and for one file (as native code allows). */
export const PAGE_SHOTS = 36;
export const FILE_SHOTS = 600;
/**
 * CSS pixels by which neighbouring pictures overlap, so rounding never leaves a gap between them
 * (native code refuses a page that is not wholly covered).
 */
export const OVERLAP = 4;
/**
 * Pictures whose pages load ahead of the one being taken. Each page keeps its whole wait to draw;
 * the waits overlap instead of following one another.
 */
export const PAGES_AHEAD = 3;
/** Pause between two looks at a view that may still be drawing. */
export const LOOK_AGAIN_MS = 150;
/** The map's world at zoom 0, in CSS pixels (MapLibre's tile size). */
const WORLD = 512;

/** Whether a page's imagery is Google's map, which has to be captured before the page is made. */
export function needsCapture(choice: ImageryChoice | null): boolean {
  return choice?.source === 'google' || choice?.source === 'google-map' || choice?.source === 'google-terrain';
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
 * pixel, which Google's map draws at. With `align`, how far Google's page centre sits up and left of
 * the map's centre, every shot puts the page centre on an `EMBED_GRID` corner, as the map on screen
 * does, so Google is sent no exact place: shots are a whole number of cells apart and the grid gets
 * half a cell of spare on each side for the rounding.
 */
export function planShots(
  page: GooglePagePlan,
  usable: { width: number; height: number },
  offset: { x: number; y: number },
  dpr: number,
  budget: number,
  maxZoom = GOOGLE_MAXZOOM,
  align: { x: number; y: number } | null = null,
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
    // On the grid, a cell is a whole number of grid steps, and half a step each side is spare.
    const step = (px: number) => (align ? Math.max(1, Math.floor(px / EMBED_GRID)) * EMBED_GRID : Math.max(1, px));
    const spare = align ? EMBED_GRID / world : 0;
    const cellX = step(usable.width - OVERLAP) / world;
    const cellY = step(usable.height - OVERLAP) / world;
    const nx = Math.ceil((spanX + spare) / cellX - 1e-9);
    const ny = Math.ceil((spanY + spare) / cellY - 1e-9);
    if (nx * ny <= Math.max(1, budget) || zoom === 0) {
      // The grid is centred on the page, so any overhang is shared by both sides.
      let sx = x0 + (spanX - nx * cellX) / 2 - offset.x / world;
      let sy = y0 + (spanY - ny * cellY) / 2 - offset.y / world;
      if (align) {
        // Move the whole grid at most half a step, so each page centre (the map centre less
        // `align`) is a grid corner.
        const snap = (v: number) => (Math.round((v * world) / EMBED_GRID) * EMBED_GRID) / world;
        sx = snap(sx + cellX / 2 - align.x / world) - cellX / 2 + align.x / world;
        sy = snap(sy + cellY / 2 - align.y / world) - cellY / 2 + align.y / world;
      }
      const shots: Shot[] = [];
      for (let j = 0; j < ny; j++) {
        for (let i = 0; i < nx; i++) {
          const cx = sx + (i + 0.5) * cellX;
          const cy = sy + (j + 0.5) * cellY;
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
  /**
   * Moves the map, then waits for Google's page for that view to load and draw; false on timeout.
   * Google's pages for `next`, the pictures after this one, start loading meanwhile, unseen.
   */
  show(shot: Shot, next: Shot[]): Promise<boolean>;
  /** The place under a point of the map box, in CSS pixels from its top left. */
  unproject(x: number, y: number): { lng: number; lat: number };
  /** Shows only Google's map and this note while pictures are taken; null shows everything again. */
  capturing(note: string | null): void;
  /** Keeps the camera as it is now; the returned function puts it back. */
  keep(): () => void;
}

/** Where the host's map sits in the window now. */
function frameOf(host: GoogleHost): GoogleFrame {
  const b = host.box();
  return { map: [b.x, b.y, b.width, b.height], viewport: host.viewport() };
}

function sameFrame(a: GoogleFrame, b: GoogleFrame): boolean {
  const x = [...a.map, ...a.viewport];
  const y = [...b.map, ...b.viewport];
  return x.every((v, i) => Math.abs(v - y[i]) <= 0.5);
}

export const FRAME_CHANGED =
  'The window changed size while Google\'s map was being captured. Keep the window as it is until the capture is done, then try again.';

/**
 * Captures Google's map under every page of the print `target` names, before it is prepared, and
 * names the capture in the print's imagery choice so the print uses these pictures and no others.
 * `pageShots` is the most pictures for a page; fewer make a coarser page sooner. `onpicture` hears
 * how many of all the pictures are taken.
 * Stops if the window changes size or the map cannot be moved where a picture needs it. Throws a
 * message the person can act on.
 */
export async function captureGoogle(
  host: GoogleHost,
  target: { print: PrintRequest } | { publish: PublishRequest },
  pageShots = PAGE_SHOTS,
  onpicture?: (done: number, total: number) => void,
): Promise<void> {
  const frame = frameOf(host);
  const choice = 'print' in target ? target.print.imagery : target.publish.imagery;
  const maxZoom = googleMaxZoom((choice?.source ?? 'google') as GoogleMap);
  const started = await api.planGooglePrint({ ...target, frame });
  const { session, pages } = started;
  const [left, top, width, height] = started.usable;
  const usable = { width, height };
  const offset = { x: left + width / 2 - frame.map[2] / 2, y: top + height / 2 - frame.map[3] / 2 };
  const budget = Math.max(1, Math.min(pageShots, Math.floor(FILE_SHOTS / Math.max(1, pages.length))));
  const restore = host.keep();
  try {
    // Google's page centre sits half its cut strips up and left of the map's centre.
    const align = { x: leftCut(frame.map[2]) / 2, y: EMBED_TOP_CUT / 2 };
    const planned = pages.map((page) => planShots(page, usable, offset, host.dpr(), budget, maxZoom, align));
    const all = planned.flat();
    let taken = 0;
    onpicture?.(taken, all.length);
    for (const [index, shots] of planned.entries()) {
      for (const [k, shot] of shots.entries()) {
        const which = pages.length > 1 ? ` for page ${index + 1} of ${pages.length}` : '';
        host.capturing(`Capturing Google's map${which}, picture ${k + 1} of ${shots.length}. Keep this window open.`);
        const loaded = await host.show(shot, all.slice(taken + 1, taken + 1 + PAGES_AHEAD));
        taken += 1;
        const now = frameOf(host);
        // Checked first: a resize also stops the page from loading, and is the reason to give.
        if (!sameFrame(frame, now)) throw FRAME_CHANGED;
        if (!loaded) {
          throw "Google's map did not finish loading. Check the connection, or untick \"Include the map imagery\" and make the page again.";
        }
        const nw = host.unproject(left, top);
        const se = host.unproject(left + width, top + height);
        const centre = host.unproject(frame.map[2] / 2, frame.map[3] / 2);
        // Near the map's edge the map cannot be moved all the way; that part would be left out.
        const world = WORLD * 2 ** shot.zoom;
        const off = Math.max(
          Math.abs(mercX(centre.lng) - mercX(shot.lng)) * world,
          Math.abs(mercY(centre.lat) - mercY(shot.lat)) * world,
        );
        if (off > 1) {
          throw `Google's map could not be moved over all of page ${index + 1}, which reaches too near the top or foot of the map. Publish an area nearer the equator.`;
        }
        const east = se.lng < nw.lng ? se.lng + 360 : se.lng;
        const bounds = { west: nw.lng, south: se.lat, east, north: nw.lat };
        // Native code looks until two pictures in a row are the same, and ends the looking itself.
        while (!(await api.captureGoogleView({ session, page: index, frame: frameOf(host), bounds }))) {
          await new Promise((r) => setTimeout(r, LOOK_AGAIN_MS));
        }
        onpicture?.(taken, all.length);
      }
    }
    const choice = 'print' in target ? target.print.imagery : target.publish.imagery;
    if (choice) choice.capture = session;
  } finally {
    host.capturing(null);
    restore();
  }
}
