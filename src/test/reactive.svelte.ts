// A value a component test can change after mounting, so props that depend on it update.
export function box<T>(initial: T) {
  let value = $state(initial);
  return {
    get value() {
      return value;
    },
    set value(next: T) {
      value = next;
    },
  };
}

/** Runs `fn` as an effect of its own, as a component would; returns how to stop it. */
export function effect(fn: () => void): () => void {
  return $effect.root(() => {
    $effect(fn);
  });
}
