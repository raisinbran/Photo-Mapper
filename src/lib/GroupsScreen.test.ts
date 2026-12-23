// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import GroupsScreen from './GroupsScreen.svelte';
import type { PhotoGroup } from './api';

const groups: PhotoGroup[] = [
  { id: 1, kind: 'project', name: 'Site A', photoIds: [5, 6] },
  { id: 2, kind: 'tag', name: 'Damage', photoIds: [] },
];

function screen(enabled = true) {
  const calls = { oncreate: vi.fn(async () => {}), onrename: vi.fn(async () => {}), ondelete: vi.fn(async () => {}) };
  const m = render(GroupsScreen, { groups, enabled, ...calls } as never);
  const button = (text: string, within: ParentNode = m.target) =>
    [...within.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;
  const type = (label: string, value: string) => {
    const i = m.target.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
    i.value = value;
    i.dispatchEvent(new Event('input', { bubbles: true }));
  };
  return { ...m, ...calls, button, type };
}

it('lists projects and tags with their photo counts', () => {
  const m = screen();
  try {
    expect(m.target.textContent).toContain('Site A');
    expect(m.target.textContent).toContain('2 photos');
    expect(m.target.textContent).toContain('0 photos');
  } finally {
    m.destroy();
  }
});

it('adds a project and shows a refusal from the library', async () => {
  const m = screen();
  try {
    m.type('New project name', '  site b ');
    await m.settle();
    m.button('Add project').click();
    await m.settle();
    expect(m.oncreate).toHaveBeenCalledWith('project', '  site b ');
    expect(m.target.textContent).toContain('Added the project "site b".');
    m.oncreate.mockRejectedValueOnce('A project with that name already exists.');
    m.type('New project name', 'SITE A');
    await m.settle();
    m.button('Add project').click();
    await m.settle();
    expect(m.target.querySelector('[role="alert"]')?.textContent).toContain('already exists');
  } finally {
    m.destroy();
  }
});

it('renames inline and asks before deleting', async () => {
  const m = screen();
  try {
    m.button('Rename').click();
    await m.settle();
    m.type('New name for Site A', 'Site A north');
    await m.settle();
    m.button('Save').click();
    await m.settle();
    expect(m.onrename).toHaveBeenCalledWith('project', 1, 'Site A north');
    m.button('Delete…').click();
    await m.settle();
    expect(m.ondelete).not.toHaveBeenCalled();
    expect(m.target.textContent).toContain('Its 2 photos stay in the library.');
    m.button('Delete').click();
    await m.settle();
    expect(m.ondelete).toHaveBeenCalledWith('project', 1);
  } finally {
    m.destroy();
  }
});

it('names each row action, moves focus into the editor or question, and back on Escape', async () => {
  const m = screen();
  const named = (label: string) => m.target.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
  try {
    expect(named('Rename Site A')).not.toBeNull();
    expect(named('Delete Damage…')).not.toBeNull();
    named('Rename Site A').click();
    await m.settle();
    expect(document.activeElement?.getAttribute('aria-label')).toBe('New name for Site A');
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await m.settle();
    expect(document.activeElement).toBe(named('Rename Site A'));
    named('Rename Site A').click();
    await m.settle();
    m.button('Cancel').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await m.settle();
    expect(document.activeElement).toBe(named('Rename Site A'));
    named('Delete Site A…').click();
    await m.settle();
    expect(document.activeElement?.textContent?.trim()).toBe('Cancel');
    expect(m.target.querySelector('[role="group"][aria-labelledby="delete-1"]')).not.toBeNull();
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await m.settle();
    expect(document.activeElement).toBe(named('Delete Site A…'));
    expect(m.ondelete).not.toHaveBeenCalled();
    named('Delete Site A…').click();
    await m.settle();
    m.button('Delete').click();
    await m.settle();
    expect(m.ondelete).toHaveBeenCalledWith('project', 1);
    expect(document.activeElement?.getAttribute('aria-label')).toBe('New project name');
  } finally {
    m.destroy();
  }
});

it('explains itself in three short steps', async () => {
  const m = screen();
  try {
    const steps = [...m.target.querySelectorAll('ol li')].map((l) => l.textContent!.trim().split(/\s+/).length);
    expect(steps).toHaveLength(3);
    for (const n of steps) expect(n).toBeLessThanOrEqual(20);
    for (const p of m.target.querySelectorAll('p')) expect(p.textContent!.trim().split(/\s+/).length, p.textContent!).toBeLessThanOrEqual(45);
  } finally {
    m.destroy();
  }
});

it('offers no changes for the sample points', () => {
  const m = screen(false);
  try {
    expect(m.target.textContent).toContain('Import photos first');
    expect(m.button('Rename').disabled).toBe(true);
  } finally {
    m.destroy();
  }
});
