<script lang="ts">
  import type { AppInfo } from './api';
  import type { CustomImagery, KeyedService, MapKeys } from './online';
  import type { BackupState } from './backupJob';
  import { restoreLines, type RestoreView } from './restoreJob';
  import { emptyLine, rootLine, type RelinkView } from './relinkJob';
  import type { ThemeSetting } from './theme';
  import { DATE_FORMATS, dateFormats, formatDate, setDateFormat, type DateFormat } from './dates.svelte';

  type Props = {
    theme: ThemeSetting;
    info: AppInfo | null;
    online: boolean;
    /** Maps were turned on before the aerial and satellite maps existed: street map only. */
    streetOnly: boolean;
    onsetonline: (on: boolean) => void;
    /** Why the last change failed, if it did. */
    onlineError: string | null;
    /** The person's own imagery source (host and credit only), if one is saved. */
    custom: CustomImagery | null;
    customError: string | null;
    /** A save or removal is running. */
    customBusy: boolean;
    /** Saves the source after native checks; resolves true when it was accepted. */
    onsavecustom: (template: string, credit: string) => Promise<boolean>;
    onremovecustom: () => void;
    /** Which map services with the person's own key have one saved (never the keys). */
    keys: MapKeys;
    keyError: string | null;
    /** A removed key whose cached tiles could not all be deleted, or null. */
    keyLeftover?: KeyedService | null;
    keyBusy: boolean;
    /** Saves a key; true once saved, so the field can be cleared. */
    onsavekey: (service: KeyedService, key: string) => Promise<boolean>;
    onremovekey: (service: KeyedService) => void;
    /** Deletes tiles a key removal left behind; never removes a key. */
    onclearleftover?: (service: KeyedService) => void;
    /** Deletes cached map tiles; resolves to what was removed. */
    onclearcache: () => Promise<{ files: number; bytes: number; failed?: number }>;
    /** The backup's state, owned by the app so it survives leaving this screen. */
    backup: BackupState;
    onbackup: () => void;
    /** Restore state, owned by the app. */
    restore: RestoreView;
    /** Source folder relink state, owned by the app. */
    relink: RelinkView;
    onrelink: (rootId: number) => void;
    /** False while an import, export or relink is running. */
    canrelink: boolean;
    /** False while a relink runs (a backup or restore picker must not overlap it). */
    canbackup: boolean;
    canchooserestore: boolean;
    onchooserestore: () => void;
    ondiscardrestore: () => void;
    /** One sentence describing what the library holds. */
    contents: string;
  };
  let { theme = $bindable(), info, online, streetOnly, onsetonline, onlineError, custom, customError, customBusy, onsavecustom, onremovecustom, keys, keyError, keyLeftover = null, keyBusy, onsavekey, onremovekey, onclearleftover = () => {}, onclearcache, backup, onbackup, restore, relink, onrelink, canrelink, canbackup, canchooserestore, onchooserestore, ondiscardrestore, contents }: Props =
    $props();

  const EXAMPLE = 'https://tiles.example.com/{z}/{x}/{y}.jpg';
  let template = $state('');
  let creditText = $state('');

  async function saveCustom() {
    // The address may hold a key: it is cleared from this form as soon as it is accepted, and
    // kept only when the save was refused so it can be corrected.
    if (await onsavecustom(template, creditText)) {
      template = '';
      creditText = '';
    }
  }

  /** Typed keys, cleared as soon as one is saved; nothing else in the window keeps them. */
  let keyText = $state<Record<KeyedService, string>>({ esri: '', maptiler: '' });
  const KEYED: { id: KeyedService; name: string; account: string }[] = [
    { id: 'esri', name: 'Esri', account: 'From a free ArcGIS Location Platform account, with Basemaps turned on for the key.' },
    { id: 'maptiler', name: 'MapTiler', account: 'From a free MapTiler Cloud account, for non-commercial use only.' },
  ];
  async function saveKey(id: KeyedService) {
    if (await onsavekey(id, keyText[id])) keyText[id] = '';
  }

  const GROUPS = [
    { id: 'appearance', label: 'Appearance' },
    { id: 'online', label: 'Online map' },
    { id: 'library', label: 'Library' },
  ];
  let active = $state(GROUPS[0].id);
  let scroller = $state<HTMLElement | null>(null);

  const reduceMotion = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;

  /** The group a click chose. While set, scrolling does not change the current group: a short last
   * section clamps the scroll, so the position would otherwise name the last group, not the click. */
  let pinned: string | null = null;
  const release = () => (pinned = null);
  // Only observes the person's own input; the panel is not itself a control.
  $effect(() => {
    const el = scroller;
    if (!el) return;
    const events = ['wheel', 'touchstart', 'pointerdown', 'keydown'] as const;
    for (const e of events) el.addEventListener(e, release, { passive: true });
    return () => events.forEach((e) => el.removeEventListener(e, release));
  });

  function go(id: string) {
    active = id;
    pinned = id;
    document.getElementById(id)?.closest('section')?.scrollIntoView({ block: 'start', behavior: reduceMotion() ? 'auto' : 'smooth' });
  }

  /** The active group is the last one whose top has reached the top of the panel; at the very end, the last one. */
  function spy() {
    if (!scroller || pinned) return;
    const { scrollTop, clientHeight, scrollHeight } = scroller;
    if (scrollTop > 0 && scrollHeight - clientHeight - scrollTop <= 1) {
      active = GROUPS[GROUPS.length - 1].id;
      return;
    }
    const line = scroller.getBoundingClientRect().top + 1;
    let current = GROUPS[0].id;
    for (const g of GROUPS) {
      const top = document.getElementById(g.id)?.closest('section')?.getBoundingClientRect().top;
      if (top !== undefined && top <= line) current = g.id;
    }
    active = current;
  }

  let clearing = $state(false);
  let cleared = $state<string | null>(null);
  async function clearCache() {
    clearing = true;
    cleared = null;
    try {
      const r = await onclearcache();
      const left = r.failed ?? 0;
      cleared =
        (r.files === 0 && left === 0
          ? 'No cached map tiles to delete.'
          : `Deleted ${r.files} cached map tile${r.files === 1 ? '' : 's'} (${(r.bytes / 1048576).toFixed(1)} MiB).` +
            (online ? ' The map in view caches tiles again as it loads them.' : '')) +
        (left > 0
          ? ` ${left} cache file${left === 1 ? '' : 's'} could not be deleted. Try again.`
          : '');
    } catch (e) {
      cleared = `The cache could not be cleared: ${e}`;
    } finally {
      clearing = false;
    }
  }
