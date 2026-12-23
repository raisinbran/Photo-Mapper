<script lang="ts">
  import { tick } from 'svelte';
  import type { GroupKind, PhotoGroup } from './api';

  /** The most photos one change may touch; the library refuses more. */
  const MAX_BATCH = 10_000;

  type Props = {
    groups: PhotoGroup[];
    /** Ids of the photos listed now, in list order. */
    listed: readonly number[];
    selectedId: number | null;
    /** Saves one change and reloads; resolves to how many photos it changed. */
    onapply: (kind: GroupKind, id: number, photoIds: number[], member: boolean) => Promise<number>;
    onmanage: () => void;
  };
  let { groups, listed, selectedId, onapply, onmanage }: Props = $props();

  const key = (g: PhotoGroup) => `${g.kind}:${g.id}`;
  const label = (g: PhotoGroup) => `${g.kind} "${g.name}"`;
  const photos = (n: number) => (n === 1 ? '1 photo' : `${n} photos`);

  let targetKey = $state('');
  // Chosen by the person and never switched for them: a lost selection disables the buttons
  // rather than widening the change to the whole list.
  let which = $state<'selected' | 'listed'>('selected');
  let busy = $state(false);
  let note = $state<{ text: string; error: boolean } | null>(null);
  let pending = $state<{ group: PhotoGroup; ids: number[]; member: boolean } | null>(null);
  let root: HTMLElement | undefined;

  // A deleted project or tag falls back to the first one left.
  const target = $derived(groups.find((g) => key(g) === targetKey) ?? groups[0] ?? null);
  // The selected photo counts only while it is one of the listed photos.
  const selectedListed = $derived(selectedId !== null && listed.includes(selectedId) ? selectedId : null);
  const ids = $derived(which === 'selected' ? (selectedListed === null ? [] : [selectedListed]) : listed);
  const memberOf = $derived(selectedId === null ? [] : groups.filter((g) => g.photoIds.includes(selectedId)));

  // The confirmed ids must be the ones the person saw counted: any change to the list cancels.
  // If the question had focus, focus moves to the photo choice rather than being lost.
  $effect(() => {
    void listed;
    const owned = root?.querySelector('.confirm')?.contains(document.activeElement) ?? false;
    pending = null;
    if (owned) void focus('[aria-label="Which photos"]');
  });

  /** Focuses the control, or the photo choice when that control is disabled now. */
  async function focus(selector: string) {
    await tick();
    const el = root?.querySelector<HTMLButtonElement>(selector);
    (el && !el.disabled ? el : root?.querySelector<HTMLElement>('[aria-label="Which photos"]'))?.focus();
  }

  function start(member: boolean) {
    if (!target || busy || ids.length === 0) return;
    note = null;
    if (ids.length > MAX_BATCH) {
      note = {
        text: `That is ${ids.length} photos. Filter the list to ${MAX_BATCH.toLocaleString('en-US')} or fewer and try again.`,
        error: true,
      };
      return;
    }
    const p = { group: target, ids: [...ids], member };
    if (which === 'selected') {
      void apply(p, member);
      return;
    }
    pending = p;
    void focus(member ? '[data-confirm]' : '[data-cancel]');
  }

  function cancel() {
    const member = pending?.member ?? true;
    pending = null;
    void focus(member ? '[data-add]' : '[data-remove]');
  }

  async function apply(p: { group: PhotoGroup; ids: number[]; member: boolean }, member = p.member) {
    pending = null;
    busy = true;
    try {
      const changed = await onapply(p.group.kind, p.group.id, p.ids, p.member);
      const rest = p.ids.length - changed;
      const was = rest === 1 ? 'was' : 'were';
      note = {
        text: p.member
          ? `Added ${photos(changed)} to ${label(p.group)}.${rest > 0 ? ` ${photos(rest)} ${was} already in it.` : ''}`
          : `Removed ${photos(changed)} from ${label(p.group)}.${rest > 0 ? ` ${photos(rest)} ${was} not in it.` : ''}`,
        error: false,
      };
    } catch (e) {
      note = { text: `Nothing was changed: ${e}`, error: true };
    } finally {
      busy = false;
      void restore(member ? '[data-add]' : '[data-remove]');
    }
  }

  /**
   * After a change, puts focus back on its action only if focus was lost (the button was disabled or
   * the question removed) or still sits on that action. A person who moved to any other control
   * during a slow write, inside the bar or out of it, keeps their place. Checked after the update
   * renders, so nothing queued earlier overrides where focus is by then.
   */
  async function restore(selector: string) {
    await tick();
    const now = document.activeElement;
    const action = root?.querySelector(selector);
    if (!now || now === document.body || now === action) void focus(selector);
  }
