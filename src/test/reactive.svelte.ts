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
