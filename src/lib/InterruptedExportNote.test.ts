// @vitest-environment happy-dom
import { flushSync } from 'svelte';
import { expect, it } from 'vitest';
import { render } from '../test/dom';
import InterruptedExportNote from './InterruptedExportNote.svelte';

it('shows nothing after an export that ended normally', () => {
  const m = render(InterruptedExportNote, { found: null });
  try {
    expect(m.target.textContent?.trim()).toBe('');
  } finally {
    m.destroy();
  }
});

it('says the last export did not finish until dismissed', () => {
  const m = render(InterruptedExportNote, { found: { folder: '/out', checked: 'done', possibleLeftovers: [] } });
  try {
    const status = m.target.querySelector('[role="status"]');
    expect(status?.textContent).toContain('The last export did not finish.');
    [...m.target.querySelectorAll('button')].find((b) => b.textContent === 'Dismiss')!.click();
    flushSync();
    expect(m.target.textContent?.trim()).toBe('');
  } finally {
    m.destroy();
  }
});

it('counts look-alike files as an alert and names them on request', () => {
  const m = render(InterruptedExportNote, {
    found: { folder: '/out', checked: 'done', possibleLeftovers: ['.pm-export-9-1-0.part'] },
  });
  try {
    const alert = m.target.querySelector('[role="alert"]');
    expect(alert?.textContent).toContain('1 leftover file may hold private photo data.');
    expect(alert?.querySelector('li')).toBeNull();
    const toggle = m.target.querySelector('button')!;
    toggle.click();
    flushSync();
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(alert?.textContent).toContain('to /out, did not finish');
    expect(alert?.querySelector('li')?.textContent).toBe('.pm-export-9-1-0.part');
  } finally {
    m.destroy();
  }
});
