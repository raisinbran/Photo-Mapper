<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { PrintableMap } from './online';
  import { tooltip } from './tooltip';

  let {
    picker,
    map,
    use = $bindable(),
    disabled = false,
  }: {
    /** The list of maps, where online maps are on. */
    picker?: Snippet;
    /** The map shown now, or null when nothing online can be printed under the page. */
    map: PrintableMap | null;
    /** Whether to print the map under the page. */
    use: boolean;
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
</style>