</script>

<div class="split">
  <nav class="column" aria-label="Settings groups">
    <h1 tabindex="-1">Settings</h1>
    <ul>
      {#each GROUPS as g (g.id)}
        <li>
          <button class="row" aria-current={active === g.id ? 'true' : undefined} onclick={() => go(g.id)}>{g.label}</button>
        </li>
      {/each}
    </ul>
  </nav>
  <div class="content" bind:this={scroller} onscroll={spy}>

  <section class="card" aria-labelledby="appearance">
    <h2 id="appearance">Appearance</h2>
    <label class="field">
      <span>Theme</span>
      <select bind:value={theme}>
        <option value="system">System</option>
        <option value="light">Light</option>
        <option value="dark">Dark</option>
      </select>
    </label>
    {#each [['library', 'Dates on the Map and Photos pages'], ['publish', 'Dates on the Publish page and PDFs']] as const as [place, text] (place)}
      <label class="field">
        <span>{text}</span>
        <select value={dateFormats[place]} onchange={(e) => setDateFormat(place, e.currentTarget.value as DateFormat)}>
          {#each DATE_FORMATS as f (f)}
            <option value={f}>{f === 'Mmm D, YYYY' ? formatDate('2026-12-25', f) : f}</option>
          {/each}
        </select>
      </label>
    {/each}
  </section>

  <section class="card" aria-labelledby="online">
    <h2 id="online">Online map</h2>
    <label class="check">
      <input
        type="checkbox"
        checked={online}
        onchange={(e) => onsetonline(e.currentTarget.checked)}
      />
      Enable online maps
    </label>
    {#if onlineError}
      <p class="note" role="alert">{onlineError}</p>
    {/if}
    <p class="note">
      Map services see your network address and the area you view. Your project information and
      photos are never sent.
    </p>
    {#if streetOnly}
      <p class="note" role="status">
        Only the street map is allowed in this library so far. Allowing the rest also covers Google,
        maps with your own key and your own source.
      </p>
      <button class="button" onclick={() => onsetonline(true)}>Allow aerial photos and satellite</button>
    {/if}
    <details class="note">
      <summary>Map credits and cookies</summary>
      <p>
        USDA, USGS The National Map: Orthoimagery. Map services and data available from U.S.
        Geological Survey, National Geospatial Program.
      </p>
      <p>
        EOxCloudless <span class="mono">https://cloudless.eox.at</span> by EOX IT Services GmbH
        (Contains modified Copernicus Sentinel data 2016 &amp; 2017), licence CC BY 4.0.
      </p>
      <p>
        Map data © OpenStreetMap contributors
        (<span class="mono">https://www.openstreetmap.org/copyright</span>).
      </p>
      <p>Google, Esri and MapTiler show their credits on the map. Google may set its own cookies.</p>
    </details>
    <div class="group">
      <h3 class="sub">Map services with your own key (optional)</h3>
      <p class="note">
        Save a key from your own free account to add these maps to the list. Never add a payment
        method: without one, the maps just stop when the free allowance runs out. Keys are saved on
        this computer as readable text, not in backups.
      </p>
      {#each KEYED as k (k.id)}
        <div class="group">
          <label class="field wide">
            {k.name} key
            <input
              type="password"
              bind:value={keyText[k.id]}
              autocomplete="off"
              spellcheck="false"
              aria-describedby={`key-hint-${k.id}`}
            />
          </label>
          <p class="note" id={`key-hint-${k.id}`}>{k.account}</p>
          <div class="key-row">
            <button class="button" onclick={() => saveKey(k.id)} disabled={keyBusy || keyText[k.id].trim() === ''}>
              {keys[k.id] ? `Replace ${k.name} key` : `Save ${k.name} key`}
            </button>
            {#if keys[k.id]}
              <span class="note" role="status">Saved.</span>
              <button class="button" onclick={() => onremovekey(k.id)} disabled={keyBusy}>Remove key</button>
            {/if}
          </div>
        </div>
      {/each}
      {#if keyError}
        <p class="note" role="alert">{keyError}</p>
      {/if}
      {#if keyLeftover && !keys[keyLeftover]}
        <button class="button" onclick={() => keyLeftover && onclearleftover(keyLeftover)} disabled={keyBusy}>
          Delete the leftover {keyLeftover === 'esri' ? 'Esri' : 'MapTiler'} tiles
        </button>
      {/if}
    </div>
    <div class="group">
      <h3 class="sub">Your own imagery source</h3>
      <p class="note">
        Add a map service your organisation may use. Its address must start with https and look like
        <span class="mono">{EXAMPLE}</span>. It is saved on this computer as readable text, including
        any key in it. The service sees the area you view and your network address.
      </p>
      {#if custom}
        <div class="group">
          <p class="note" role="status">
            Saved: <span class="mono">{custom.host}</span>. Credit: {custom.credit}
          </p>
          <button class="button" onclick={onremovecustom} disabled={customBusy}>Remove your own source</button>
        </div>
      {/if}
      <div class="group">
        <label class="field wide">
          Tile address
          <input type="text" bind:value={template} autocomplete="off" spellcheck="false" />
        </label>
        <label class="field wide">
          Credit line (shown on the map)
          <input type="text" bind:value={creditText} maxlength="200" />
        </label>
        <button class="button" onclick={saveCustom} disabled={customBusy || template.trim() === ''}>
          {custom ? 'Replace your own source' : 'Save your own source'}
        </button>
        {#if customError}
          <p class="note" role="alert">{customError}</p>
        {/if}
      </div>
    </div>
    <div class="group">
      <h3 class="sub">Cached map tiles</h3>
      <button class="button" onclick={clearCache} disabled={clearing}>
        {clearing ? 'Clearing…' : 'Clear cached map tiles'}
      </button>
      {#if cleared}
        <p class="note" role="status">{cleared}</p>
      {/if}
    </div>
  </section>

  <section class="card" aria-labelledby="library">
    <h2 id="library">Library</h2>
    <dl>
      <dt>Contents</dt>
      <dd>{contents}</dd>
      <dt>Profile</dt>
      <dd>{info?.isolatedProfile ? 'Isolated temporary profile' : 'App data folder'}</dd>
      <dt>Schema</dt>
      <dd>Version {info?.schemaVersion ?? '-'} (SQLite {info?.sqliteVersion ?? '-'})</dd>
    </dl>
    <div class="group">
      <h3 class="sub">Back up</h3>
      <p class="note">
        Saves your photo list, locations, flags, projects, drawings and settings to a folder you
        choose. The photos themselves are not included. Keep it private: it shows where your photos
        were taken.
      </p>
      <button class="button" onclick={onbackup} disabled={backup.running || !canbackup}>
        {backup.running ? 'Backing up…' : 'Back up library…'}
      </button>
      {#if backup.note}
        <p class="note" role={backup.note.error ? 'alert' : 'status'}>{backup.note.text}</p>
      {/if}
    </div>
    <div class="group">
      <h3 class="sub">Restore</h3>
      <p class="note">
        Choose a backup made by this app, then quit and reopen the app to load it. Your current library
        is set aside, not deleted.
      </p>
      <button class="button" onclick={onchooserestore} disabled={restore.busy || restore.state.staged !== null || !canchooserestore}>
        Choose a backup…
      </button>
      {#if restore.state.staged}
        <button class="button" onclick={ondiscardrestore} disabled={restore.busy}>Cancel the restore</button>
      {/if}
      {#each restoreLines(restore) as line}
        <p class="note" role="status">{line}</p>
      {/each}
      {#if restore.error}
        <p class="note" role="alert">{restore.error}</p>
      {/if}
    </div>
    <div class="group">
      <h3 class="sub">Source folders</h3>
      <p class="note">
        Moved your original files? Choose their new folder here. The files must be unchanged.
      </p>
      {#each relink.roots as root (root.id)}
        <p class="note">
          {rootLine(root)}
          <button class="button" onclick={() => onrelink(root.id)} disabled={!canrelink}>
            Choose new folder…
          </button>
        </p>
      {:else}
        <p class="note">{emptyLine(relink)}</p>
      {/each}
      {#if relink.listError}
        <p class="note" role="alert">{relink.listError}</p>
      {/if}
      {#if relink.note}
        <p class="note" role={relink.note.error ? 'alert' : 'status'}>{relink.note.text}</p>
      {/if}
    </div>
  </section>

  </div>
</div>

<style>
  .split {
    display: grid;
    grid-template-columns: var(--settings-nav-width) minmax(0, 1fr);
    gap: var(--space-card-gap);
    height: 100%;
    min-height: 0;
    padding: var(--space-card-gap);
    padding-inline-end: 0;
    background: var(--color-page);
    --settings-nav-width: clamp(176px, 20vw, 240px);
  }
  .column {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--color-card);
    border-radius: var(--radius);
    padding: var(--space-card-pad) calc(var(--space-card-pad) - var(--space-3)) var(--space-card-pad);
    gap: var(--space-2);
  }
  .column ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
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
  h1 {
    font-size: var(--text-xl);
    font-weight: 600;
    margin: 0 var(--space-3) var(--space-2);
  }
  h2 {
    font-size: var(--text-md);
    font-weight: 600;
    margin: 0;
  }
  .card {
    background: var(--color-card);
    border-radius: var(--radius);
    padding: var(--space-card-pad);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-3);
  }
  .check {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .key-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  /* A heading or box with its hint, buttons and result: close together, and clearly apart from
     the next group, so a button never seems to belong to what follows it. */
  .group {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    align-self: stretch;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }
  .sub {
    margin: 0;
    font-size: 1rem;
  }
  .card p {
    margin: 0;
  }
  .note {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .card details p {
    margin: var(--space-2) 0 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-weight: 600;
  }
  .wide {
    width: min(100%, 36rem);
  }
  select,
  .button {
    height: var(--control-height);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background-color: var(--color-card-inset);
    font-weight: 400;
  }
  input:not([type='checkbox']) {
    height: var(--control-height);
    width: min(100%, 36rem);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
  }
  select {
    border: 1px solid var(--color-border);
    min-width: 12rem;
  }
  .button:hover:not(:disabled) {
    background: var(--color-surface-hover);
  }
  .button:disabled {
    opacity: 0.6;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--space-2) var(--space-4);
    margin: 0;
  }
  dt {
    color: var(--color-text-muted);
  }
  dd {
    margin: 0;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    word-break: break-all;
  }
</style>
