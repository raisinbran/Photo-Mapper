<script lang="ts">
  import { onMount } from 'svelte';
  import manual from '../../docs/help.md?raw';
  import { AUTHOR, COPYRIGHT, versionLine } from './about';
  import BugReport, { type BugReportProps } from './BugReport.svelte';
  import { chapters, search, type Block, type Span } from './helpText';

  let props: BugReportProps = $props();

  const ALL = chapters(manual);
  let query = $state('');
  const found = $derived(search(ALL, query));
  const rows = $derived([...found.map((c) => ({ id: c.id, label: c.title })), ...(query.trim() ? [] : [{ id: 'help-about', label: 'About' }])]);
  let active = $state(ALL[0].id);
  let scroller = $state<HTMLElement>();

  const reduceMotion = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
  /** The chapter a click chose; scrolling does not change it until the person scrolls again. */
  let pinned = false;
  $effect(() => {
    const el = scroller;
    if (!el) return;
    const release = () => (pinned = false);
    const events = ['wheel', 'touchstart', 'pointerdown', 'keydown'] as const;
    for (const e of events) el.addEventListener(e, release, { passive: true });
    return () => events.forEach((e) => el.removeEventListener(e, release));
  });
  function go(id: string) {
    active = id;
    pinned = true;
    document.getElementById(id)?.scrollIntoView({ block: 'start', behavior: reduceMotion() ? 'auto' : 'smooth' });
  }
  function spy() {
    if (!scroller || pinned || rows.length === 0) return;
    const line = scroller.getBoundingClientRect().top + 1;
    const { scrollTop, clientHeight, scrollHeight } = scroller;
    let current = rows[0].id;
    for (const r of rows) {
      const top = document.getElementById(r.id)?.getBoundingClientRect().top;
      if (top !== undefined && top <= line) current = r.id;
    }
    active = scrollTop > 0 && scrollHeight - clientHeight - scrollTop <= 1 ? rows[rows.length - 1].id : current;
  }
  // Coming back from a speed test: show its result.
  onMount(() => {
    if (props.bench || props.pictureTiming) go('help-about');
  });
</script>

{#snippet inline(list: Span[])}
  {#each list as s}{#if s.style === 'bold'}<strong>{s.text}</strong>{:else if s.style === 'code'}<code>{s.text}</code>{:else}{s.text}{/if}{/each}
{/snippet}

{#snippet draw(list: Block[])}
  {#each list as b}
    {#if b.kind === 'list'}
      <svelte:element this={b.ordered ? 'ol' : 'ul'}>
        {#each b.items as item}
          <li>{@render inline(item.spans)}{@render draw(item.more)}</li>
        {/each}
      </svelte:element>
    {:else if b.kind === 'heading'}
      <h3>{@render inline(b.spans)}</h3>
    {:else}
      <p>{@render inline(b.spans)}</p>
    {/if}
  {/each}
{/snippet}

<div class="split">
  <div class="column">
    <h1 tabindex="-1">Help</h1>
    <input type="search" aria-label="Search help" placeholder="Search help" bind:value={query} />
    <nav aria-label="Help chapters">
      <ul>
        {#each rows as r (r.id)}
          <li><button type="button" class="row" aria-current={active === r.id ? 'true' : undefined} onclick={() => go(r.id)}>{r.label}</button></li>
        {/each}
      </ul>
    </nav>
  </div>
  <div class="content" bind:this={scroller} onscroll={spy}>
    {#if query.trim()}
      <p class="status" role="status">{found.length === 0 ? 'Nothing matches. Try another word.' : `${found.length} ${found.length === 1 ? 'chapter' : 'chapters'} found.`}</p>
    {/if}
    {#each found as c (c.id)}
      <section class="card" aria-labelledby={c.id}>
        <h2 id={c.id}>{c.title}</h2>
        {@render draw(c.blocks)}
      </section>
    {/each}
    {#if !query.trim()}
      <section class="card" aria-labelledby="help-about">
        <h2 id="help-about">About</h2>
        <p>{versionLine(props.info?.appVersion)}</p>
        <p class="note">{COPYRIGHT}.</p>
        <p class="note">Not for distribution or unauthorized use. Authorized only for its owner, {AUTHOR}.</p>
        <p class="note">Your library stays on this computer. The app does not send your photos or their details.</p>
        <p class="note">Open-source licences are in THIRD_PARTY_NOTICES.md and THIRD_PARTY_LICENSES.txt, installed with the app.</p>
        <BugReport {...props} />
      </section>
    {/if}
  </div>
</div>

<style>
  .split {
    --help-nav-width: clamp(200px, 22vw, 280px);
    display: grid;
    grid-template-columns: var(--help-nav-width) minmax(0, 1fr);
    gap: var(--space-card-gap);
    height: 100%;
    min-height: 0;
    padding: var(--space-card-gap);
    padding-inline-end: 0;
    background: var(--color-page);
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
    min-height: 0;
    padding: var(--space-card-pad) calc(var(--space-card-pad) - var(--space-3));
    background: var(--color-card);
    border-radius: var(--radius);
  }
  h1 {
    margin: 0 var(--space-3) var(--space-2);
    font-size: var(--text-xl);
    font-weight: 600;
  }
  input {
    height: var(--control-height);
    margin: 0 var(--space-3);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
  }
  .column nav {
    min-height: 0;
    overflow-y: auto;
  }
  .column ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row {
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: none;
    color: var(--color-text-muted);
    text-align: start;
  }
  .row:hover {
    background: var(--color-card-inset);
  }
  .row[aria-current='true'] {
    background: var(--color-page);
    color: var(--color-text);
    font-weight: 600;
  }
  .content {
    display: flex;
    flex-direction: column;
    gap: var(--space-card-gap);
    min-width: 0;
    min-height: 0;
    padding-inline-end: var(--space-card-gap);
    overflow-y: auto;
  }
  .card {
    flex: none;
    padding: var(--space-card-pad);
    background: var(--color-card);
    border-radius: var(--radius);
    line-height: 1.6;
    user-select: text;
  }
  .card > :global(p),
  .card > :global(ul),
  .card > :global(ol) {
    max-width: 76ch;
  }
  h2 {
    margin: 0 0 var(--space-3);
    font-size: var(--text-md);
    font-weight: 600;
  }
  h3 {
    margin: var(--space-4) 0 var(--space-2);
    font-size: 1rem;
  }
  p {
    margin: 0 0 var(--space-3);
  }
  li {
    margin-bottom: var(--space-2);
  }
  code {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }
  .note {
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
  .status {
    margin: 0;
    color: var(--color-text-muted);
  }
</style>
