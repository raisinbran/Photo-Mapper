<script lang="ts">
  import { tick } from 'svelte';
  import type { PhotoGroup } from './api';

  type Props = {
    label: string;
    groups: PhotoGroup[];
    disabled: boolean;
    onpick: (group: PhotoGroup) => void;
  };
  let { label, groups, disabled, onpick }: Props = $props();

  let open = $state(false);
  let root = $state<HTMLElement>();
  const KINDS = [
    { kind: 'project', title: 'Projects' },
    { kind: 'tag', title: 'Tags' },
  ] as const;

  async function toggle() {
    open = !open;
    if (!open) return;
    await tick();
    root?.querySelector<HTMLElement>('.menu button')?.focus();
  }
  function close() {
    open = false;
    root?.querySelector<HTMLElement>('button')?.focus();
  }
  /** A button pressed with the keyboard sends a click but no pointerdown, so both are heard. */
  function away(e: Event) {
    if (open && !root?.contains(e.target as Node)) open = false;
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && open) {
      e.stopPropagation();
      close();
    }
  }
</script>

<svelte:window onpointerdown={away} onclickcapture={away} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="add" bind:this={root} {onkeydown}>
  <button class="opener" aria-expanded={open} {disabled} onclick={toggle}>{label}</button>
  {#if open && !disabled}
    <div class="menu" role="group" aria-label="Add to">
      {#if groups.length === 0}
        <p>Make a project or tag first, with + in the left column.</p>
      {/if}
      {#each KINDS as k (k.kind)}
        {@const list = groups.filter((g) => g.kind === k.kind)}
        {#if list.length > 0}
          <h3>{k.title}</h3>
          {#each list as g (g.id)}
            <button
              onclick={() => {
                close();
                onpick(g);
              }}>{g.name}</button
            >
          {/each}
        {/if}
      {/each}
    </div>
  {/if}
</div>

<style>
  .add {
    position: relative;
  }
  .opener {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-control);
    white-space: nowrap;
    cursor: pointer;
  }
  .opener:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .menu {
    position: absolute;
    top: calc(100% + var(--space-1));
    left: 0;
    z-index: 3;
    display: flex;
    flex-direction: column;
    width: 200px;
    max-height: 260px;
    overflow-y: auto;
    padding: var(--space-1);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    box-shadow: var(--shadow-overlay);
  }
  .menu button {
    flex: none;
    height: var(--control-height);
    padding: 0 var(--space-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    border: none;
    border-radius: var(--radius-control);
    background: none;
    cursor: pointer;
  }
  .menu button:hover {
    background: var(--color-surface-hover);
  }
  h3,
  p {
    margin: 0;
    padding: var(--space-1) var(--space-2);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
</style>
