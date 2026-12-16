import { readFileSync } from 'node:fs';
import { createContext, runInContext } from 'node:vm';
import { describe, expect, it } from 'vitest';

const read = (path: string) => readFileSync(new URL(`../../src-tauri/${path}`, import.meta.url), 'utf8');

/** Runs the startup script in a fresh JavaScript realm, as the top document or as a frame in it. */
function frozenAfterStartup(isTop: boolean): boolean {
  const realm = createContext({});
  runInContext(`globalThis.window = globalThis; window.top = ${isTop ? 'window' : '{}'};`, realm);
  runInContext(read('freeze-main-frame.js'), realm);
  return runInContext('Object.isFrozen(Object.prototype)', realm);
}

describe('prototype freeze', () => {
  it('freezes the top document and leaves a frame such as the Google map alone', () => {
    expect(frozenAfterStartup(true)).toBe(true);
    expect(frozenAfterStartup(false)).toBe(false);
  });

  it('is the app startup script, with the all-frames Tauri setting off', () => {
    expect(JSON.parse(read('tauri.conf.json')).app.security.freezePrototype).toBe(false);
    expect(read('src/lib.rs')).toContain('.initialization_script(include_str!("../freeze-main-frame.js"))');
  });

  it('gives no remote page, such as the Google map, any command', () => {
    expect(JSON.parse(read('capabilities/default.json')).remote).toBeUndefined();
  });
});