</script>

<div class="organize" role="group" aria-label="Projects and tags" bind:this={root}>
  {#if selectedId !== null}
    <p class="hint summary">
      {#if memberOf.length === 0}
        This photo is in no project and has no tags.
      {:else}
        {@const projects = memberOf.filter((g) => g.kind === 'project').map((g) => g.name)}
        {@const tags = memberOf.filter((g) => g.kind === 'tag').map((g) => g.name)}
        {#if projects.length > 0}Projects: {projects.join(', ')}.{/if}
        {#if tags.length > 0}Tags: {tags.join(', ')}.{/if}
      {/if}
    </p>
  {/if}
  {#if groups.length === 0}
    <p class="hint">
      Make a project or tag to group photos.
      <button class="link" onclick={onmanage}>Projects and tags…</button>
    </p>
  {:else if pending}
    <div
      class="confirm"
      role="group"
      aria-labelledby="organize-question"
    >
      <p id="organize-question" role="status">
        {`${pending.member ? 'Add' : 'Remove'} the ${pending.ids.length} listed ${pending.ids.length === 1 ? 'photo' : 'photos'} ${pending.member ? 'to' : 'from'} ${label(pending.group)}?`}
      </p>
      <div class="row">
        <button class="primary" data-confirm onkeydown={(e) => e.key === 'Escape' && cancel()} onclick={() => pending && apply(pending)}>
          {pending.member ? 'Add' : 'Remove'}
        </button>
        <button data-cancel onkeydown={(e) => e.key === 'Escape' && cancel()} onclick={cancel}>Cancel</button>
      </div>
    </div>
  {:else}
    <div class="row">
      <select aria-label="Project or tag" value={target ? key(target) : ''} onchange={(e) => (targetKey = e.currentTarget.value)}>
        {#each [{ kind: 'project', title: 'Projects' }, { kind: 'tag', title: 'Tags' }] as k (k.kind)}
          {@const list = groups.filter((g) => g.kind === k.kind)}
          {#if list.length > 0}
            <optgroup label={k.title}>
              {#each list as g (g.id)}
                <option value={key(g)}>{g.name}</option>
              {/each}
            </optgroup>
          {/if}
        {/each}
      </select>
      <select
        aria-label="Which photos"
        value={which}
        onchange={(e) => (which = e.currentTarget.value === 'listed' ? 'listed' : 'selected')}
      >
        <option value="selected">Selected photo</option>
        <option value="listed">Listed photos ({listed.length})</option>
      </select>
    </div>
    <div class="row">
      <button data-add disabled={busy || ids.length === 0} onclick={() => start(true)}>Add</button>
      <button data-remove disabled={busy || ids.length === 0} onclick={() => start(false)}>Remove</button>
      <button class="link" onclick={onmanage}>Manage…</button>
    </div>
    {#if which === 'selected' && selectedListed === null}
      <p class="hint">Select a photo in the list to add or remove it.</p>
    {/if}
  {/if}
  {#if note}
    <p class="hint" class:problem={note.error} role={note.error ? 'alert' : 'status'}>{note.text}</p>
  {/if}
</div>

<style>
  .organize {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .hint,
  .confirm p {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    overflow-wrap: anywhere;
  }
  /* Many or long names scroll here instead of pushing the photo list out of the card. */
  .summary {
    max-height: 3.2em;
    overflow-y: auto;
  }
  .confirm {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .confirm p {
    color: var(--color-text);
  }
  .problem {
    color: var(--color-danger);
  }
  select,
  button {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
    max-width: 100%;
    min-width: 0;
  }
  button {
    cursor: pointer;
  }
  button.primary {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-on-accent);
  }
  button.link {
    border: none;
    background: none;
    color: var(--color-accent-strong);
    padding: 0;
    height: auto;
  }
  button:disabled {
    cursor: default;
    opacity: 0.6;
  }
</style>
