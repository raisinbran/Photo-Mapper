/**
 * Marks each scrolling area with data-scroll-bar while its scroll bar should show: while the pointer
 * is anywhere in the card it belongs to, or for a moment after a key scrolls it (the look is in
 * tokens.css). Adapted from Scribe: CSS alone can't do this, because a scroll bar is not repainted
 * when only :hover changes.
 */
const CARDS = '.card, .pub-settings, .main, .details, .collections, .screen';
const SCROLL_KEYS = new Set(['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' ', 'Tab']);
/** Long enough for a smooth scroll to finish after its key. */
const KEY_COUNTS_MS = 700;
const KEY_SHOWS_MS = 1000;
/** `--scrollbar-size` in tokens.css. */
const BAR_PX = 8;

const scrolls = (el: Element) => el.scrollHeight > el.clientHeight + 1;

export function installScrollBars(win: Window = window): () => void {
  let hovered = new Set<Element>();
  const keyed = new Map<Element, ReturnType<typeof setTimeout>>();
  let lastKeyAt = -Infinity;
  const stop = new AbortController();

  /** Whether the pointer is over the strip of a scrolling area's own scroll bar. */
  const onBar = (e: PointerEvent) => {
    const area = win.document.elementFromPoint?.(e.clientX, e.clientY);
    if (!area || !scrolls(area)) return false;
    const box = area.getBoundingClientRect();
    // By the bar's own width, so it holds whether or not the bar takes room from the content.
    return e.clientX >= box.right - BAR_PX && e.clientX <= box.right;
  };

  const mark = (area: Element) => area.toggleAttribute('data-scroll-bar', hovered.has(area) || keyed.has(area));

  function hover(target: EventTarget | null) {
    const before = hovered;
    hovered = new Set();
    const at = target instanceof Element ? target : null;
    for (let el = at; el; el = el.parentElement) if (scrolls(el)) hovered.add(el);
    const card = at?.closest(CARDS);
    if (card) for (const el of card.querySelectorAll('*')) if (scrolls(el)) hovered.add(el);
    for (const area of new Set([...before, ...hovered])) mark(area);
  }

  const listen = <K extends keyof WindowEventMap>(type: K, handle: (event: WindowEventMap[K]) => void) =>
    win.addEventListener(type, handle, { capture: true, passive: true, signal: stop.signal });

  // A held button may be dragging the bar, which stays until release even if the pointer strays.
  listen('pointerover', (e) => {
    if (e.buttons === 0) hover(e.target);
  });
  // Moving onto a scroll bar can also report that the pointer left for nothing; the bar stays then.
  listen('pointerout', (e) => {
    if (e.buttons === 0 && e.relatedTarget === null && !onBar(e)) hover(null);
  });
  // Releasing a scroll bar can send only the mouse event.
  listen('mouseup', (e) => hover(win.document.elementFromPoint?.(e.clientX, e.clientY) ?? null));
  listen('keydown', (e) => {
    if (SCROLL_KEYS.has(e.key)) lastKeyAt = performance.now();
  });
  listen('scroll', (e) => {
    const area = e.target;
    if (!(area instanceof Element) || performance.now() - lastKeyAt > KEY_COUNTS_MS) return;
    clearTimeout(keyed.get(area));
    keyed.set(
      area,
      setTimeout(() => {
        keyed.delete(area);
        mark(area);
      }, KEY_SHOWS_MS),
    );
    mark(area);
  });
  return () => {
    stop.abort();
    for (const t of keyed.values()) clearTimeout(t);
  };
}
