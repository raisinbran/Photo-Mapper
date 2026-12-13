<script lang="ts">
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
  let which = $state<'selected' | 'listed'>('selected');
  let busy = $state(false);
  let note = $state<{ text: string; error: boolean } | null>(null);
  let pending = $state<{ group: PhotoGroup; ids: number[]; member: boolean } | null>(null);

  // A deleted project or tag falls back to the first one left.
  const target = $derived(groups.find((g) => key(g) === targetKey) ?? groups[0] ?? null);
  const scope = $derived(which === 'selected' && selectedId !== null ? 'selected' : 'listed');
  const memberOf = $derived(selectedId === null ? [] : groups.filter((g) => g.photoIds.includes(selectedId)));

  // The confirmed ids must be the ones the person saw counted: any change to the list cancels.
  $effect(() => {
    void listed;
    pending = null;
  });

  function start(member: boolean) {
    if (!target || busy) return;
    note = null;
    const ids = scope === 'selected' && selectedId !== null ? [selectedId] : [...listed];
    if (ids.length === 0) return;
    if (ids.length > MAX_BATCH) {
      note = {
        text: `That is ${ids.length} photos. Filter the list to ${MAX_BATCH.toLocaleString('en-US')} or fewer and try again.`,
        error: true,
      };
      return;
    }
    if (ids.length === 1) void apply({ group: target, ids, member });
    else pending = { group: target, ids, member };
  }

  async function apply(p: { group: PhotoGroup; ids: number[]; member: boolean }) {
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
    }
  }
</script>

<div class="organize" role="group" aria-label="Projects and tags">
  {#if selectedId !== null}
    <p class="hint">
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
    <p class="confirm">
      {`${pending.member ? 'Add' : 'Remove'} the ${pending.ids.length} listed photos ${pending.member ? 'to' : 'from'} ${label(pending.group)}?`}
    </p>
    <div class="row">
      <button class="primary" onclick={() => pending && apply(pending)}>{pending.member ? 'Add' : 'Remove'}</button>
      <button onclick={() => (pending = null)}>Cancel</button>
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
      <select aria-label="Which photos" bind:value={which}>
        <option value="selected" disabled={selectedId === null}>Selected photo</option>
        <option value="listed">Listed photos ({listed.length})</option>
      </select>
    </div>
    <div class="row">
      <button disabled={busy || (scope === 'listed' && listed.length === 0)} onclick={() => start(true)}>Add</button>
      <button disabled={busy || (scope === 'listed' && listed.length === 0)} onclick={() => start(false)}>Remove</button>
      <button class="link" onclick={onmanage}>Manage…</button>
    </div>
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
  .confirm {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    overflow-wrap: anywhere;
  }
  .confirm {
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
    color: var(--color-accent);
    padding: 0;
    height: auto;
  }
  button:disabled {
    cursor: default;
    opacity: 0.6;
  }
</style>
