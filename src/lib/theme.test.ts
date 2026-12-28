import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { resolveTheme } from './theme';

const css = readFileSync(join(__dirname, 'tokens.css'), 'utf8');

function themeTokens(theme: string): Record<string, string> {
  const block = css.match(new RegExp(`\\[data-theme='${theme}'\\]\\s*\\{([^}]*)\\}`))?.[1] ?? '';
  return Object.fromEntries([...block.matchAll(/(--color-[\w-]+):\s*(#[0-9a-f]{6})/g)].map((m) => [m[1], m[2]]));
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

describe('tokens', () => {
  const light = themeTokens('light');
  const dark = themeTokens('dark');

  it('defines the same colour names in both themes', () => {
    expect(Object.keys(light).sort()).toEqual(Object.keys(dark).sort());
    expect(Object.keys(light).length).toBeGreaterThan(10);
  });

  it.each([
    ['light', light],
    ['dark', dark],
  ])('keeps text at WCAG AA on every surface (%s)', (_, t) => {
    const surfaces = ['--color-surface', '--color-surface-sidebar', '--color-surface-raised', '--color-surface-selected', '--color-surface-hover', '--color-page', '--color-card', '--color-card-inset'];
    for (const text of ['--color-text', '--color-text-muted']) {
      for (const s of surfaces) expect(contrast(t[text], t[s]), `${text} on ${s}`).toBeGreaterThanOrEqual(4.5);
    }
    expect(contrast(t['--color-on-accent'], t['--color-accent'])).toBeGreaterThanOrEqual(4.5);
    expect(contrast(t['--color-on-accent'], t['--color-danger'])).toBeGreaterThanOrEqual(4.5);
    // Links and pressed tags sit on these; elsewhere the accent and focus are only lines.
    for (const s of ['--color-surface', '--color-page', '--color-card', '--color-card-inset']) {
      expect(contrast(t['--color-accent-text'], t[s]), `accent text on ${s}`).toBeGreaterThanOrEqual(4.5);
    }
    for (const line of ['--color-accent', '--color-focus']) {
      for (const s of surfaces) expect(contrast(t[line], t[s]), `${line} on ${s}`).toBeGreaterThanOrEqual(3);
    }
  });

  it.each([
    ['light', light],
    ['dark', dark],
  ])('keeps a progress bar and its text readable on a card (%s)', (_, t) => {
    expect(contrast(t['--color-progress-track'], t['--color-card'])).toBeGreaterThanOrEqual(3);
    expect(contrast(t['--color-on-track'], t['--color-progress-track'])).toBeGreaterThanOrEqual(4.5);
  });

  it('keeps drawing lines visible on the dark app background and on light map tiles', () => {
    // Online tiles are light in both themes, so the line colour is the same in both.
    expect(light['--color-drawing']).toBe(dark['--color-drawing']);
    for (const bg of ['#f2efe9', '#ffffff', dark['--color-card-inset'], light['--color-card-inset']]) {
      expect(contrast(light['--color-drawing'], bg), bg).toBeGreaterThanOrEqual(3);
    }
  });

  it('keeps raw colours out of every other source file', () => {
    const files: string[] = [];
    const walk = (dir: string) => {
      for (const name of readdirSync(dir)) {
        const p = join(dir, name);
        if (statSync(p).isDirectory()) walk(p);
        else if (/\.(svelte|css|ts)$/.test(name) && !name.endsWith('.test.ts') && name !== 'tokens.css') files.push(p);
      }
    };
    walk(join(__dirname, '..'));
    for (const f of files) {
      expect(readFileSync(f, 'utf8'), f).not.toMatch(/#[0-9a-fA-F]{3,8}\b(?![\w-])|rgba?\(|hsla?\(/);
    }
  });
});

describe('resolveTheme', () => {
  it('follows the OS only for System', () => {
    expect(resolveTheme('system', true)).toBe('dark');
    expect(resolveTheme('system', false)).toBe('light');
    expect(resolveTheme('light', true)).toBe('light');
  });
});
