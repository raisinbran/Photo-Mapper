import { flushSync, mount, unmount, type Component } from 'svelte';

// Component tests mount a real Svelte component into happy-dom and check what the user would see.
// Put `// @vitest-environment happy-dom` at the top of the test file; other tests stay in Node.
export function render<P extends Record<string, unknown>>(component: Component<P>, props: P) {
  const target = document.body.appendChild(document.createElement('div'));
  const instance = mount(component, { target, props });
  flushSync();
  return {
    target,
    /** Waits for pending promises (such as a mocked API call), then lets Svelte update the page. */
    async settle() {
      await new Promise((resolve) => setTimeout(resolve, 0));
      flushSync();
    },
    destroy() {
      unmount(instance);
      target.remove();
    },
  };
}
