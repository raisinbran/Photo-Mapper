<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { PrintableMap } from './online';
  import { tooltip } from './tooltip';

  let {
    picker,
    map,
    use = $bindable(),
    planPrints = $bindable(),
    disabled = false,
  }: {
    /** The list of maps, where online maps are on. */
    picker?: Snippet;
    /** The map shown now, or null when nothing online can be printed under the page. */
    map: PrintableMap | null;
    /** Whether to print the map under the page. */
    use: boolean;
    /** The person's word that their MapTiler plan includes printing. */
    planPrints: boolean;
    disabled?: boolean;
  } = $props();
</script>

{#if picker || map}
  <!-- The heading, then the list of maps with the on/off switch for printing it beside it. -->
  <div class="map-setting">
    <h3>Map</h3>
    {@render picker?.()}
    {#if map}
      <input
        class="print-map"
        type="checkbox"
        role="switch"
        aria-label="Include the map imagery"
        use:tooltip={'Print the map behind the photos.'}
        bind:checked={use}
        {disabled}
      />
    {/if}
    {#if map && use && map.maptiler}
      <label class="opt">
        <input type="checkbox" role="switch" bind:checked={planPrints} {disabled} />
        My MapTiler plan includes printing
      </label>
    {/if}
  </div>
{/if}

<style>
  .map-setting {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--space-2);
  }
  h3 {
    grid-column: 1 / -1;
  }
  .print-map {
    grid-column: 2;
  }
  .map-setting > :global(.pub-map) {
    grid-column: 1;
    min-width: 0;
    width: 100%;
  }
  .opt {
    display: flex;
    gap: var(--space-1);
    align-items: center;
    grid-column: 1 / -1;
  }
</style>
