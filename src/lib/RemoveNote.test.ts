// @vitest-environment happy-dom
import { flushSync } from 'svelte';
import { expect, it } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import RemoveNote from './RemoveNote.svelte';

const removed = { text: 'Removed 2 photos from the library. Their files were not changed.', error: false };

/**
 * Mounts the note the way the app does: the retry reloads, and the app clears or replaces the
 * problem from the reload's result. `results` are the reload outcomes in order; a string fails.
 */
function note(problem: string | null, results: (string | null)[] = []) {
  const shown = box<{ text: string; error: boolean } | null>(removed);
  const issue = box(problem);
  let release: () => void = () => {};
  let calls = 0;
  const onretry = async () => {
    calls += 1;
    await new Promise<void>((done) => (release = done));
    const failure = results.shift() ?? null;
    issue.value = failure === null ? null : `The list could still not be reloaded: ${failure}`;
  };
  const m = render(RemoveNote, {
    get note() { return shown.value; },
    get problem() { return issue.value; },
    onretry,
  } as never);
  const retry = () => m.target.querySelector<HTMLButtonElement>('[data-retry]');
  const text = () => m.target.textContent ?? '';
  return { ...m, shown, issue, retry, text, finish: () => release(), calls: () => calls };
}

it('shows only the outcome when the list reloaded', async () => {
  const m = note(null);
  try {
    expect(m.text()).toContain('Removed 2 photos');
    expect(m.retry()).toBeNull();
  } finally {
    m.destroy();
  }
});

it('keeps the outcome and offers a reload when the list could not be reloaded', async () => {
  const m = note('The photos were removed, but the list could not be reloaded: disk busy', [null]);
  try {
    expect(m.text()).toContain('Removed 2 photos');
    expect(m.text()).toContain('the list could not be reloaded: disk busy');
    m.retry()!.focus();
    m.retry()!.click();
    await m.settle();
    expect(m.retry()!.disabled).toBe(true);
    expect(m.retry()!.textContent).toContain('Reloading the list');
    m.retry()!.click();
    await m.settle();
    expect(m.calls()).toBe(1);
    m.finish();
    await m.settle();
    expect(m.retry()).toBeNull();
    expect(m.text()).not.toContain('could not be reloaded');
    // Focus was on the button that went away, so it moves to the outcome, not the page top.
    expect(document.activeElement).toBe(m.target.querySelector('[data-outcome]'));
  } finally {
    m.destroy();
  }
});

it('says so and offers the reload again when the retry also fails', async () => {
  const m = note('The photos were removed, but the list could not be reloaded: disk busy', ['still busy', null]);
  try {
    m.retry()!.focus();
    m.retry()!.click();
    await m.settle();
    m.finish();
    await m.settle();
    expect(m.text()).toContain('The list could still not be reloaded: still busy');
    expect(m.retry()!.disabled).toBe(false);
    // Focus was lost while the button was disabled, so it returns to the button that remains.
    expect(document.activeElement).toBe(m.retry());
    m.retry()!.click();
    await m.settle();
    m.finish();
    await m.settle();
    expect(m.calls()).toBe(2);
    expect(m.retry()).toBeNull();
  } finally {
    m.destroy();
  }
});

it('leaves focus where the person moved it during a slow reload', async () => {
  const m = note('The photos were removed, but the list could not be reloaded: disk busy', [null]);
  const elsewhere = document.createElement('button');
  document.body.append(elsewhere);
  try {
    m.retry()!.click();
    await m.settle();
    elsewhere.focus();
    m.finish();
    await m.settle();
    expect(m.retry()).toBeNull();
    expect(document.activeElement).toBe(elsewhere);
  } finally {
    elsewhere.remove();
    m.destroy();
  }
});

it('moves lost focus to the outcome after a removal that emptied the list', async () => {
  const m = note(null);
  try {
    m.shown.value = null;
    await m.settle();
    (document.activeElement as HTMLElement | null)?.blur();
    m.shown.value = { text: 'Removed 51 photos from the library. Their files were not changed.', error: false };
    await m.settle();
    await m.settle();
    expect(document.activeElement).toBe(m.target.querySelector('[data-outcome]'));
    expect(m.text()).toContain('Removed 51 photos');
  } finally {
    m.destroy();
  }
});

it('leaves focus on a control that the remove panel gave it back to', async () => {
  const m = note(null);
  const opener = document.createElement('button');
  document.body.append(opener);
  try {
    m.shown.value = null;
    await m.settle();
    m.shown.value = { text: 'Removed 1 photo from the library. Their files were not changed.', error: false };
    // The panel puts focus back on its button a tick after the outcome is set.
    await Promise.resolve();
    opener.focus();
    await m.settle();
    await m.settle();
    expect(document.activeElement).toBe(opener);
  } finally {
    opener.remove();
    m.destroy();
  }
});

it('gives the outcome line a live-region role and an accessible name', () => {
  const m = note(null);
  try {
    const line = m.target.querySelector('[data-outcome]')!;
    expect(line.getAttribute('role')).toBe('status');
    expect(line.getAttribute('aria-label')).toBe(removed.text);
    m.shown.value = { text: 'Nothing was removed.', error: true };
    flushSync();
    expect(line.getAttribute('role')).toBe('alert');
    expect(line.getAttribute('aria-label')).toBe('Nothing was removed.');
  } finally {
    m.destroy();
  }
});
