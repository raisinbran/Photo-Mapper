// Decides when a map error means "the map could not start". MapLibre reports recoverable
// problems (a cancelled request after a click, zoom or resize while the style is still loading)
// through the same `error` event as fatal ones, so an error is only shown if the map has still
// not loaded after a grace period, and a late `load` withdraws it.

export type StartGuard = {
  /** An error arrived. Shown after the grace period unless the map loads first. */
  error(message: string): void;
  /** The map finished loading: forget pending and shown errors. */
  loaded(): void;
  /** Stop the pending timer (the map is being removed). */
  dispose(): void;
};

export function createStartGuard(
  show: (message: string | null) => void,
  graceMs = 4000,
  timers: {
    set: (fn: () => void, ms: number) => unknown;
    clear: (h: unknown) => void;
  } = { set: (fn, ms) => setTimeout(fn, ms), clear: (h) => clearTimeout(h as ReturnType<typeof setTimeout>) },
): StartGuard {
  let pending: unknown = null;
  let done = false;
  let shown = false;
  const cancel = () => {
    if (pending !== null) timers.clear(pending);
    pending = null;
  };
  return {
    error(message) {
      // The grace period runs from the first error, so a stream of errors cannot postpone it.
      if (done || pending !== null || shown) return;
      pending = timers.set(() => {
        pending = null;
        if (!done) {
          shown = true;
          show(message);
        }
      }, graceMs);
    },
    loaded() {
      done = true;
      cancel();
      shown = false;
      show(null);
    },
    dispose() {
      done = true;
      cancel();
    },
  };
}
