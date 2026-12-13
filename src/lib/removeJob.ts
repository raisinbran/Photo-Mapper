/** What a removal tells the person: its outcome, and separately any reload that failed after it. */
export type RemovalOutcome = {
  note: { text: string; error: boolean };
  /** Set only when the removal went through but the list could not be reloaded. */
  reloadError: string | null;
};

const photos = (n: number) => (n === 1 ? '1 photo' : `${n} photos`);

/**
 * Removes the photos, then reloads. A refused removal is "nothing removed"; a removal that went
 * through stays reported as done even if the reload after it fails, which is reported on its own.
 */
export async function runRemoval(
  ids: number[],
  calls: { remove: (ids: number[]) => Promise<number>; reload: () => Promise<void> },
): Promise<RemovalOutcome> {
  let removed: number;
  try {
    removed = await calls.remove(ids);
  } catch (e) {
    return { note: { text: `Nothing was removed: ${e}`, error: true }, reloadError: null };
  }
  const note = { text: `Removed ${photos(removed)} from the library. Their files were not changed.`, error: false };
  try {
    await calls.reload();
    return { note, reloadError: null };
  } catch (e) {
    return { note, reloadError: `The photos were removed, but the list could not be reloaded: ${e}` };
  }
}
