import { describe, expect, it } from 'vitest';
import { createFlagger } from './flags';

function deferredWrite() {
  const calls: { id: number; flagged: boolean; resolve: () => void; reject: (e: Error) => void }[] = [];
  const write = (id: number, flagged: boolean) =>
    new Promise<void>((resolve, reject) => calls.push({ id, flagged, resolve, reject }));
  return { calls, write };
}

describe('createFlagger', () => {
  it('applies a delayed write to the point it started on, not the current selection', async () => {
    const flagged = new Set<number>();
    const pending = new Set<number>();
    const db = deferredWrite();
    const { toggle } = createFlagger(flagged, pending, db.write);
    let selected = 1;
    const done = toggle(selected);
    selected = 2; // the person selects another point before the write finishes
    db.calls[0].resolve();
    await done;
    expect(db.calls[0]).toMatchObject({ id: 1, flagged: true });
    expect([...flagged]).toEqual([1]);
    expect(selected).toBe(2);
  });

  it('ignores a second toggle of the same point while its write is pending', async () => {
    const flagged = new Set<number>();
    const pending = new Set<number>();
    const db = deferredWrite();
    const { toggle } = createFlagger(flagged, pending, db.write);
    const first = toggle(7);
    await toggle(7);
    expect(db.calls).toHaveLength(1);
    expect(pending.has(7)).toBe(true);
    db.calls[0].resolve();
    await first;
    expect(pending.has(7)).toBe(false);
    expect(flagged.has(7)).toBe(true);
  });

  it('leaves the flag unchanged when the write fails', async () => {
    const flagged = new Set<number>([3]);
    const pending = new Set<number>();
    const db = deferredWrite();
    const { toggle } = createFlagger(flagged, pending, db.write);
    const done = toggle(3);
    db.calls[0].reject(new Error('disk full'));
    await expect(done).rejects.toThrow('disk full');
    expect(flagged.has(3)).toBe(true);
    expect(pending.size).toBe(0);
  });

  it('drops a write that finishes after the source changed, so it cannot mark the new item with that id', async () => {
    const flagged = new Set<number>();
    const pending = new Set<number>();
    const db = deferredWrite();
    const flagger = createFlagger(flagged, pending, db.write);
    const done = flagger.toggle(1); // a fixture point with id 1
    flagger.reset(); // an import switched the list to photos; photo 1 is a different item
    const photoWrite = flagger.toggle(1);
    expect(db.calls).toHaveLength(2);
    db.calls[0].resolve(); // the old fixture write completes late
    await done;
    expect(flagged.has(1)).toBe(false);
    expect(pending.has(1)).toBe(true); // the photo's own write is still pending
    db.calls[1].resolve();
    await photoWrite;
    expect(flagged.has(1)).toBe(true);
    expect(pending.has(1)).toBe(false);
  });
});
