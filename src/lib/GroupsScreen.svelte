<script lang="ts">
  import { tick } from 'svelte';
  import type { GroupKind, PhotoGroup } from './api';

  type Props = {
    groups: PhotoGroup[];
    /** False for the synthetic fixture points, which can't be organized. */
    enabled: boolean;
    /** Each call saves one change and reloads the list; a thrown error is shown here. */
    oncreate: (kind: GroupKind, name: string) => Promise<unknown>;
    onrename: (kind: GroupKind, id: number, name: string) => Promise<unknown>;
    ondelete: (kind: GroupKind, id: number) => Promise<unknown>;
  };
  let { groups, enabled, oncreate, onrename, ondelete }: Props = $props();

  const KINDS = [
    { kind: 'project', title: 'Projects', one: 'project', hint: 'For example a site or a job. A photo can be in several projects.' },
    { kind: 'tag', title: 'Tags', one: 'tag', hint: 'For example "damage" or "before". A photo can have several tags.' },
  ] as const;

  let busy = $state(false);
  let note = $state<{ text: string; error: boolean } | null>(null);
  let draft = $state<Record<GroupKind, string>>({ project: '', tag: '' });
  let editing = $state<{ id: number; name: string } | null>(null);
  let deleting = $state<number | null>(null);
  let root = $state<HTMLElement>();

  /** Moves focus after the inline editor or question opens or closes, so keyboard users keep their place. */
  async function focus(selector: string) {
    await tick();
    root?.querySelector<HTMLElement>(selector)?.focus();
  }

  function open(edit: { id: number; name: string } | null, del: number | null) {
    editing = edit;
    deleting = del;
    void focus(edit ? `[data-edit="${edit.id}"]` : `[data-cancel="${del}"]`);
  }

  function close(id: number, back: 'rename' | 'delete') {
    editing = null;
    deleting = null;
    void focus(`[data-${back}="${id}"]`);
  }

  async function run(action: () => Promise<unknown>, done: string) {
    if (busy) return false;
    busy = true;
    note = null;
    try {
      await action();
      note = { text: done, error: false };
      return true;
    } catch (e) {
      note = { text: `${e}`, error: true };
      return false;
    } finally {
      busy = false;
    }
  }

  async function create(kind: GroupKind, one: string) {
    const name = draft[kind];
    if (await run(() => oncreate(kind, name), `Added the ${one} "${name.trim()}".`)) draft[kind] = '';
  }

  async function rename(g: PhotoGroup) {
    if (!editing) return;
    const name = editing.name;
    if (await run(() => onrename(g.kind, g.id, name), `Renamed to "${name.trim()}".`)) close(g.id, 'rename');
  }

  async function remove(g: PhotoGroup) {
    if (await run(() => ondelete(g.kind, g.id), `Deleted "${g.name}". Its photos are still in the library.`)) {
      deleting = null;
      void focus(`[data-new="${g.kind}"]`);
    }
  }

  const count = (n: number) => (n === 1 ? '1 photo' : `${n} photos`);
</script>

<div class="screen" bind:this={root}>
  <h1>Projects and tags</h1>
  <p class="intro">
    Group photos without moving or changing them. Add photos on the Map screen: choose the selected
    photo or every listed photo, then a project or tag. Then filter the list by project or tag. Names
    can be up to 128 characters. Two projects, or two tags, can't have names that differ only in
    capital letters; a project and a tag may share a name.
  </p>
  {#if !enabled}
    <p class="problem" role="status">Import photos first. The sample points can't be put in projects or tagged.</p>
  {/if}
  {#if note}
    <p class:problem={note.error} role={note.error ? 'alert' : 'status'}>{note.text}</p>
  {/if}
  {#each KINDS as k (k.kind)}
    {@const list = groups.filter((g) => g.kind === k.kind)}
    <section class="card" aria-labelledby={`${k.kind}-title`}>
      <h2 id={`${k.kind}-title`}>{k.title}</h2>
      <p class="intro">{k.hint}</p>
      <form
        class="line"
        onsubmit={(e) => {
          e.preventDefault();
          void create(k.kind, k.one);
        }}
      >
        <input data-new={k.kind} aria-label={`New ${k.one} name`} bind:value={draft[k.kind]} disabled={!enabled || busy} />
        <button class="button primary" type="submit" disabled={!enabled || busy || draft[k.kind].trim() === ''}>
          Add {k.one}
        </button>
      </form>
      {#if list.length === 0}
        <p class="intro">No {k.title.toLowerCase()} yet.</p>
      {:else}
        <ul>
          {#each list as g (g.id)}
            <li>
              {#if editing?.id === g.id}
                <form
                  class="line"
                  onsubmit={(e) => {
                    e.preventDefault();
                    void rename(g);
                  }}
                >
                  <input
                    data-edit={g.id}
                    onkeydown={(e) => e.key === 'Escape' && close(g.id, 'rename')}
                    aria-label={`New name for ${g.name}`}
                    bind:value={editing.name}
                    disabled={busy}
                  />
                  <button
                    class="button primary"
                    type="submit"
                    disabled={busy || editing.name.trim() === ''}
                    onkeydown={(e) => e.key === 'Escape' && close(g.id, 'rename')}>Save</button
                  >
                  <button
                    class="button"
                    type="button"
                    onkeydown={(e) => e.key === 'Escape' && close(g.id, 'rename')}
                    onclick={() => close(g.id, 'rename')}>Cancel</button
                  >
                </form>
              {:else if deleting === g.id}
                <div
                  class="line"
                  role="group"
                  aria-labelledby={`delete-${g.id}`}
                >
                  <span class="name" id={`delete-${g.id}`}>Delete "{g.name}"? Its {count(g.photoIds.length)} stay in the library.</span>
                  <button
                    class="button danger"
                    disabled={busy}
                    onkeydown={(e) => e.key === 'Escape' && close(g.id, 'delete')}
                    onclick={() => remove(g)}>Delete</button
                  >
                  <button
                    class="button"
                    data-cancel={g.id}
                    onkeydown={(e) => e.key === 'Escape' && close(g.id, 'delete')}
                    onclick={() => close(g.id, 'delete')}>Cancel</button
                  >
                </div>
              {:else}
                <span class="name">{g.name}</span>
                <span class="muted">{count(g.photoIds.length)}</span>
                <button
                  class="button"
                  data-rename={g.id}
                  aria-label={`Rename ${g.name}`}
                  disabled={!enabled || busy}
                  onclick={() => open({ id: g.id, name: g.name }, null)}>Rename</button
                >
                <button
                  class="button"
                  data-delete={g.id}
                  aria-label={`Delete ${g.name}…`}
                  disabled={!enabled || busy}
                  onclick={() => open(null, g.id)}>Delete…</button
                >
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </section>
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
  h2 {
    font-size: var(--text-lg);
    font-weight: 600;
    margin: 0;
  }
  .intro,
  .muted {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    max-width: 70ch;
  }
  .card {
    background: var(--color-card);
    border-radius: var(--radius);
    padding: var(--space-card-pad);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  li,
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin: 0;
  }
  .name {
    overflow-wrap: anywhere;
    min-width: 0;
  }
  input {
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
    min-width: 0;
    flex: 1 1 16rem;
    max-width: 28rem;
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
  .button.danger {
    color: var(--color-danger);
  }
  .button:disabled {
    opacity: 0.6;
  }
</style>
