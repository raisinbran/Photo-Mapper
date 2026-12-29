<script lang="ts">
  import type { PrintableMap } from './online';

  let {
    map,
    use = $bindable(),
    planPrints = $bindable(),
    disabled = false,
  }: {
    /** The map shown now, or null when nothing online can be printed under the page. */
    map: PrintableMap | null;
    /** Whether to print the map under the page. */
    use: boolean;
    /** The person's word that their MapTiler plan includes printing. */
    planPrints: boolean;
    disabled?: boolean;
  } = $props();
</script>

{#if map}
  <label class="opt"><input type="checkbox" role="switch" bind:checked={use} {disabled} /> Include the map imagery</label>
  {#if use && map.maptiler}
    <label class="opt">
      <input type="checkbox" role="switch" bind:checked={planPrints} {disabled} />
      My MapTiler plan includes printing
    </label>
  {/if}
{/if}

<style>
  .opt {
    display: flex;
    gap: var(--space-1);
    align-items: center;
  }
</style>
