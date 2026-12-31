<script lang="ts">
  import type { Control, DrawingInfo, PhotoGroup, Registration, UnitChoice } from './api';
  import type { CrsApi } from './KnownCrsPicker.svelte';
  import DrawingCard from './DrawingCard.svelte';

  type Props = {
    drawings: DrawingInfo[];
    /** Every project, with the drawings in each. */
    projects: PhotoGroup[];
    onproject: (projectId: number, drawingId: number, member: boolean) => void | Promise<void>;
    /** Ids that could not be loaded onto the map. */
    broken: number[];
    /** Why each broken drawing failed, by id. */
    reasons: Record<number, string>;
    /** Features left off the map because their points were unusable. */
    dropped: number;
    busy: boolean;
    note: { text: string; error: boolean } | null;
    onimport: () => void;
    onvisible: (id: number, on: boolean) => void;
    onopacity: (id: number, value: number) => void;
    onlayer: (id: number, name: string, on: boolean) => void;
    onpreview: (controls: Control[]) => Promise<Registration>;
    onunit: (id: number, unit: UnitChoice, revision: string) => Promise<void>;
    onregister: (id: number, controls: Control[], revision: string) => Promise<Registration>;
    crs: Omit<CrsApi, 'place' | 'fromPhotos'> & {
      fromPhotos: (id: number) => ReturnType<CrsApi['fromPhotos']>;
      place: (id: number, code: string, confirmation: Parameters<CrsApi['place']>[1], revision: string) => ReturnType<CrsApi['place']>;
    };
    /** Ids with a placement write in flight. */
    placing: number[];
    onclear: (id: number) => void | Promise<void>;
    /** Ids of drawings that are drawn on the map now. */
    drawn: number[];
    onzoom: (id: number) => void;
    onremove: (id: number) => void;
  };
  let { drawings, projects, onproject, broken, reasons, dropped, busy, note, onimport, onvisible, onopacity, onlayer, onpreview, onunit, onregister, crs, placing, onclear, drawn, onzoom, onremove }: Props =
    $props();
</script>

<div class="screen">
  <h1>Drawings</h1>
  <p class="intro">
    Show a CAD drawing on the map, under your photos. Add a DWG (AutoCAD 2000 or newer), an ASCII
    DXF or a LandXML file.
  </p>
  <div class="line">
    <button class="button primary" onclick={onimport} disabled={busy}>
      {busy ? 'Adding…' : 'Add a drawing…'}
    </button>
  </div>
  {#if note}
    <p class:problem={note.error} role={note.error ? 'alert' : 'status'}>{note.text}</p>
  {/if}
  {#if dropped > 0}
    <p class="problem" role="status">
      {dropped === 1 ? '1 drawn item has' : `${dropped} drawn items have`} coordinates that cannot be
      placed on the map and {dropped === 1 ? 'is' : 'are'} left off.
    </p>
  {/if}
  {#each drawings as d (d.id)}
    <DrawingCard
      drawing={d}
      {projects}
      onproject={(projectId, member) => onproject(projectId, d.id, member)}
      broken={broken.includes(d.id)}
      reason={reasons[d.id] ?? ''}
      onvisible={(on) => onvisible(d.id, on)}
      onopacity={(v) => onopacity(d.id, v)}
      onlayer={(name, on) => onlayer(d.id, name, on)}
      {onpreview}
      onregister={(controls, revision) => onregister(d.id, controls, revision)}
      crs={{
        ...crs,
        place: (code, c, revision) => crs.place(d.id, code, c, revision),
        fromPhotos: () => crs.fromPhotos(d.id),
      }}
      locked={placing.includes(d.id)}
      onunit={(unit, revision) => onunit(d.id, unit, revision)}
      onclear={() => onclear(d.id)}
      zoomable={drawn.includes(d.id)}
      onzoom={() => onzoom(d.id)}
      onremove={() => onremove(d.id)}
    />
  {:else}
    <p class="intro">No drawings yet.</p>
  {/each}
</div>

<style>
  .screen {
    max-width: 880px;
    padding: var(--space-5) var(--space-6);
    display: flex;
    flex-direction: column;
    gap: var(--space-card-gap);
    overflow-y: auto;
    height: 100%;
  }
  h1 {
    font-size: var(--text-xl);
    font-weight: 600;
    margin: 0 0 var(--space-3);
  }
  .intro {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    max-width: 70ch;
  }
  .line {
    display: flex;
    gap: var(--space-3);
    margin: var(--space-2) 0;
  }
  .problem {
    color: var(--color-danger);
  }
  .button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
  }
  .button.primary {
    background: var(--color-accent);
    color: var(--color-on-accent);
  }
  .button:disabled {
    opacity: 0.6;
  }
</style>
