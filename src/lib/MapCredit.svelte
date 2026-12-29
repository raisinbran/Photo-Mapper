<script lang="ts">
  import { tooltip } from './tooltip';

  type Props = {
    /** The whole credit. */
    full: string;
    /** A shorter line for services whose terms allow the rest to be a click away. */
    short?: string;
  };
  let { full, short }: Props = $props();

  let open = $state(false);
  /** The closed line does not fit and ends in an ellipsis. */
  let cut = $state(false);
  let box: HTMLParagraphElement;

  function watchWidth(node: HTMLElement) {
    const observer = new ResizeObserver(() => {
      if (!open) cut = node.scrollWidth > node.clientWidth;
    });
    observer.observe(node);
    return { destroy: () => observer.disconnect() };
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') open = false;
  }}
  onpointerdown={(e) => {
    if (!box.contains(e.target as Node)) open = false;
  }}
/>

<p class="line" class:open bind:this={box}>
  <!-- Focusable while open, so the keyboard can scroll a line wider than the map. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <span use:watchWidth tabindex={open ? 0 : undefined}>{open ? full : (short ?? full)}</span>
  {#if open || cut || short}
    <button type="button" aria-label="Full map credit" aria-expanded={open}
      use:tooltip={open ? 'Show less' : 'Full map credit'} onclick={() => (open = !open)}>ⓘ</button>
  {/if}
</p>

<style>
  .line {
    display: flex;
    align-items: flex-end;
    justify-content: flex-end;
    gap: var(--space-1);
    margin: 0;
    font-size: var(--text-credit);
    line-height: 1.3;
  }
  span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Still one line when open: what does not fit scrolls sideways. */
  .open span {
    overflow-x: auto;
    text-overflow: clip;
    scrollbar-width: thin;
  }
  button {
    flex: none;
    /* A full-size target in a small label: the margins keep it from making the line taller or wider. */
    width: var(--control-height);
    height: var(--control-height);
    margin: calc((1lh - var(--control-height)) / 2) calc((1em - var(--control-height)) / 2);
    border-radius: var(--radius-control);
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  /* The ring hugs the sign rather than the larger target, so it does not cover the text. */
  button:focus-visible {
    outline-offset: calc(-1 * var(--space-2) + var(--space-1) / 2);
  }
</style>
