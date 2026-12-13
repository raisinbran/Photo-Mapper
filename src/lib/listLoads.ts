/**
 * Orders the photo list's loads. Only the newest load may change the list, and only it may say
 * whether a removal has been caught up with: a superseded load's success does not count as a
 * refresh, and a superseded load's failure cannot overwrite a newer load's result.
 */
export function listLoads(onProblem: (problem: string | null) => void) {
  let seq = 0;
  // Set when photos were removed and no load started since has applied its rows yet.
  let behind = false;

  return {
    /**
     * Photos were removed: until a newer load applies, the list may show them. Loads already
     * running may have read the list before the removal, so they no longer count.
     */
    removed() {
      behind = true;
      seq += 1;
    },
    /** Fetches and applies the list if this is still the newest load; rethrows a failure. */
    async load<T>(fetch: () => Promise<T>, apply: (result: T) => void): Promise<void> {
      const mine = ++seq;
      let result: T;
      try {
        result = await fetch();
      } catch (e) {
        if (mine === seq && behind) onProblem(`The list could not be reloaded, so it may still show removed photos: ${e}`);
        throw e;
      }
      if (mine !== seq) return;
      apply(result);
      if (behind) {
        behind = false;
        onProblem(null);
      }
    },
  };
}
