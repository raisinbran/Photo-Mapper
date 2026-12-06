<script lang="ts">
  import { onMount } from 'svelte';

  type Props = {
    items: { id: number; label: string }[];
    x: number;
    y: number;
    /** Open under the marker instead of over it, when there is no room above. */
    below: boolean;
    selectedId: number | null;
    onpick: (id: number) => void;
    onclose: () => void;
  };
  let { items, x, y, below, selectedId, onpick, onclose }: Props = $props();
  let root: HTMLDivElement;

  onMount(() => {
    (root.querySelector('button') as HTMLButtonElement | null)?.focus();
  });

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onclose();
      return;
    }
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (step === 0) return;
    e.preventDefault();
    const buttons = [...root.querySelectorAll('button')];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    buttons[Math.min(buttons.length - 1, Math.max(0, at + step))]?.focus();
  }
</script>

<!-- Modeless on purpose: the map stays usable, and Escape, a pick or any map action closes it. -->
<div
  class="stack"
  bind:this={root}
  style:left="{x}px"
  style:top="{y}px"
  class:below
  role="dialog"
  aria-label="{items.length} photos at this spot"
  tabindex="-1"
  onkeydown={key}
>
  <p class="count">{items.length} photos at this spot</p>
  <ul>
    {#each items as item (item.id)}
      <li>
        <button aria-pressed={item.id === selectedId} onclick={() => onpick(item.id)}>
          {item.label}
        </button>
      </li>
    {/each}
  </ul>
</div>

<style>
  .stack {
    position: absolute;
    transform: translate(-50%, calc(-100% - 14px));
    max-width: min(18rem, 90%);
    max-height: 14rem;
    overflow-y: auto;
    padding: var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card);
    color: var(--color-text);
    z-index: 2;
  }
  .stack.below {
    transform: translate(-50%, 14px);
  }
  .count {
    margin: 0 0 var(--space-1);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  button {
    display: block;
    width: 100%;
    min-height: var(--control-height);
    padding: 0 var(--space-2);
    border: none;
    border-radius: var(--radius-control);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }
  button[aria-pressed='true'] {
    background: var(--color-card-inset);
    font-weight: 600;
  }
</style>
