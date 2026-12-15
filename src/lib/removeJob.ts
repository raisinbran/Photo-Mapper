/** What a removal tells the person. A reload that fails afterwards is reported by the list's loads. */
export type RemovalOutcome = {
  note: { text: string; error: boolean };
};

const photos = (n: number) => (n === 1 ? '1 photo' : `${n} photos`);

/**
 * Removes the photos, then reloads. A refused removal is "nothing removed"; a removal that went
 * through stays reported as done even if the reload after it fails. That failure is reported by
 * the list's own loads, which know whether a newer load has already caught up.
 */
export async function runRemoval(
  ids: number[],
  calls: { remove: (ids: number[]) => Promise<number>; reload: () => Promise<void> },
): Promise<RemovalOutcome> {
  let removed: number;
  try {
    removed = await calls.remove(ids);
  } catch (e) {
    return { note: { text: `Nothing was removed: ${e}`, error: true } };
  }
  const note = { text: `Removed ${photos(removed)} from the library. Their files were not changed.`, error: false };
  try {
    await calls.reload();
  } catch {
    // Not "nothing removed": the removal went through, and the failed reload is shown on its own.
  }
  return { note };
}
