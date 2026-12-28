# Browser UI tests

Playwright runs the Svelte frontend in Chromium against the Vite dev server. `tauri-mock.js` replaces
`window.__TAURI_INTERNALS__` before the app starts, so `src/lib/api.ts` gets synthetic answers from
`fixtures.ts` instead of the Rust backend. Every call is recorded, and a command the mock does not
answer fails the test.

    npm ci
    npx playwright install chromium     # once; CI does this too
    npm run e2e

Set `PM_CHROMIUM=/path/to/chrome` to use a Chromium you already have.

## What this cannot cover

- Anything behind a native window: the folder and file pickers (the mock answers the previewed folder),
  save dialogs, and the OS opening a link.
- The real Rust commands, SQLite, file copying and exports on disk. Those stay in `cargo test`.
- macOS WKWebView and Windows WebView2. Chromium differs in layout, fonts, date inputs and WebGL
  details, so the native checks in `docs/` still apply.
- Online tiles and the CSP: the dev server does not enforce `tauri.conf.json`'s policy.
- Performance numbers. Software WebGL in a headless browser says nothing about real frame times.
