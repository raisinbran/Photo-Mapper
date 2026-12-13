import { expect, it, vi } from 'vitest';
import { runRemoval } from './removeJob';

it('reports a removal that went through even when the reload after it fails', async () => {
  const reload = vi.fn(async () => {
    throw 'library lock poisoned';
  });
  const out = await runRemoval([4, 9], { remove: async (ids) => ids.length, reload });
  expect(reload).toHaveBeenCalled();
  expect(out.note).toEqual({ text: 'Removed 2 photos from the library. Their files were not changed.', error: false });
  expect(out.reloadError).toBe('The photos were removed, but the list could not be reloaded: library lock poisoned');
});

it('reports a refused removal as nothing removed and does not reload', async () => {
  const reload = vi.fn(async () => {});
  const out = await runRemoval([4], {
    remove: async () => {
      throw 'Wait for the import, file check, relink or export to finish, then try again.';
    },
    reload,
  });
  expect(reload).not.toHaveBeenCalled();
  expect(out.note.error).toBe(true);
  expect(out.note.text).toContain('Nothing was removed: Wait for the import');
  expect(out.reloadError).toBeNull();
});

it('reports one photo in the singular', async () => {
  const out = await runRemoval([4], { remove: async () => 1, reload: async () => {} });
  expect(out).toEqual({
    note: { text: 'Removed 1 photo from the library. Their files were not changed.', error: false },
    reloadError: null,
  });
});
