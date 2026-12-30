<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { PrintableMap } from './online';
  import { tooltip } from './tooltip';

  let {
    picker,
    map,
    use = $bindable(),
    planPrints = $bindable(),
    maptilerKey = false,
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
    /** Whether a MapTiler key is saved, so that its printing switch has a use. */
    maptilerKey?: boolean;
    disabled?: boolean;
  } = $props();
</script>

<!-- The heading, then the list of maps with the on/off switch for printing it beside it. A switch
     that has nothing to do for now is greyed where it stands (owner, 2026-12-30). -->
<div class="map-setting">
  <h3>Map</h3>
  {@render picker?.()}
  <!-- The tooltip sits on a wrapper, so a greyed switch can still say why. -->
  <span class="print-map" use:tooltip={map ? 'Print the map behind the photos.' : 'Off: turn on online maps to print one.'}>
    <input type="checkbox" role="switch" aria-label="Include the map imagery" bind:checked={use} disabled={disabled || !map} />
  </span>
  {#if maptilerKey || map?.maptiler}
    <label class="opt" use:tooltip={!map?.maptiler ? 'Unused: pick a MapTiler map first.' : use ? '' : 'Off: turn on the map imagery first.'}>
      <input type="checkbox" role="switch" bind:checked={planPrints} disabled={disabled || !use || !map?.maptiler} />
      My MapTiler plan includes printing
    </label>
  {/if}
</div>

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
    display: flex;
    grid-column: 2;
  }
  .map-setting > :global(.pub-map),
  .map-setting > :global(.pub-map-off) {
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
