// Which photos get a picture on the map, and loading those pictures. The pictures are drawn above
// single (unclustered) photo dots; they take no pointer events, so hover and click still reach the dot.

import { loadPreview, type PreviewResult, type ThumbCache } from './thumbCache';

export const MAX_THUMB_MARKERS = 24;
/** Screen distance, in pixels, under which two pictures would cover each other. */
export const THUMB_SPACING_PX = 56;

export type Candidate = { id: number; x: number; y: number };

/**
 * The photos to picture: the selected one first, then those nearest the centre of the view, each
 * at least `spacing` pixels from every one already chosen, up to `max`. Ties go to the lower id.
 */
export function chooseMarkers(
  candidates: Candidate[],
  centre: { x: number; y: number },
  selectedId: number | null,
  max = MAX_THUMB_MARKERS,
  spacing = THUMB_SPACING_PX,
): number[] {
  const seen = new Set<number>();
  const unique = candidates.filter((c) => {
    if (seen.has(c.id)) return false;
    seen.add(c.id);
    return true;
  });
  const dist = (c: Candidate) => Math.hypot(c.x - centre.x, c.y - centre.y);
  unique.sort((a, b) => {
    if (a.id === selectedId) return -1;
    if (b.id === selectedId) return 1;
    return dist(a) - dist(b) || a.id - b.id;
  });
  const chosen: Candidate[] = [];
  for (const c of unique) {
    if (chosen.length === max) break;
    if (chosen.every((o) => Math.hypot(o.x - c.x, o.y - c.y) >= spacing)) chosen.push(c);
  }
  return chosen.map((c) => c.id);
}

export type Wanted = { id: number; rev: string | null };

/**
 * Loads the wanted pictures one at a time, so the shared cache's single waiting slot is never
 * asked for two at once. A new `want` replaces the old list: the old loop stops after the read it
 * is in. A missing preview is remembered and not asked for again; a read that was pushed out is
 * simply asked for on the next `want`.
 */
export class MarkerLoader {
  private turn = 0;
  private missing = new Set<string>();

  constructor(
    private cache: Pick<ThumbCache, 'peek'>,
    private load: (id: number, rev: string | null, stale: () => boolean) => Promise<PreviewResult>,
    private changed: () => void,
  ) {}

  private key = (w: Wanted) => `${w.id}:${w.rev ?? ''}`;

  /** Starts loading the pictures not yet in the cache, in order. */
  want(list: Wanted[]): void {
    const mine = ++this.turn;
    const stale = () => mine !== this.turn;
    void (async () => {
      for (const w of list) {
        if (stale()) return;
        if (this.missing.has(this.key(w)) || this.cache.peek(w.id, w.rev) !== undefined) continue;
        const r = await this.load(w.id, w.rev, stale);
        if (stale()) return;
        if (r.kind === 'missing') this.missing.add(this.key(w));
        if (r.kind === 'ok') this.changed();
      }
    })();
  }

  /** Stops any loading; nothing more is requested after this. */
  stop(): void {
    this.turn++;
  }
}

export const loadForMarker = (cache: ThumbCache) => (id: number, rev: string | null, stale: () => boolean) =>
  loadPreview(cache, id, rev, stale);
