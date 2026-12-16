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
  <label class="opt"><input type="checkbox" bind:checked={use} {disabled} /> Print the map imagery under the photos and drawings</label>
  {#if use && map.maptiler}
    <label class="opt">
      <input type="checkbox" bind:checked={planPrints} {disabled} />
      My MapTiler plan includes map printing (Flex or Custom; the Free plan does not)
    </label>
    <p class="muted">MapTiler allows printed maps up to A4 for your own use (Letter is slightly wider, so choose A4), and counts each print against the plan's monthly allowance.</p>
  {/if}
  {#if use && map.google}
    <p class="muted">Google's map is captured from this window, which shows only the map until it is done. Google allows printing its maps for non-commercial or personal use, with its credit: each different credit line Google shows for the page is printed at the foot of the map. If the map looked blank anywhere, the preview names those pages to check.</p>
  {/if}
{/if}

<style>
  .opt {
    display: flex;
    gap: var(--space-1);
    align-items: center;
  }
  .muted {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
</style>
