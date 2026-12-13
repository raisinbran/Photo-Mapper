import { defineConfig } from 'vitest/config';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { execFileSync } from 'node:child_process';

/** The date of the commit being built, shown in Settings > About. */
function lastUpdated(): string {
  try {
    const date = execFileSync('git', ['log', '-1', '--format=%cs'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
    return /^\d{4}-\d{2}-\d{2}$/.test(date) ? date : 'Not recorded';
  } catch {
    return 'Not recorded';
  }
}

// Tauri serves the built files from its own protocol; the dev server is only for `tauri dev`.
export default defineConfig({
  plugins: [svelte()],
  define: { __PM_LAST_UPDATED__: JSON.stringify(lastUpdated()) },
  clearScreen: false,
  server: { port: 5173, strictPort: true, host: '127.0.0.1' },
  build: { target: ['safari15', 'chrome110'], sourcemap: false, chunkSizeWarningLimit: 1500 },
  // Svelte's browser build is needed to mount components; plain Node tests are unaffected.
  resolve: process.env.VITEST ? { conditions: ['browser'] } : undefined,
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
});
