import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { LAST_UPDATED, versionLine } from './about';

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

  it('names the app, version and date', () => {
    expect(versionLine('1.2.3', '2026-12-11')).toBe('Photo Mapper 1.2.3, last updated 2026-12-11');
    expect(versionLine(null, 'Not recorded')).toBe('Photo Mapper -, last updated Not recorded');
  });
});
