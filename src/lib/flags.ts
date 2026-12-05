// Flag writes are bound to the point that was selected when the write started, and a point
// accepts one write at a time, so a slow write can never land on a different row or race itself.
export function createFlagger(
  flagged: Set<number>,
  pending: Set<number>,
  write: (id: number, flagged: boolean) => Promise<void>,
) {
  return async function toggle(id: number): Promise<void> {
    if (pending.has(id)) return;
    const next = !flagged.has(id);
    pending.add(id);
    try {
      await write(id, next);
      if (next) flagged.add(id);
      else flagged.delete(id);
    } finally {
      pending.delete(id);
    }
  };
}
