<script lang="ts">
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';
  import { tooltipRight } from './tooltip';

  export type Page = 'map' | 'photos' | 'drawings' | 'publish' | 'settings' | 'help';

  type Props = {
    current: Page;
    /** Why Publish is greyed out, if it is. */
    publishWhyNot: string | null;
    publishDisabled: boolean;
    /** The Publish view is showing, which needs the room sooner in a narrow window. */
    publishing: boolean;
    onpick: (page: Page) => void;
  };
  let { current, publishWhyNot, publishDisabled, publishing, onpick }: Props = $props();

  const KEY = 'pm.sidebar.collapsed';
  let collapsed = $state(localStorage.getItem(KEY) === 'true');

  /** Follows a media query; false where there is none to ask. */
  function watch(query: string, set: (matches: boolean) => void) {
    $effect(() => {
      const media = window.matchMedia?.(query);
      if (!media) return;
      const apply = () => set(media.matches);
      apply();
      media.addEventListener?.('change', apply);
      return () => media.removeEventListener?.('change', apply);
    });
  }
  let narrow = $state(false);
  let narrowForPublish = $state(false);
  watch('(max-width: 1000px)', (m) => (narrow = m));
  watch('(max-width: 1099px)', (m) => (narrowForPublish = m));

  /** A narrow window shrinks the menu by itself, without changing what the person chose. */
  const forced = $derived(narrow || (publishing && narrowForPublish));
  const icons = $derived(collapsed || forced);
  const toggleName = $derived(icons ? 'Expand menu' : 'Collapse menu');

  function toggle() {
    collapsed = !collapsed;
    localStorage.setItem(KEY, String(collapsed));
  }

  const TOP: { page: Page; label: string; icon: IconName; tip: string | null }[] = [
    { page: 'map', label: 'Map', icon: 'map', tip: 'Show map and any geolocated photos & CAD.' },
    { page: 'photos', label: 'Photos', icon: 'photos', tip: 'Manage photos.' },
    { page: 'drawings', label: 'Drawings', icon: 'drawing', tip: 'Import CAD drawings' },
    { page: 'publish', label: 'Publish', icon: 'publish', tip: 'Export one or more map areas.' },
  ];
  /** Empty text shows no bubble. */
  function tipText(i: (typeof TOP)[number], why: string | null): string {
    const text = why ?? i.tip;
    if (icons) return text ? `${i.label}: ${text}` : i.label;
    return text ?? '';
  }
  const BOTTOM: typeof TOP = [
    { page: 'settings', label: 'Settings', icon: 'settings', tip: null },
    { page: 'help', label: 'Help', icon: 'help', tip: null },
  ];
</script>

{#snippet item(i: (typeof TOP)[number])}
  {@const why = i.page === 'publish' ? publishWhyNot : null}
  <!-- The tooltip sits on a wrapper, so a greyed-out button can still say why. -->
  <!-- Settings and Help say nothing when the names show; in the narrow menu the name is all they say. -->
  <span class="wrap" use:tooltipRight={tipText(i, why)}>
    <button
      type="button"
      class="nav"
      aria-current={current === i.page ? 'page' : undefined}
      disabled={i.page === 'publish' && publishDisabled}
      onclick={() => onpick(i.page)}
    >
      <Icon name={i.icon} />
      <span class="label">{i.label}</span>
    </button>
  </span>
{/snippet}

<nav class="sidebar" class:icons aria-label="Main">
  <div class="brand">Photo Mapper</div>
  {#each TOP as i (i.page)}{@render item(i)}{/each}
  <div class="grow"></div>
  {#each BOTTOM as i (i.page)}{@render item(i)}{/each}
  <!-- Last and at the left in both states, so a second click in the same spot undoes the first. -->
  <span class="wrap toggle-wrap" use:tooltipRight={toggleName}>
    <button type="button" class="nav toggle" aria-label={toggleName} disabled={forced} onclick={toggle}>
      <Icon name={icons ? 'chevronRight' : 'chevronLeft'} />
    </button>
  </span>
</nav>

<style>
  /* Both states share one layout: only the width changes and the names hide, so no button moves. */
  .sidebar {
    --rail-item: var(--control-height);
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: var(--sidebar-width);
    min-width: 0;
    min-height: 0;
    overflow: hidden auto;
    padding: var(--space-3) var(--space-2);
    background: var(--color-surface-sidebar);
  }
  .sidebar.icons {
    width: calc(var(--rail-item) + 2 * var(--space-2));
  }
  /* Eases in and out like the macOS sidebar; the names fade while the width glides. */
  .sidebar {
    transition: width 260ms cubic-bezier(0.32, 0.72, 0, 1);
  }
  .brand,
  .label {
    transition: opacity 160ms ease;
  }
  @media (prefers-reduced-motion: reduce) {
    .sidebar,
    .brand,
    .label {
      transition: none;
    }
  }
  .brand {
    flex: none;
    overflow: hidden;
    white-space: nowrap;
    font-weight: 600;
    padding: var(--space-1) var(--space-2) var(--space-3);
  }
  /* Keeps its height, so the buttons under it stay where they are. */
  .icons .brand {
    opacity: 0;
  }
  .grow {
    flex: 1;
  }
  .wrap {
    display: flex;
    flex: none;
  }
  .nav {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    height: var(--rail-item);
    /* The 16px icon sits in the middle of the collapsed square. */
    padding: 0 calc((var(--rail-item) - 16px) / 2);
    overflow: hidden;
    border: none;
    border-radius: var(--radius-control);
    background: none;
    color: var(--color-text-muted);
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }
  .nav[aria-current='page'] {
    background: var(--color-surface-selected);
    color: var(--color-text);
    font-weight: 600;
  }
  .nav:disabled {
    opacity: 0.6;
    cursor: default;
  }
  /* Faded and clipped by the narrow rail: the name stays the button's name. */
  .icons .label {
    opacity: 0;
  }
  .toggle-wrap {
    align-self: flex-start;
  }
  .toggle {
    flex: none;
    width: var(--rail-item);
  }
</style>
