import { beforeEach, describe, expect, it, vi } from "vitest";
import { ThumbCache } from "./thumbCache";

let made = 0;
const revoked: string[] = [];
beforeEach(() => {
  made = 0;
  revoked.length = 0;
  vi.stubGlobal("URL", {
    createObjectURL: () => `blob:${++made}`,
    revokeObjectURL: (u: string) => revoked.push(u),
  });
});

const bytes = () => Promise.resolve(new ArrayBuffer(1));

describe("ThumbCache", () => {
  it("asks once for a photo and answers the second look at once", async () => {
    const fetch = vi.fn(bytes);
    const c = new ThumbCache(fetch);
    const a = await c.load(1, "r");
    expect(c.peek(1, "r")).toBe(a);
    expect(await c.load(1, "r")).toBe(a);
    expect(fetch).toHaveBeenCalledTimes(1);
  });
  it("shares one request between callers that ask while it loads", async () => {
    const fetch = vi.fn(bytes);
    const c = new ThumbCache(fetch);
    const [a, b] = await Promise.all([c.load(1, null), c.load(1, null)]);
    expect(a).toBe(b);
    expect(fetch).toHaveBeenCalledTimes(1);
  });
  it("asks again when the revision changes", async () => {
    const fetch = vi.fn(bytes);
    const c = new ThumbCache(fetch);
    await c.load(1, "a");
    await c.load(1, "b");
    expect(fetch).toHaveBeenCalledTimes(2);
  });
  it("keeps several reads waiting when asked to, dropping the oldest past that", async () => {
    const started: number[] = [];
    const release: (() => void)[] = [];
    const c = new ThumbCache(
      (id) => {
        started.push(id);
        return new Promise((r) => release.push(() => r(new ArrayBuffer(2))));
      },
      32,
      1,
      2,
    );
    const reads = [1, 2, 3, 4].map((id) => c.load(id, null).then(() => "ok", (e) => e.name));
    expect(await reads[1]).toBe("AbortError");
    for (let i = 0; i < 3; i++) {
      release[i]();
      await new Promise((r) => setTimeout(r));
    }
    expect(started).toEqual([1, 4, 3]);
    expect(await Promise.all(reads)).toEqual(["ok", "AbortError", "ok", "ok"]);
  });
  it("drops and revokes the least recently used preview past the limit", async () => {
    const c = new ThumbCache(bytes, 2);
    const first = await c.load(1, null);
    await c.load(2, null);
    c.peek(1, null);
    await c.load(3, null);
    expect(revoked).toEqual(["blob:2"]);
    expect(c.peek(1, null)).toBe(first);
    expect(c.peek(2, null)).toBeUndefined();
  });
  it("does not keep a failed request", async () => {
    const fetch = vi
      .fn()
      .mockRejectedValueOnce(new Error("no"))
      .mockImplementation(bytes);
    const c = new ThumbCache(fetch);
    await expect(c.load(1, null)).rejects.toThrow("no");
    await c.load(1, null);
    expect(fetch).toHaveBeenCalledTimes(2);
  });
  it("revokes everything on clear", async () => {
    const c = new ThumbCache(bytes);
    await c.load(1, null);
    await c.load(2, null);
    c.clear();
    expect(revoked.sort()).toEqual(["blob:1", "blob:2"]);
  });
});

describe("ThumbCache clear while loading", () => {
  it("drops an answer that arrives after clear, creates no address for it, and keeps a newer request", async () => {
    const waiting: ((b: ArrayBuffer) => void)[] = [];
    const fetch = vi.fn(() => new Promise<ArrayBuffer>((r) => waiting.push(r)));
    const c = new ThumbCache(fetch);
    const old = c.load(1, null);
    c.clear();
    const fresh = c.load(1, null);
    expect(fetch).toHaveBeenCalledTimes(2);
    waiting[0](new ArrayBuffer(1));
    await expect(old).rejects.toThrow("cleared");
    expect(made).toBe(0);
    expect(c.peek(1, null)).toBeUndefined();
    // The old request finishing must not have removed the newer request's shared entry.
    expect(c.load(1, null)).toBe(fresh);
    waiting[1](new ArrayBuffer(1));
    expect(await fresh).toBe("blob:1");
    expect(c.peek(1, null)).toBe("blob:1");
  });
});

describe("ThumbCache scheduling", () => {
  it("runs two requests at once and keeps only the newest of the rest", async () => {
    const waiting: ((b: ArrayBuffer) => void)[] = [];
    const fetch = vi.fn(() => new Promise<ArrayBuffer>((r) => waiting.push(r)));
    const c = new ThumbCache(fetch);
    const a = c.load(1, null);
    const b = c.load(2, null);
    const dropped = c.load(3, null);
    const newest = c.load(4, null);
    expect(fetch).toHaveBeenCalledTimes(2);
    await expect(dropped).rejects.toThrow("newer");
    waiting[0](new ArrayBuffer(1));
    await a;
    expect(fetch).toHaveBeenCalledTimes(3);
    waiting[1](new ArrayBuffer(1));
    waiting[2](new ArrayBuffer(1));
    await Promise.all([b, newest]);
    expect(c.peek(4, null)).toBeDefined();
    expect(c.peek(3, null)).toBeUndefined();
  });
  it("drops the waiting request on clear", async () => {
    const fetch = vi.fn(() => new Promise<ArrayBuffer>(() => {}));
    const c = new ThumbCache(fetch);
    c.load(1, null);
    c.load(2, null);
    const waits = c.load(3, null);
    c.clear();
    await expect(waits).rejects.toThrow("newer");
  });
});
