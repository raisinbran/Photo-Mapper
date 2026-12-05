// Flag writes are bound to the point that was selected when the write started, and a point
// accepts one write at a time, so a slow write can never land on a different row or race itself.
// `reset` starts a new generation (the list switched source, for example fixtures to photos):
// a write still in flight from before is saved where it was sent but never touches the new
// sets, where the same numeric id names a different item.
export function createFlagger(
  flagged: Set<number>,
  pending: Set<number>,
  write: (id: number, flagged: boolean) => Promise<void>,
) {
  let generation = 0;
  async function toggle(id: number): Promise<void> {
    if (pending.has(id)) return;
    const started = generation;
    const next = !flagged.has(id);
    pending.add(id);
    try {
      await write(id, next);
      if (started !== generation) return;
      if (next) flagged.add(id);
      else flagged.delete(id);
    } finally {
      if (started === generation) pending.delete(id);
    }
  }
  function reset() {
    generation += 1;
    pending.clear();
  }
  return { toggle, reset };
}
