import { readFileSync, readdirSync } from 'node:fs';
import { basename, join } from 'node:path';
import { describe, expect, it } from 'vitest';

// These two pick items out of a list. Every other checkbox turns something on or off.
const PICKS = ['PointList.svelte', 'PrintAreasPanel.svelte'];

const src = join(__dirname, '..');
const files = [
  join(src, 'App.svelte'),
  ...readdirSync(__dirname)
    .filter((n) => n.endsWith('.svelte'))
    .map((n) => join(__dirname, n)),
];

describe('on/off controls', () => {
  it('draws every on/off checkbox as a switch', () => {
    const plain = files.flatMap((f) =>
      (readFileSync(f, 'utf8').match(/<input\s[^<]*?type="checkbox"[^<]*?\/>/g) ?? []).filter((tag) => !tag.includes('role="switch"')).map(() => basename(f)),
    );
    expect(plain.sort()).toEqual(PICKS);
  });

  it("uses the app's tooltip, never the system's", () => {
    // An iframe's title is its accessible name.
    const titled = files.filter((f) => /<(?!iframe\b)[a-z][^<>]*\stitle=/s.test(readFileSync(f, 'utf8').replace(/=>/g, '')));
    expect(titled).toEqual([]);
  });

  it('loads the shared hover and switch styles', () => {
    expect(readFileSync(join(src, 'main.ts'), 'utf8')).toContain("'./lib/controls.css'");
  });
});
