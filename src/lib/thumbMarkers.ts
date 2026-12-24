// Which photos get a picture on the map, and loading those pictures. The pictures are drawn above
// single (unclustered) photo dots; they take no pointer events, so hover and click still reach the dot.

import { loadPreview, type PreviewResult, type ThumbCache } from './thumbCache';
import { inBackground } from './background';

export const MAX_THUMB_MARKERS = 24;
/**
 * Pictures are axis-aligned squares, so two of them are apart only when their centres differ by at
 * least a picture's width (and a gap) along one axis. This is that spacing for the default 16 px
 * root size; the map reads the real size from the page's CSS.
 */
export const THUMB_SPACING_PX = 60;

export type Candidate = { id: number; x: number; y: number };

/**
 * The photos to picture: the selected one first, then those nearest the centre of the view, each
 * a full `spacing` apart from every one already chosen along the x or the y axis (a Chebyshev
 * test, which keeps square pictures from overlapping even on a diagonal), up to `max`. Ties go to
 * the lower id.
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
    if (chosen.every((o) => Math.max(Math.abs(o.x - c.x), Math.abs(o.y - c.y)) >= spacing)) chosen.push(c);
  }
  return chosen.map((c) => c.id);
}

/** What a drawn picture was made from, so a changed photo can be told from an unchanged one. */
export type Drawn = { url: string; lon: number; lat: number };

/** What to do with the marker already drawn for a photo, given what it should be now. */
export function markerAction(drawn: Drawn | undefined, want: Drawn): 'create' | 'update' | 'keep' {
  if (!drawn) return 'create';
  return drawn.url === want.url && drawn.lon === want.lon && drawn.lat === want.lat ? 'keep' : 'update';
}

export type Wanted = { id: number; rev: string | null };

export type PlacedPicture = Drawn & { id: number };

/** What the map must do to show a picture; kept apart so the lifecycle can be tested without a map. */
export type LayerOps<E> = {
  create(p: PlacedPicture): E;
  update(entry: E, p: PlacedPicture): void;
  setSelected(entry: E, selected: boolean): void;
  remove(entry: E): void;
};

/**
 * The pictures on the map. Their sizes are fixed on screen but their anchors move with the camera,
 * so a set chosen at one zoom is wrong at another: all camera motion retires every picture and
 * wish, and nothing is chosen or drawn again until the motion has ended.
 */
export class ThumbLayer<E> {
  private entries = new Map<number, { entry: E; drawn: Drawn }>();
  private chosen: Wanted[] = [];
  private moving = false;

  constructor(private ops: LayerOps<E>) {}

  /** The map started moving: remove every picture and forget the chosen set. */
  begin(): void {
    this.moving = true;
    this.retire();
  }

  /** The map stopped moving. */
  end(): void {
    this.moving = false;
  }

  /** Removes every picture and forgets the chosen set (data replaced, or motion began). */
  retire(): void {
    this.chosen = [];
    for (const { entry } of this.entries.values()) this.ops.remove(entry);
    this.entries.clear();
  }

  /** Takes a freshly chosen set; refused, with false, while the map is moving. */
  choose(list: Wanted[]): boolean {
    if (this.moving) return false;
    this.chosen = list;
    return true;
  }

  get wanted(): Wanted[] {
    return this.chosen;
  }

  /** The picture drawn for a photo, if there is one now. */
  entry(id: number): E | undefined {
    return this.entries.get(id)?.entry;
  }

  /** Draws a picture for each chosen photo whose preview is loaded; removes the others. */
  render(
    urlOf: (w: Wanted) => string | undefined,
    positionOf: (id: number) => { lon: number; lat: number } | undefined,
    selectedId: number | null,
  ): void {
    if (this.moving) return;
    const shown = new Set<number>();
    for (const w of this.chosen) {
      const url = urlOf(w);
      const pos = positionOf(w.id);
      if (!url || !pos) continue;
      shown.add(w.id);
      const want: PlacedPicture = { id: w.id, url, lon: pos.lon, lat: pos.lat };
      const have = this.entries.get(w.id);
      const action = markerAction(have?.drawn, want);
      if (!have) this.entries.set(w.id, { entry: this.ops.create(want), drawn: want });
      else if (action === 'update') {
        this.ops.update(have.entry, want);
        have.drawn = want;
      }
      this.ops.setSelected(this.entries.get(w.id)!.entry, w.id === selectedId);
    }
    for (const [id, { entry }] of this.entries) {
      if (!shown.has(id)) {
        this.ops.remove(entry);
        this.entries.delete(id);
      }
    }
  }
}

/**
 * Loads the wanted pictures one at a time, so the shared cache's single waiting slot is never
 * asked for two at once. A new `want` replaces the old list: the old loop stops after the read it
 * is in. A missing preview is remembered and not asked for again; a read that was pushed out is
 * simply asked for on the next `want`.
 */
export class MarkerLoader {
  private turn = 0;
  private missing = new Set<string>();
  private started = 0;

  constructor(
    private cache: Pick<ThumbCache, 'peek'>,
    private load: (id: number, rev: string | null, stale: () => boolean) => Promise<PreviewResult>,
    private changed: () => void,
  ) {}

  /** A catalog or availability refresh: a preview that was missing may be there now. */
  forgetMissing(): void {
    this.missing.clear();
  }

  private key = (w: Wanted) => `${w.id}:${w.rev ?? ''}`;

  /** How many preview reads this loader has started, ever; a timing test compares two readings. */
  get reads(): number {
    return this.started;
  }

  /** True when this photo's preview was found missing and will not be asked for again. */
  isMissing(w: Wanted): boolean {
    return this.missing.has(this.key(w));
  }

  /** Starts loading the pictures not yet in the cache, in order. */
  want(list: Wanted[]): void {
    const mine = ++this.turn;
    const stale = () => mine !== this.turn;
    void (async () => {
      for (const w of list) {
        if (stale()) return;
        if (this.missing.has(this.key(w)) || this.cache.peek(w.id, w.rev) !== undefined) continue;
        this.started++;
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

/**
 * Automatic loading: it takes its turn with the other background reads, and starts nothing, and
 * retries nothing, while a card the person asked for is showing.
 */
export const loadForMarker = (cache: ThumbCache) => (id: number, rev: string | null, stale: () => boolean) =>
  inBackground(() => loadPreview(cache, id, rev, () => stale() || cache.foregroundActive));

/** The copy of a longitude, a whole number of worlds away, that is nearest `centreLon`. */
export function nearestCopy(lon: number, centreLon: number): number {
  return lon + 360 * Math.round((centreLon - lon) / 360);
}
