<script lang="ts">
  import { getVersion as maplibreVersion } from 'maplibre-gl';
  import { AUTHOR, COPYRIGHT, versionLine } from './about';
  import type { AppInfo } from './api';
  import type { CustomImagery, KeyedService, MapKeys } from './online';
  import type { BackupState } from './backupJob';
  import { restoreLines, type RestoreView } from './restoreJob';
  import { emptyLine, rootLine, type RelinkView } from './relinkJob';
  import type { ThemeSetting } from './theme';
  import type { PictureTimingOutcome, Timings } from './pictureBench';
  import { hoverTiming, summarize, type HoverTimes } from './hoverTiming.svelte';
  import { readyText } from './readyText';

  type BenchResult = { frames: number; p50Ms: number; p95Ms: number; maxMs: number };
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
    readyMs: number | null;
    /** When the map shown now was made, in ms from page start. */
    readyStartMs?: number | null;
    bench: BenchResult | null;
    benchRunning: boolean;
    onrunbench: () => void;
    pictureTiming: PictureTimingOutcome | null;
    ontimepictures: () => void;
  };
  let { theme = $bindable(), info, online, streetOnly, onsetonline, onlineError, custom, customError, customBusy, onsavecustom, onremovecustom, keys, keyError, keyLeftover = null, keyBusy, onsavekey, onremovekey, onclearleftover = () => {}, onclearcache, backup, onbackup, restore, relink, onrelink, canrelink, canbackup, canchooserestore, onchooserestore, ondiscardrestore, contents, readyMs, readyStartMs = null, bench, benchRunning, onrunbench, pictureTiming, ontimepictures }: Props =
    $props();

  const EXAMPLE = 'https://tiles.example.com/{z}/{x}/{y}.jpg';
  const FLIPPED = '{-y}';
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
    { id: 'esri', name: 'Esri', account: 'a free ArcGIS Location Platform account (an API key with basemap and static basemap tiles access)' },
    { id: 'maptiler', name: 'MapTiler', account: 'a free MapTiler Cloud account (the Free plan, non-commercial use only)' },
  ];
  async function saveKey(id: KeyedService) {
    if (await onsavekey(id, keyText[id])) keyText[id] = '';
  }

  function probeWebGl() {
    const gl = document.createElement('canvas').getContext('webgl2');
    if (!gl) return { webgl2: false, renderer: 'not available' };
    const ext = gl.getExtension('WEBGL_debug_renderer_info');
    const renderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    return { webgl2: true, renderer: String(renderer) };
  }
  const gl = probeWebGl();

  const GROUPS = [
    { id: 'appearance', label: 'Appearance' },
    { id: 'online', label: 'Online map' },
    { id: 'library', label: 'Library' },
    { id: 'diagnostics', label: 'Diagnostics' },
    { id: 'about', label: 'About' },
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
          ? ` ${left} cache file${left === 1 ? '' : 's'} could not be deleted; close anything that may be using them and delete again.`
          : '');
    } catch (e) {
      cleared = `The cache could not be cleared: ${e}`;
    } finally {
      clearing = false;
    }
  }

  const ms = (v: number) => `${v.toFixed(1)} ms`;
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
  </section>

  <section class="card" aria-labelledby="online">
    <h2 id="online">Online map</h2>
    <label class="check">
      <input
        type="checkbox"
        checked={online}
        onchange={(e) => onsetonline(e.currentTarget.checked)}
      />
      Show an online map under my photos
    </label>
    <p class="note">
      Off by default and set per library. Pick the map in the corner of the map: US aerial photos
      from the U.S. Geological Survey (USGS), a worldwide 2016 satellite map from EOX (about 10 m
      per pixel, so too soft for site detail), Google's satellite or street map, or the
      OpenStreetMap street map. None of these needs an account or key. While on, each map view
      requests the visible tiles from the chosen service's public servers, which can see the map
      area you look at and your network address. No photos or photo details are sent, but the view
      is: Show on map centres the view on a photo, so the service can work out where that photo is. The Google
      maps are Google's own embedded map page shown under your photos: Google sees the map area
      and your network address and may set its own cookies, and is sent the view's centre rounded
      to a grid (within about 20 m at the closest zoom, more when zoomed out), and the map moves in
      whole zoom steps.
      Publishing over an online map is on by default whenever one is shown ("Include the map imagery"
      in the Publish panel): for Google's maps the app captures Google's map from this window, page by
      page, and puts those pictures and Google's credit in the PDF; untick it for pages on white.
      The map stays blank when this is off, and nothing is requested at
      launch or import. The services are best effort and may pause or refuse requests; tiles are
      cached on this computer.
    </p>
    {#if streetOnly}
      <p class="note" role="status">
        This library turned the online map on when it offered only the OpenStreetMap street map, so
        only that map is used. The aerial photos (USGS), satellite map (EOX), Google, the services
        with your own key and any source of your own are not contacted until you allow them.
      </p>
      <button class="button" onclick={() => onsetonline(true)}>Allow aerial photos and satellite</button>
    {/if}
    <p class="note">
      Credits: USDA, USGS The National Map: Orthoimagery. Map services and data available from U.S.
      Geological Survey, National Geospatial Program; EOxCloudless
      <span class="mono">https://cloudless.eox.at</span> by EOX IT Services GmbH (Contains modified
      Copernicus Sentinel data 2016 &amp; 2017), licence CC BY 4.0; map data © OpenStreetMap contributors
      (<span class="mono">https://www.openstreetmap.org/copyright</span>). Google, Esri and MapTiler
      show their own credits on the map while they are shown. Cached tiles stay on
      this computer when the map is turned off but are not shown until it is turned on again.
    </p>
    <h3 class="sub">Map services with your own key (optional)</h3>
    <p class="note">
      Two more imagery services appear in the map picker once you save your own key for them. You
      never need them: every other map works without one. Each needs its own free account, which
      asks for no card. Never turn on pay-as-you-go or add a payment method: without one, the
      service simply stops sending imagery when the free allowance runs out. A key is saved in
      this app's own settings file on this computer, the same way as your own source below (not in
      the library, so backups and exports never carry it), and the window never sees it again
      after it is saved. Removing a key also deletes that service's cached tiles, and says so if any
      could not be deleted. Esri's imagery can be put under a PDF page for your own use.
      MapTiler's can be put under one only if your MapTiler plan includes map printing (Flex or Custom;
      the Free plan does not), on A4 paper.
    </p>
    {#each KEYED as k (k.id)}
      <label class="field">
        {k.name} key ({k.account})
        <input type="password" bind:value={keyText[k.id]} autocomplete="off" spellcheck="false" />
      </label>
      <div class="key-row">
        <button class="button" onclick={() => saveKey(k.id)} disabled={keyBusy || keyText[k.id].trim() === ''}>
          {keys[k.id] ? `Replace ${k.name} key` : `Save ${k.name} key`}
        </button>
        {#if keys[k.id]}
          <span class="note" role="status">Saved.</span>
          <button class="button" onclick={() => onremovekey(k.id)} disabled={keyBusy}>Remove key</button>
        {/if}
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
    <h3 class="sub">Your own imagery source</h3>
    <p class="note">
      Add an imagery service your organisation already has the right to use, as an XYZ tile address
      such as <span class="mono">{EXAMPLE}</span>
      (use <span class="mono">{FLIPPED}</span> for flipped rows). Only https addresses on a
      public host name are accepted (the app also refuses to connect to any private or local
      address the name points to, and ignores system proxy settings for this source), and a credit
      line is required; it is shown on the map. The address is saved in this app's own settings
      file on this computer (not in the library, so backups and exports never carry it), as
      readable text because it may contain a key. Only you can open the file on macOS and Linux;
      on Windows it has the same access as the rest of the app's data folder. This form handles
      the address while you type it, and nothing else in the window sees it after it is saved.
      Online maps must be on for it to be used, and allowing them includes your own source: its
      host sees the map area you view and your network address, like the other services.
    </p>
    {#if custom}
      <p class="note" role="status">
        Saved: <span class="mono">{custom.host}</span>. Credit: {custom.credit}
      </p>
      <button class="button" onclick={onremovecustom} disabled={customBusy}>Remove your own source</button>
    {/if}
    <label class="field">
      Tile address
      <input type="text" bind:value={template} autocomplete="off" spellcheck="false" />
    </label>
    <label class="field">
      Credit line
      <input type="text" bind:value={creditText} maxlength="200" />
    </label>
    <button class="button" onclick={saveCustom} disabled={customBusy || template.trim() === ''}>
      {custom ? 'Replace your own source' : 'Save your own source'}
    </button>
    {#if customError}
      <p class="note" role="alert">{customError}</p>
    {/if}

    <button class="button" onclick={clearCache} disabled={clearing}>
      {clearing ? 'Clearing…' : 'Clear cached map tiles'}
    </button>
    {#if cleared}
      <p class="note" role="status">{cleared}</p>
    {/if}
    {#if onlineError}
      <p class="note" role="alert">{onlineError}</p>
    {/if}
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
    <h3 class="sub">Back up</h3>
    <p class="note">
      Saves a checked copy of the library catalog (photo records, locations, flags and settings) to a
      folder you choose. It never replaces an existing file. It does not include your original photos
      or previews. It does contain every photo's location and your folder paths, so keep it as private
      as the photos. Some removable drives cannot hold it; if so you will be told.
    </p>
    <button class="button" onclick={onbackup} disabled={backup.running || !canbackup}>
      {backup.running ? 'Backing up…' : 'Back up library…'}
    </button>
    {#if backup.note}
      <p class="note" role={backup.note.error ? 'alert' : 'status'}>{backup.note.text}</p>
    {/if}
    <h3 class="sub">Restore</h3>
    <p class="note">
      Choose a backup made by this app. It is checked first. It takes effect the next time the app
      starts, and your current library is moved into a folder named previous-… next to it, not
      deleted. Photo records come back; your original photos are not part of a backup, so photos whose
      folders are not on this computer show as missing until those folders are available.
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
    <h3 class="sub">Source folders</h3>
    <p class="note">
      If your original photos moved (a new drive letter, another computer), choose their new folder
      here. Each photo there must be identical to the one that was imported; if any file has the
      same name but different content, nothing is changed. Photos not found there stay missing.
      Nothing is copied, moved or deleted.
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
  </section>

  {#snippet hovered(label: string, t: HoverTimes | null)}
    {#if t}
      {label}: median {ms(t.p50Ms)}, 95th percentile {ms(t.p95Ms)}, slowest {ms(t.maxMs)}, over
      {t.count} cards.
    {:else}
      {label}: no cards.
    {/if}
  {/snippet}

  {#snippet timed(label: string, t: Timings)}
    {#if t.stops > 0}
      {label}: median {ms(t.p50Ms)}, 95th percentile {ms(t.p95Ms)}, slowest {ms(t.maxMs)}, over
      {t.stops} stops.
    {:else}
      {label}: no stops.
    {/if}
  {/snippet}

  <section class="card" aria-labelledby="diagnostics">
    <h2 id="diagnostics">Diagnostics</h2>
    <dl>
      <dt>Version</dt>
      <dd>{info?.appVersion ?? '-'}, MapLibre {maplibreVersion()}</dd>
      <dt>WebGL2</dt>
      <dd>{gl.webgl2 ? 'Available' : 'Not available'} ({gl.renderer})</dd>
      <dt>Web view</dt>
      <dd class="mono">{navigator.userAgent}</dd>
      <dt>Map usable after</dt>
      <dd>{readyText(readyMs, readyStartMs)}</dd>
      <dt>Pan and zoom test</dt>
      <dd>
        {#if bench}
          {bench.frames} frames: median {ms(bench.p50Ms)}, 95th percentile {ms(bench.p95Ms)},
          slowest {ms(bench.maxMs)}
        {:else}
          Not run
        {/if}
      </dd>
      <dt>Map pictures test</dt>
      <dd>
        {#if !pictureTiming}
          Not run
        {:else if !pictureTiming.ok}
          Stopped with no result. {pictureTiming.reason}
        {:else}
          {@render timed('No new preview requests', pictureTiming.fromMemory)}
          {@render timed('Previews requested during the stop', pictureTiming.loaded)}
          Over {pictureTiming.stops} stops (up to {pictureTiming.mostPictures} pictures):
          {pictureTiming.timedOut} not ready within 3 seconds, {pictureTiming.noPictures} with no
          photo to picture, {pictureTiming.allMissing} where no chosen photo had a preview{#if pictureTiming.withMissing > 0},
            {pictureTiming.withMissing} timed without a picture that has no preview{/if}. Moving (every
          round): {pictureTiming.frames} frames, median {ms(pictureTiming.frameP50Ms)}, 95th percentile
          {ms(pictureTiming.frameP95Ms)}.
        {/if}
      </dd>
      <dt>Hover card test</dt>
      <dd>
        {#if hoverTiming.recording}
          Recording. Point at photos on the Map page, then come back here.
        {/if}
        {#if hoverTiming.recording || hoverTiming.cached.length + hoverTiming.loaded.length + hoverTiming.leftEarly + hoverTiming.noPicture > 0}
          {@render hovered('Picture already in memory', summarize(hoverTiming.cached))}
          {@render hovered('Picture read when the card opened', summarize(hoverTiming.loaded))}
          {hoverTiming.leftEarly} closed before the picture showed, {hoverTiming.noPicture} with no
          picture to time.
        {:else}
          Not run
        {/if}
      </dd>
    </dl>
    <div class="actions">
      <button class="button" onclick={onrunbench} disabled={benchRunning || readyMs === null}>
        {benchRunning ? 'Running…' : 'Run 5-second test'}
      </button>
      <button class="button" onclick={ontimepictures} disabled={benchRunning || readyMs === null}>
        Time pictures here
      </button>
      {#if hoverTiming.recording}
        <button class="button" onclick={() => hoverTiming.stop()}>Stop timing hover cards</button>
      {:else}
        <button class="button" onclick={() => hoverTiming.start()}>Time hover cards</button>
      {/if}
    </div>
  </section>

  <section class="card" aria-labelledby="about">
    <h2 id="about">About</h2>
    <p>{versionLine(info?.appVersion)}</p>
    <p class="note">{COPYRIGHT}.</p>
    <p class="note">
      Not for distribution or unauthorized use. Authorized only for its owner, {AUTHOR}.
    </p>
    <p class="note">
      Your library, photo details and drawings are kept on this computer. The app does not send your
      photos or photo details; it requests map tiles from the chosen online map service when you
      turn on the online map. The Online map card above and Help explain what that shares and its limits.
    </p>
    <p class="note">
      Built with open-source components, including MapLibre, Tauri, Svelte and SQLite. Their
      licences are listed in THIRD_PARTY_NOTICES.md and THIRD_PARTY_LICENSES.txt, installed with the app.
    </p>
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
  .sub {
    margin: var(--space-3) 0 var(--space-2);
    font-size: 1rem;
  }
  .card > p {
    margin: 0;
  }
  .note {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-weight: 600;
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
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  .mono {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    word-break: break-all;
  }
</style>
