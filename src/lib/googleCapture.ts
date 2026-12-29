/**
 * Printing over Google's map. Google offers no tiles the app may fetch, so the map is pictured in a
 * second view of the app's window that nobody sees (`src-tauri/src/google_view.rs`), while the app
 * stays usable: for each page, the view shows Google's embedded map over the page's area at a whole
 * zoom step, and native code takes a picture of it and keeps the map's part for that page. Native
 * code chooses that part, away from Google's own buttons and boxes at the map's edges, and keeps
 * Google's credit line from the foot of every picture; it prints one, with Google's name, over the
 * bottom right of the page's map.
 */
import { api, type GoogleFrame, type GooglePagePlan, type ImageryChoice, type PrintRequest, type PublishRequest } from './api';
import { EMBED_TOP_CUT, leftCut } from './embedCover';
import { EMBED_GRID, GOOGLE_MAXZOOM, embedViewAt, googleMaxZoom, type GoogleMap } from './online';

/** Most pictures for a page of the live preview: about the map as it is on screen, in seconds. */
export const DRAFT_SHOTS = 4;
/**
 * How much more map than the page the live preview's pictures show on each side, as a share of the
 * page, so a small move of the map needs no new pictures. The pictures' grid mostly adds more.
 */
export const DRAFT_SPARE = 0.1;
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
 * page's imagery, or the deepest that keeps within `budget` pictures, but never one where the world
 * is smaller than a picture (which would show more than 360 degrees), and a grid of map centres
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
  // At this zoom and deeper the world is at least as large as a picture, so none shows it twice.
  const minZoom = Math.max(0, Math.ceil(Math.log2(Math.max(usable.width, usable.height) / WORLD)));
  let zoom = Math.max(minZoom, Math.min(maxZoom, Math.ceil(Number.isFinite(want) ? want : 0)));
  for (;;) {
    const world = WORLD * 2 ** zoom;
    // On the grid, a cell is a whole number of grid steps, and half a step each side is spare.
    const step = (px: number) => (align ? Math.max(1, Math.floor(px / EMBED_GRID)) * EMBED_GRID : Math.max(1, px));
    const spare = align ? EMBED_GRID / world : 0;
    const cellX = step(usable.width - OVERLAP) / world;
    const cellY = step(usable.height - OVERLAP) / world;
    const nx = Math.ceil((spanX + spare) / cellX - 1e-9);
    const ny = Math.ceil((spanY + spare) / cellY - 1e-9);
    if (nx * ny <= Math.max(1, budget) || zoom <= minZoom) {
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

/**
 * The area a picture's usable part (`usable`: left, top, width, height in the view's CSS pixels)
 * shows when a view `width` by `height` shows `shot`, and whether Google's page could not be put
 * where the shot asks (as too near the top or foot of the map).
 */
export function viewBounds(
  map: GoogleMap,
  shot: Shot,
  [width, height]: [number, number],
  [left, top, w, h]: [number, number, number, number],
) {
  const cut = leftCut(width);
  const page = embedViewAt(map, shot.lat, shot.lng, shot.zoom, cut, EMBED_TOP_CUT);
  const world = WORLD * 2 ** shot.zoom;
  // The view's centre is half the cut strips right of and below the centre of Google's page.
  const x = mercX(page.lng) * world + cut / 2;
  const y = mercY(page.lat) * world + EMBED_TOP_CUT / 2;
  // Across the 180° meridian the two centres may be a whole world apart.
  const dx = (((x - mercX(shot.lng) * world) % world) + world * 1.5) % world - world / 2;
  const off = Math.max(Math.abs(dx), Math.abs(y - mercY(shot.lat) * world)) > 1;
  const edge = lngOf((x - width / 2 + left) / world);
  const west = ((((edge + 180) % 360) + 360) % 360) - 180;
  const yTop = (y - height / 2 + top) / world;
  return {
    bounds: { west, east: west + (w / world) * 360, north: latOf(yTop), south: latOf(yTop + h / world) },
    off,
  };
}

/** `page` with `spare` of its size more on each side, up to the ends of the map and one world wide. */
export function withSpare(page: GooglePagePlan, spare: number): GooglePagePlan {
  const [x0, x1, y0, y1] = [mercX(page.west), mercX(page.east), mercY(page.north), mercY(page.south)];
  const dx = Math.max(0, Math.min(spare * (x1 - x0), (1 - (x1 - x0)) / 2));
  const [top, foot] = [Math.max(0, y0 - spare * (y1 - y0)), Math.min(1, y1 + spare * (y1 - y0))];
  return {
    west: lngOf(x0 - dx),
    east: lngOf(x1 + dx),
    north: latOf(top),
    south: latOf(foot),
    width: Math.round((page.width * (x1 - x0 + 2 * dx)) / (x1 - x0)),
    height: Math.round((page.height * (foot - top)) / (y1 - y0)),
  };
}

/** What a capture needs from the app's window. */
export interface GoogleHost {
  /** The window's size in CSS pixels, which the view for the pictures takes. */
  viewport(): [number, number];
  /** Device pixels per CSS pixel. */
  dpr(): number;
  /** Says what is being captured; null when done. */
  capturing(note: string | null): void;
  /** True once nobody wants the pictures any more. */
  stopped(): boolean;
}

export const STOPPED = "Capturing Google's map was stopped.";
export const PAUSED = 'Capturing is paused while Photo Mapper is covered or minimized. Bring it to the front to continue.';

/** One capture at a time: a second one waits, as starting it would end the first. */
let turn: Promise<unknown> = Promise.resolve();

/**
 * Captures Google's map under every page of the print `target` names, before it is prepared, and
 * names the capture in the print's imagery choice so the print uses these pictures and no others.
 * A `draft`, for the live preview, takes few pictures, which make a coarser page sooner, and a
 * little more map than the page shows (`DRAFT_SPARE`). `onpicture` hears how many of all the
 * pictures are taken.
 * Throws a message the person can act on.
 */
export function captureGoogle(
  host: GoogleHost,
  target: { print: PrintRequest } | { publish: PublishRequest },
  draft = false,
  onpicture?: (done: number, total: number) => void,
): Promise<void> {
  const next = turn.then(() => capture(host, target, draft, onpicture));
  turn = next.catch(() => {});
  return next;
}

async function capture(
  host: GoogleHost,
  target: { print: PrintRequest } | { publish: PublishRequest },
  draft: boolean,
  onpicture?: (done: number, total: number) => void,
): Promise<void> {
  if (host.stopped()) throw STOPPED;
  const [width, height] = host.viewport();
  const frame: GoogleFrame = { map: [0, 0, width, height], viewport: [width, height] };
  const choice = 'print' in target ? target.print.imagery : target.publish.imagery;
  const map = (choice?.source ?? 'google') as GoogleMap;
  const started = await api.planGooglePrint({ ...target, frame, preview: draft });
  const { session, pages } = started;
  const [left, top, w, h] = started.usable;
  const usable = { width: w, height: h };
  const offset = { x: left + w / 2 - width / 2, y: top + h / 2 - height / 2 };
  const budget = Math.max(1, Math.min(draft ? DRAFT_SHOTS : PAGE_SHOTS, Math.floor(FILE_SHOTS / Math.max(1, pages.length))));
  try {
    // Google's page centre sits half its cut strips up and left of the view's centre.
    const align = { x: leftCut(width) / 2, y: EMBED_TOP_CUT / 2 };
    const shotsOf = (page: GooglePagePlan) => planShots(page, usable, offset, host.dpr(), budget, googleMaxZoom(map), align);
    const planned = pages.map((page) => {
      const more = draft ? shotsOf(withSpare(page, DRAFT_SPARE)) : null;
      // Near the top or foot of the map there may be no more to show.
      const reached = more?.every((shot) => !viewBounds(map, shot, [width, height], started.usable).off);
      return more && reached ? more : shotsOf(page);
    });
    const all = planned.flat();
    let taken = 0;
    onpicture?.(taken, all.length);
    for (const [index, shots] of planned.entries()) {
      for (const [k, shot] of shots.entries()) {
        if (host.stopped()) throw STOPPED;
        const what = pages.length > 1 ? `page ${index + 1} of ${pages.length}, Google` : "Google's map";
        const note = `Capturing ${what}: picture ${k + 1} of ${shots.length}. Keep the app open.`;
        const { bounds, off } = viewBounds(map, shot, [width, height], started.usable);
        if (off) {
          throw `Google's map could not be moved over all of page ${index + 1}, which reaches too near the top or foot of the map. Publish an area nearer the equator.`;
        }
        const view = { session, shots: all.slice(taken, taken + 1 + PAGES_AHEAD) };
        taken += 1;
        await shown(host, view, note);
        // Native code looks until two pictures in a row are the same, and ends the looking itself.
        while (!(await api.captureGoogleView({ session, page: index, frame, bounds }))) {
          await new Promise((r) => setTimeout(r, LOOK_AGAIN_MS));
          // The window may have been covered or minimized, which the view waits out.
          await shown(host, view, note);
        }
        onpicture?.(taken, all.length);
      }
    }
    if (choice) choice.capture = session;
  } finally {
    host.capturing(null);
    await api.endGooglePrint();
  }
}

/** Waits until the view shows the picture to take, however long the app stays out of sight. */
async function shown(host: GoogleHost, view: Parameters<typeof api.showGoogleView>[0], note: string): Promise<void> {
  let said = note;
  for (;;) {
    if (host.stopped()) throw STOPPED;
    host.capturing(said);
    const answer = await api.showGoogleView(view);
    if (answer === 'ready') {
      if (said !== note) host.capturing(note);
      return;
    }
    if (answer === 'waiting') {
      throw "Google's map did not finish loading. Check the connection, or untick \"Include the map imagery\" and make the page again.";
    }
    // Kept until the view is seen again, or the note would be replaced before anyone could read it.
    said = PAUSED;
    host.capturing(said);
  }
}
