// Runs in the page before the app (Playwright addInitScript). Replaces the Tauri bridge that
// src/lib/api.ts reaches through @tauri-apps/api, so the frontend runs in a plain browser.
// Every call is recorded in window.__pm.calls; a command without an answer here rejects and is
// recorded in window.__pm.unmocked, which each test checks stays empty.
(function (opts) {
  const POINTS = opts.points;
  const calls = [];
  const unmocked = [];
  const callbacks = {};
  let nextCallback = 1;
  let flagged = new Set(POINTS.filter((p) => p.flagged).map((p) => p.id));
  window.__pm = { calls, unmocked };

  // A 1x1 PNG, enough for the thumbnail and preview commands.
  const PNG = Uint8Array.from(
    atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='),
    (c) => c.charCodeAt(0),
  ).buffer;

  const answers = {
    app_info: () => ({ appVersion: '0.0.0-e2e', sqliteVersion: 'mock', schemaVersion: 0, isolatedProfile: true, bench: false, backendReadyMs: 1, interruptedExport: opts.interruptedExport ?? null }),
    list_points: () => {
      const located = POINTS.filter((p) => p.lon !== null).length;
      return {
        source: 'photos',
        points: POINTS.map((p) => ({ ...p, flagged: flagged.has(p.id) })),
        counts: { total: POINTS.length, located, absent: POINTS.length - located, invalid: 0, missing: POINTS.filter((p) => p.missing).length },
      };
    },
    check_files: () => answers.list_points().counts,
    set_flag: ({ id, flagged: on }) => void (on ? flagged.add(id) : flagged.delete(id)),
    report_metrics: () => null,
    online_maps: () => opts.onlineMaps || 'off',
    custom_imagery: () => null,
    map_keys: () => ({ esri: false, maptiler: false }),
    restore_state: () => ({ staged: null, applied: null }),
    list_roots: () => [],
    list_drawings: () => [],
    list_groups: () => [],
    list_print_sets: () => [],
    // The test sets window.__pm.googlePages to the pages a print over Google's map is captured for.
    plan_google_print: ({ request }) => ({
      session: 1,
      pages: window.__pm.googlePages,
      usable: [0, 0, request.frame.map[2], request.frame.map[3]],
    }),
    capture_google_view: () => null,
    thumbnail: () => PNG.slice(0),
    export_preview: ({ ids }) => ({ total: ids.length, conflicts: opts.exportConflicts || [], sharedNames: 0 }),
    export_photos: ({ ids, progress }) => {
      const send = callbacks[progress.id];
      ids.forEach((_, i) => send({ index: i, message: { done: i + 1, total: ids.length } }));
      send({ index: ids.length, end: true });
      return {
        copied: ids.length, replaced: 0, skipped: 0, failed: 0, notStarted: 0, cancelled: false, leftoverTemps: [],
        results: ids.map((id) => ({ id, outcome: 'copied', savedAs: null, tempLeft: null })),
      };
    },
  };

  window.__TAURI_INTERNALS__ = {
    transformCallback(cb) {
      const id = nextCallback++;
      callbacks[id] = cb;
      return id;
    },
    unregisterCallback(id) {
      delete callbacks[id];
    },
    convertFileSrc: (p) => p,
    async invoke(cmd, args) {
      calls.push({ cmd, args: JSON.parse(JSON.stringify(args ?? {}, (k, v) => (k === 'progress' ? undefined : v))) });
      if (opts.failures && opts.failures[cmd]) throw opts.failures[cmd];
      const answer = answers[cmd];
      if (!answer) {
        unmocked.push(cmd);
        throw `e2e mock has no answer for ${cmd}`;
      }
      return answer(args);
    },
  };
})
