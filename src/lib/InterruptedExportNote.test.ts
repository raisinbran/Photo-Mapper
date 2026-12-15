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
  const m = render(InterruptedExportNote, { found: { folder: '/out', removed: 1, left: [] } });
  try {
    const status = m.target.querySelector('[role="status"]');
    expect(status?.textContent).toContain('The last export, to /out, did not finish');
    m.target.querySelector('button')!.click();
    flushSync();
    expect(m.target.textContent?.trim()).toBe('');
  } finally {
    m.destroy();
  }
});

it('lists copies it could not remove as an alert', () => {
  const m = render(InterruptedExportNote, {
    found: { folder: '/out', removed: 0, left: ['.pm-export-9-1-0.part'] },
  });
  try {
    const alert = m.target.querySelector('[role="alert"]');
    expect(alert?.querySelector('li')?.textContent).toBe('.pm-export-9-1-0.part');
  } finally {
    m.destroy();
  }
});
