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
    // As the app: a setting never saved means every online map is allowed.
    online_maps: () => opts.onlineMaps || 'all',
    // 'coast' stands in for USGS off a shore: see-through everywhere but the zoom 8 world picture, which is blue.
    online_tile: ({ source, z }) => {
      if (opts.tiles !== 'coast') return PNG.slice(0);
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 256;
      const ink = canvas.getContext('2d');
      if (source === 'usgs' && z === 8) {
        ink.fillStyle = '#0000ff';
        ink.fillRect(0, 0, 256, 256);
      }
      return new Promise((done) => canvas.toBlob((blob) => done(blob.arrayBuffer()), 'image/png'));
    },
    custom_imagery: () => null,
    map_keys: () => ({ esri: false, maptiler: false }),
    restore_state: () => ({ staged: null, applied: null }),
    list_roots: () => [],
    list_drawings: () => opts.drawings || [],
    drawing_map_geometry: () => [],
    set_project_drawings: () => 1,
    list_known_crs: () => [],
    list_groups: () => (opts.groups || []).map((g) => ({ drawingIds: [], ...g })),
    list_print_sets: () => opts.printSets || [],
    save_print_set_view: () => null,
    set_print_set_project: ({ id, project }) => void ((opts.printSets || []).find((s) => s.id === id).project = project),
    print_logo: () => null,
    prepare_print: ({ request }) => {
      const [w, h] = request.landscape ? [792, 612] : [612, 792];
      return {
        token: calls.filter((c) => c.cmd === 'prepare_print').length,
        svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}"><rect width="${w}" height="${h}" fill="#fff"/><rect x="36" y="80" width="${w - 72}" height="${h - 150}" fill="#dde6ea" stroke="#333"/><text x="36" y="60" font-size="20">${request.title}</text></svg>`,
        widthPt: w, heightPt: h, summary: { photos: request.photos.length, paths: 0, mapBox: [0, 0, 1, 1], scaleBarM: 100 },
        suggestedName: 'map.pdf', bytes: 2048, pages: 1,
      };
    },
    // The test drives it through window.__pm.making: report() sends progress, finish() answers.
    prepare_publish: ({ request, progress }) =>
      new Promise((resolve) => {
        let index = 0;
        window.__pm.making = {
          report: (message) => callbacks[progress.id]({ index: index++, message }),
          finish: () => {
            const pages = request.areas.length + (request.keyPage ? 1 : 0);
            resolve({ ...answers.prepare_print({ request: { landscape: true, title: request.title, photos: request.photos } }), pages });
          },
        };
      }),
    save_print: () => ({ fileName: 'map.pdf', bytes: 2048, replaced: false, tempLeft: null }),
    // The test sets window.__pm.googlePages to the pages a print over Google's map is captured for.
    plan_google_print: ({ request }) => ({
      session: 1,
      pages: window.__pm.googlePages,
      usable: [0, 0, request.frame.map[2], request.frame.map[3]],
    }),
    // window.__pm.googleShowMs makes each picture slow, so a test can act during a capture.
    show_google_view: () => new Promise((r) => setTimeout(() => r('ready'), window.__pm.googleShowMs || 0)),
    capture_google_view: () => true,
    end_google_print: () => null,
    thumbnail: () =>
      opts.thumbnailDelayMs ? new Promise((r) => setTimeout(() => r(PNG.slice(0)), opts.thumbnailDelayMs)) : PNG.slice(0),
    photo_view: () => PNG.slice(0),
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
