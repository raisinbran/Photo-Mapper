/**
 * The page of the view that Google's map is pictured in for a print (`src-tauri/src/google_view.rs`).
 * The view sits past the window's edge, so nobody sees it and the app stays usable meanwhile.
 * Native code calls `pmShow` until it answers true and then takes the picture. The page waits on
 * the clock at each call, not on timers, which a web view may slow down for what nobody sees.
 */
import { EMBED_TOP_CUT, leftCut } from './lib/embedCover';
import type { Shot } from './lib/googleCapture';
import { embedViewAt, type GoogleMap } from './lib/online';

/** Least time from a page's load to it being shown, for its imagery to draw. */
const DRAW_MS = 1600;
/** Least time a page is on screen before its picture, so the view has drawn it. */
const SHOWN_MS = 300;

type Page = { el: HTMLIFrameElement; loadedAt?: number; shownAt?: number };
const pages = new Map<string, Page>();
/** When the view last came back into sight; a page needs its time to draw again from then. */
let seenSince = 0;

// A web view draws nothing while its window is covered or minimized, so nothing shown then counts.
document.addEventListener('visibilitychange', () => {
  seenSince = performance.now();
  for (const page of pages.values()) page.shownAt = undefined;
});

function load(src: string, cut: number): Page {
  const el = document.createElement('iframe');
  const page: Page = { el };
  el.title = 'Google map for a PDF';
  el.setAttribute('sandbox', 'allow-scripts allow-same-origin');
  el.referrerPolicy = 'no-referrer';
  el.tabIndex = -1;
  // Sized and cut as on the app's map, so Google's buttons and credit lie where native code expects.
  // A page for a later picture is see-through rather than hidden, so the view keeps drawing it.
  el.style.cssText = `position:absolute;border:0;opacity:0;left:-${cut}px;top:-${EMBED_TOP_CUT}px;width:calc(100% + ${cut}px);height:calc(100% + ${EMBED_TOP_CUT}px)`;
  el.onload = () => (page.loadedAt = performance.now());
  el.src = src;
  document.body.append(el);
  return page;
}

/**
 * Loads the pages for `shots`, shows the first once it has had time to draw, and says whether its
 * picture can be taken, or 'hidden' while the view is not drawn at all. The others load ahead
 * unseen; pages no longer asked for are dropped.
 */
function show(map: GoogleMap, shots: Shot[]): boolean | 'hidden' {
  const cut = leftCut(window.innerWidth);
  const wanted = shots.map((s) => embedViewAt(map, s.lat, s.lng, s.zoom, cut, EMBED_TOP_CUT).src);
  for (const [src, page] of pages) {
    if (wanted.includes(src)) continue;
    page.el.remove();
    pages.delete(src);
  }
  // Pages keep their order: moving one in the document would load it again.
  for (const src of wanted) if (!pages.has(src)) pages.set(src, load(src, cut));
  const current = pages.get(wanted[0]);
  const now = performance.now();
  if (document.hidden) return 'hidden';
  if (current?.loadedAt === undefined || now < Math.max(current.loadedAt, seenSince) + DRAW_MS) return false;
  if (current.shownAt === undefined) {
    for (const page of pages.values()) {
      page.shownAt = undefined;
      page.el.style.opacity = '0';
    }
    current.el.style.opacity = '1';
    current.shownAt = now;
  }
  return now - current.shownAt >= SHOWN_MS;
}

/** Whether the page just pictured has stayed on screen since it was shown. */
function steady(): boolean {
  return !document.hidden && [...pages.values()].some((page) => page.shownAt !== undefined);
}

Object.assign(window, { pmShow: show, pmSteady: steady });
