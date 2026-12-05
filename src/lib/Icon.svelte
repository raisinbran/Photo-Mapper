<script lang="ts">
  import { ICONS, type IconName } from './icons';

  let { name }: { name: IconName } = $props();
</script>

<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
  <path d={ICONS[name]} />
</svg>

<style>
  svg {
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.75;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
