// A small memory cache of photo previews for the hover card, so a second look at a photo is
// instant. It holds object URLs, so every eviction revokes one; nothing else keeps them alive.

export type Fetcher = (id: number) => Promise<ArrayBuffer>;

export class ThumbCache {
  private urls = new Map<string, string>();
  private pending = new Map<string, Promise<string>>();

  constructor(
    private fetch: Fetcher,
    private limit = 32,
  ) {}

  /** The cached address, if this photo and revision were already loaded. */
  peek(id: number, rev: string | null): string | undefined {
    const key = `${id}:${rev ?? ''}`;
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
    const key = `${id}:${rev ?? ''}`;
    const hit = this.peek(id, rev);
    if (hit !== undefined) return Promise.resolve(hit);
    const inflight = this.pending.get(key);
    if (inflight) return inflight;
    const p = this.fetch(id)
      .then((bytes) => {
        const url = URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' }));
        this.urls.set(key, url);
        while (this.urls.size > this.limit) {
          const [oldKey, oldUrl] = this.urls.entries().next().value as [string, string];
          this.urls.delete(oldKey);
          URL.revokeObjectURL(oldUrl);
        }
        return url;
      })
      .finally(() => this.pending.delete(key));
    this.pending.set(key, p);
    return p;
  }

  clear() {
    for (const url of this.urls.values()) URL.revokeObjectURL(url);
    this.urls.clear();
  }
}
