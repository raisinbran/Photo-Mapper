// Loading the pictures for the photo pins on the map.

import { loadPreview, type PreviewResult, type ThumbCache } from './thumbCache';
import { inBackground } from './background';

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

  /**
   * Starts loading the pictures not yet in the cache, in order. One already there may have arrived
   * after its loop was stopped, unseen, so it is reported at once.
   */
  want(list: Wanted[]): void {
    const mine = ++this.turn;
    const stale = () => mine !== this.turn;
    if (list.some((w) => this.cache.peek(w.id, w.rev) !== undefined)) this.changed();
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
