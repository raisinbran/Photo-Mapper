<script lang="ts">
  import type { PhotoGroup, Point } from './api';
  import AddToMenu from './AddToMenu.svelte';
  import Icon from './Icon.svelte';
  import PhotoPreview from './PhotoPreview.svelte';
  import { tooltip } from './tooltip';
  import { dateFormats, formatDate } from './dates.svelte';

  type Props = {
    /** The photo pictured: the one the keyboard is on, if it is selected. */
    photo: Point | null;
    selected: ReadonlySet<number>;
    groups: PhotoGroup[];
    flagged: boolean;
    busy: boolean;
    onflag: () => void;
    onshow: (id: number) => void;
    onopen: (id: number) => void;
    onmember: (group: PhotoGroup, member: boolean) => void;
  };
  let { photo, selected, groups, flagged, busy, onflag, onshow, onopen, onmember }: Props = $props();

  const one = $derived(selected.size === 1 ? photo : null);
  /** Projects and tags holding at least one selected photo. */
  const holding = $derived(groups.filter((g) => g.photoIds.some((id) => selected.has(id))));
  const KINDS = [
    { kind: 'project', title: 'Projects' },
    { kind: 'tag', title: 'Tags' },
  ] as const;
</script>

<aside class="details" aria-label="Photo details">
  {#if selected.size === 0}
    <p class="muted">Select a photo to see its details.</p>
  {:else}
    {#if photo}
      <button class="preview" aria-label={`Open ${photo.label} larger`} use:tooltip={'View larger'} onclick={() => onopen(photo.id)}>
        <PhotoPreview id={photo.id} rev={photo.rev} label={photo.label} />
      </button>
    {/if}
    {#if one}
      <div>
        <strong>{one.label}</strong>
        <p class="muted">{one.taken ? formatDate(one.taken, dateFormats.library) : 'No date'}</p>
        <p class="muted">{one.camera ?? 'No camera recorded'}</p>
        <p class="muted">
          {one.lat === null || one.lon === null ? 'No location' : `${one.lat.toFixed(4)}, ${one.lon.toFixed(4)}`}
        </p>
        {#if one.missing}<p>Original missing</p>{/if}
      </div>
      <div class="row">
        <button disabled={one.lat === null || one.lon === null} onclick={() => one && onshow(one.id)}>Show on map</button>
        <button aria-pressed={flagged} disabled={busy} onclick={onflag}><Icon name="flag" /> {flagged ? 'Flagged' : 'Flag'}</button>
      </div>
    {:else}
      <strong>{selected.size.toLocaleString('en-US')} photos selected</strong>
    {/if}
    {#each KINDS as k (k.kind)}
      <section>
        <h2>{k.title}</h2>
        <div class="row">
          {#each holding.filter((g) => g.kind === k.kind) as g (g.id)}
            <span class="chip">
              <span class="chip-name">{g.name}</span>
              <button aria-label={`Remove from ${g.kind} ${g.name}`} use:tooltip={`Remove from ${g.kind}`} disabled={busy} onclick={() => onmember(g, false)}>×</button>
            </span>
          {/each}
          <AddToMenu label="+ Add" groups={groups.filter((g) => g.kind === k.kind)} disabled={busy} onpick={(g) => onmember(g, true)} />
        </div>
      </section>
    {/each}
  {/if}
</aside>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-height: 0;
    overflow-y: auto;
    padding: var(--space-3);
    border-radius: var(--radius);
    background: var(--color-card);
  }
  .preview {
    --preview-height: 45vh;
    flex: none;
    display: block;
    width: 100%;
    padding: 0;
    border: none;
    border-radius: var(--radius-control);
    background: none;
    cursor: zoom-in;
  }
  p {
    margin: 0;
  }
  strong {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .muted {
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
  h2 {
    margin: 0 0 var(--space-1);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--color-text-muted);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
  }
  .row > button {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-control);
    cursor: pointer;
  }
  .row > button[aria-pressed='true'] {
    background: var(--color-accent);
    color: var(--color-on-accent);
    font-weight: 600;
  }
  button:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    padding-left: var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    font-size: var(--text-sm);
  }
  .chip-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip button {
    width: 24px;
    height: 24px;
    border: none;
    background: none;
    color: var(--color-text-muted);
    cursor: pointer;
  }
</style>
