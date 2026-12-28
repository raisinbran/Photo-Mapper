<script module lang="ts">
  /** The lists of the Photos page that only it has; projects and tags are filters shared with the map. */
  export type Collection = 'all' | 'flagged' | 'unlocated' | 'missing';
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import type { GroupKind, PhotoGroup } from './api';
  import { tooltip } from './tooltip';

  type Props = {
    groups: PhotoGroup[];
    counts: Record<Collection, number>;
    collection: Collection;
    /** The project or tag shown now, if one. */
    group: PhotoGroup | null;
    oncollection: (c: Collection) => void;
    ongroup: (g: PhotoGroup) => void;
    /** Each call saves one change and reloads the list; a thrown error is shown here. */
    oncreate: (kind: GroupKind, name: string) => Promise<unknown>;
    onrename: (kind: GroupKind, id: number, name: string) => Promise<unknown>;
    ondelete: (kind: GroupKind, id: number) => Promise<unknown>;
  };
  let { groups, counts, collection, group, oncollection, ongroup, oncreate, onrename, ondelete }: Props = $props();

  const COLLECTIONS = [
    { id: 'all', title: 'All photos' },
    { id: 'flagged', title: 'Flagged' },
    { id: 'unlocated', title: 'No location' },
    { id: 'missing', title: 'Original missing' },
  ] as const;
  const KINDS = [
    { kind: 'project', title: 'Projects', one: 'project' },
    { kind: 'tag', title: 'Tags', one: 'tag' },
  ] as const;

  /** The open form or question: a new name, a rename, or a delete. */
  let open = $state<{ kind: GroupKind; id: number | null; action: 'name' | 'delete' } | null>(null);
  let draft = $state('');
  let busy = $state(false);
  let problem = $state<string | null>(null);
  let root = $state<HTMLElement>();

  async function start(kind: GroupKind, id: number | null, action: 'name' | 'delete', name = '') {
    open = { kind, id, action };
    draft = name;
    problem = null;
    await tick();
    root?.querySelector<HTMLElement>('[data-first]')?.focus();
  }

  async function run(change: () => Promise<unknown>) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      await change();
      open = null;
    } catch (e) {
      problem = `${e}`;
    } finally {
      busy = false;
    }
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    const o = open;
    if (!o || draft.trim() === '') return;
    void run(() => (o.id === null ? oncreate(o.kind, draft) : onrename(o.kind, o.id, draft)));
  }

  /** Escape closes only this form or question; the photos stay selected. */
  function escape(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    open = null;
  }
</script>

{#snippet nameForm()}
  <form onsubmit={submit}>
    <input data-first aria-label={open?.id === null ? `New ${open.kind} name` : 'New name'} bind:value={draft} disabled={busy} onkeydown={escape} />
    <button type="submit" disabled={busy || draft.trim() === ''}>{open?.id === null ? 'Add' : 'Save'}</button>
  </form>
{/snippet}

<nav class="collections" aria-label="Photo lists" bind:this={root}>
  {#each COLLECTIONS as c (c.id)}
    <button class="item" aria-current={group === null && collection === c.id ? 'true' : undefined} onclick={() => oncollection(c.id)}>
      <span class="name">{c.title}</span><span class="count">{counts[c.id].toLocaleString('en-US')}</span>
    </button>
  {/each}
  {#each KINDS as k (k.kind)}
    <div class="head">
      <h2>{k.title}</h2>
      <button class="plus" aria-label={`New ${k.one}`} use:tooltip={`New ${k.one}`} onclick={() => start(k.kind, null, 'name')}>+</button>
    </div>
    {#each groups.filter((g) => g.kind === k.kind) as g (g.id)}
      {#if open?.id === g.id && open.action === 'name'}
        {@render nameForm()}
      {:else}
        <button class="item" aria-current={group?.id === g.id ? 'true' : undefined} onclick={() => ongroup(g)}>
          <span class="name">{g.name}</span><span class="count">{g.photoIds.length.toLocaleString('en-US')}</span>
        </button>
        {#if group?.id === g.id}
          {#if open?.id === g.id && open.action === 'delete'}
            <div class="ask" role="group" aria-label={`Delete ${g.name}`}>
              <p>Delete "{g.name}"? Its photos stay in the library.</p>
              <button data-first class="danger" disabled={busy} onkeydown={escape} onclick={() => run(() => ondelete(g.kind, g.id))}>Delete</button>
              <button onkeydown={escape} onclick={() => (open = null)}>Cancel</button>
            </div>
          {:else}
            <div class="tools">
              <button aria-label={`Rename ${g.name}`} onclick={() => start(g.kind, g.id, 'name', g.name)}>Rename</button>
              <button aria-label={`Delete ${g.name}…`} onclick={() => start(g.kind, g.id, 'delete')}>Delete…</button>
            </div>
          {/if}
        {/if}
      {/if}
    {/each}
    {#if open?.kind === k.kind && open.id === null}
      {@render nameForm()}
    {/if}
  {/each}
  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}
  {#if groups.length === 0}
    <p class="hint">Add one with +.</p>
  {/if}
</nav>

<style>
  .collections {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-height: 0;
    overflow-y: auto;
    padding: var(--space-2);
    border-radius: var(--radius);
    background: var(--color-card);
  }
  button {
    border: none;
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    height: var(--control-height);
    padding: 0 var(--space-2);
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .item {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    background: none;
    text-align: left;
  }
  .item:hover {
    background: var(--color-surface-hover);
  }
  .item[aria-current='true'] {
    background: var(--color-surface-selected);
    font-weight: 600;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count,
  .hint {
    color: var(--color-text-muted);
    font-size: var(--text-sm);
    font-weight: 400;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: var(--space-2);
    padding-left: var(--space-2);
  }
  h2 {
    margin: 0;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--color-text-muted);
  }
  .plus {
    width: var(--control-height);
    background: none;
    color: var(--color-accent-text);
    font-size: var(--text-lg);
  }
  form,
  .tools {
    display: flex;
    gap: var(--space-1);
  }
  .tools {
    padding-left: var(--space-2);
  }
  input {
    flex: 1;
    min-width: 0;
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
  }
  .ask {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    padding: 0 var(--space-2);
  }
  p {
    margin: 0;
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }
  .danger,
  .problem {
    color: var(--color-danger);
  }
</style>
