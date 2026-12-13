import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { BUILD_COMMIT, LAST_UPDATED, PENDING_CHANGES, versionLine } from './about';

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), 'utf8');

const pkg = JSON.parse(read('package.json')).version as string;
const lock = JSON.parse(read('package-lock.json'));
const tauri = JSON.parse(read('src-tauri/tauri.conf.json')).version as string;
const cargo = /^\[package\][^[]*?^version = "([^"]+)"/m.exec(read('src-tauri/Cargo.toml'))?.[1];
const cargoLock = /name = "photo-mapper"\nversion = "([^"]+)"/.exec(read('src-tauri/Cargo.lock'))?.[1];

describe('version numbering', () => {
  it('is one semantic version in every file that states it', () => {
    expect(pkg).toMatch(/^\d+\.\d+\.\d+$/);
    expect([lock.version, lock.packages[''].version, tauri, cargo, cargoLock]).toEqual([pkg, pkg, pkg, pkg, pkg]);
  });

  it('has an entry in the version history', () => {
    const history = read('docs/versioning.md');
    expect(history).toContain(`| ${pkg} |`);
  });

  it('keeps every change note to one kind and one change line', () => {
    const notes = readdirSync(new URL('../../changes/', import.meta.url)).filter((n) => n !== 'README.md');
    for (const name of notes) {
      expect(name, name).toMatch(/^[a-z0-9][a-z0-9-]*\.md$/);
      const lines = read(`changes/${name}`).trimEnd().split('\n');
      expect(lines, name).toHaveLength(2);
      expect(lines[0], name).toMatch(/^Kind: (minor|patch)$/);
      expect(lines[1], name).toMatch(/^Change: \S.*$/);
    }
  });
});

describe('about text', () => {
  it('records the last commit date at build time', () => {
    expect(LAST_UPDATED).toMatch(/^(\d{4}-\d{2}-\d{2}|Not recorded)$/);
  });

  it('records the commit and the changes since the last release at build time', () => {
    expect(BUILD_COMMIT).toMatch(/^([0-9a-f]{7,12})?$/);
    const notes = readdirSync(new URL('../../changes/', import.meta.url)).filter((n) => n !== 'README.md');
    expect(PENDING_CHANGES).toBe(notes.length);
  });

  it('names the app, version, changes since the release, commit and date', () => {
    expect(versionLine('1.2.3', '2026-12-11', 0, '')).toBe('Photo Mapper 1.2.3, last updated 2026-12-11');
    expect(versionLine(null, 'Not recorded', 0, '')).toBe('Photo Mapper -, last updated Not recorded');
    expect(versionLine('0.8.1', '2026-12-13', 3, 'abc1234')).toBe(
      'Photo Mapper 0.8.1 + 3 changes (abc1234), last updated 2026-12-13',
    );
    expect(versionLine('0.8.1', '2026-12-13', 1, '')).toBe('Photo Mapper 0.8.1 + 1 change, last updated 2026-12-13');
    expect(versionLine('0.8.1', '2026-12-13', 0, 'abc1234')).toBe('Photo Mapper 0.8.1 (abc1234), last updated 2026-12-13');
  });
});
