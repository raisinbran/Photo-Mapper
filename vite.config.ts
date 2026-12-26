import { defineConfig } from 'vitest/config';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { execFileSync } from 'node:child_process';
import { readdirSync } from 'node:fs';

/** The date of the commit being built, shown in Settings > About. */
function lastUpdated(): string {
  try {
    const date = execFileSync('git', ['log', '-1', '--format=%cs'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
    return /^\d{4}-\d{2}-\d{2}$/.test(date) ? date : 'Not recorded';
  } catch {
    return 'Not recorded';
  }
}

/** The short id of the commit being built, or '' when Git is not available. */
function buildCommit(): string {
  try {
    const id = execFileSync('git', ['rev-parse', '--short=7', 'HEAD'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
    return /^[0-9a-f]{7,12}$/.test(id) ? id : '';
  } catch {
    return '';
  }
}

/**
 * How many change notes in `changes/` are waiting for the next release. The folder always holds
 * its README, so a build that cannot read it fails rather than claiming zero changes.
 */
function pendingChanges(): number {
  return readdirSync('changes').filter((n) => n.endsWith('.md') && n !== 'README.md').length;
}

// Tauri serves the built files from its own protocol; the dev server is only for `tauri dev`.
export default defineConfig({
  plugins: [svelte()],
  define: {
    __PM_LAST_UPDATED__: JSON.stringify(lastUpdated()),
    __PM_BUILD_COMMIT__: JSON.stringify(buildCommit()),
    __PM_PENDING_CHANGES__: JSON.stringify(pendingChanges()),
  },
  clearScreen: false,
  server: { port: 5173, strictPort: true, host: '127.0.0.1' },
  build: { target: ['safari15', 'chrome110'], sourcemap: false, chunkSizeWarningLimit: 1500, rollupOptions: { input: ['index.html', 'google-view.html'] } },
  // Svelte's browser build is needed to mount components; plain Node tests are unaffected.
  resolve: process.env.VITEST ? { conditions: ['browser'] } : undefined,
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
});
