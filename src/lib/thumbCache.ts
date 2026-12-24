// A small memory cache of photo previews for the hover card, so a second look at a photo is
// instant. It holds object URLs, so every eviction revokes one; nothing else keeps them alive.

export type Fetcher = (id: number) => Promise<ArrayBuffer>;

export class ThumbCache {
  private urls = new Map<string, string>();
  private pending = new Map<string, Promise<string>>();
  /** Bumped by `clear`; an answer that began before it must not touch the cache. */
  private epoch = 0;
  private foreground = 0;
  private idleListeners = new Set<() => void>();

  /**
   * A card the person asked for (hover) is showing: automatic loading must give way to it. Call the
   * returned function when the card goes away.
   */
  acquireForeground(): () => void {
    this.foreground++;
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.foreground--;
      if (this.foreground === 0) for (const l of [...this.idleListeners]) l();
    };
  }

  get foregroundActive(): boolean {
    return this.foreground > 0;
  }

  /** Called whenever the last foreground card goes away, so paused automatic loading can resume. */
  onForegroundIdle(listener: () => void): () => void {
    this.idleListeners.add(listener);
    return () => this.idleListeners.delete(listener);
  }

  /** Changes whenever the cache is cleared, so a caller can tell a cleared cache from a displaced read. */
  get generation(): number {
    return this.epoch;
  }
  private active = 0;
  /**
   * Reads waiting for a slot, oldest first; the newest starts next. Sweeping over many markers must
   * not queue a decode for each, so by default only one waits. The list keeps one per row in sight.
   */
  private waiting: { start: () => void; drop: () => void }[] = [];

  constructor(
    private fetch: Fetcher,
    private limit = 32,
    private maxActive = 2,
    private maxWaiting = 1,
  ) {}

  /** Runs `job` now if a slot is free, else keeps it waiting, dropping the oldest past the limit. */
  private schedule(job: () => Promise<ArrayBuffer>): Promise<ArrayBuffer> {
    return new Promise((resolve, reject) => {
      const start = () => {
        this.active++;
        job()
          .then(resolve, reject)
          .finally(() => {
            this.active--;
            this.waiting.pop()?.start();
          });
      };
      if (this.active < this.maxActive) return start();
      this.waiting.push({
        start,
        drop: () =>
          reject(new DOMException("A newer preview was wanted.", "AbortError")),
      });
      if (this.waiting.length > this.maxWaiting) this.waiting.shift()?.drop();
    });
  }

  /** The cached address, if this photo and revision were already loaded. */
  peek(id: number, rev: string | null): string | undefined {
    const key = `${id}:${rev ?? ""}`;
    const url = this.urls.get(key);
    if (url !== undefined) {
      // Most recently used moves to the back.
      this.urls.delete(key);
      this.urls.set(key, url);
    }
    return url;
  }

  /** Loads a preview once; callers asking while it loads share the one request. */
  load(id: number, rev: string | null): Promise<string> {
    const key = `${id}:${rev ?? ""}`;
    const hit = this.peek(id, rev);
    if (hit !== undefined) return Promise.resolve(hit);
    const inflight = this.pending.get(key);
    if (inflight) return inflight;
    const epoch = this.epoch;
    const p: Promise<string> = this.schedule(() => this.fetch(id))
      .then((bytes) => {
        if (epoch !== this.epoch)
          throw new DOMException("Cache was cleared.", "AbortError");
        const url = URL.createObjectURL(
          new Blob([bytes], { type: "image/jpeg" }),
        );
        this.urls.set(key, url);
        while (this.urls.size > this.limit) {
          const [oldKey, oldUrl] = this.urls.entries().next().value as [
            string,
            string,
          ];
          this.urls.delete(oldKey);
          URL.revokeObjectURL(oldUrl);
        }
        return url;
      })
      .finally(() => {
        // Only the request that is still the current one for this key may remove its entry.
        if (this.pending.get(key) === p) this.pending.delete(key);
      });
    this.pending.set(key, p);
    return p;
  }

  clear() {
    this.epoch++;
    this.pending.clear();
    for (const w of this.waiting.splice(0)) w.drop();
    for (const url of this.urls.values()) URL.revokeObjectURL(url);
    this.urls.clear();
  }
}

export type PreviewResult =
  | { kind: "ok"; url: string }
  | { kind: "missing" }
  /** Pushed out by a newer read twice: never tried, so not a missing preview. */
  | { kind: "late" };

const isAbort = (e: unknown) => e instanceof DOMException && e.name === "AbortError";

/**
 * Loads a preview for a card. A read pushed out of the cache's single waiting slot by a newer one
 * was never tried, so it is asked for once more, but only while `stale()` is false and the cache
 * has not been cleared meanwhile. A second push-out is reported as late, never as a missing file;
 * a stale card or a cleared cache is reported as late too, and starts nothing.
 */
export async function loadPreview(
  cache: ThumbCache,
  id: number,
  rev: string | null,
  stale: () => boolean = () => false,
): Promise<PreviewResult> {
  for (let attempt = 0; attempt < 2; attempt++) {
    if (stale()) return { kind: "late" };
    const generation = cache.generation;
    try {
      return { kind: "ok", url: await cache.load(id, rev) };
    } catch (e) {
      if (!isAbort(e)) return { kind: "missing" };
      if (cache.generation !== generation) return { kind: "late" };
    }
  }
  return { kind: "late" };
}
