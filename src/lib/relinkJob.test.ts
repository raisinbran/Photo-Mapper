import { describe, expect, it } from 'vitest';
import { emptyLine, idleRelink, refreshRoots, relinkLine, relinkRoot, rootLine } from './relinkJob';

const root = { id: 1, label: 'src', path: '/old', photos: 3, drawings: 0, missing: 2 };
const done = {
  applied: true,
  redirected: true,
  matched: 2,
  absent: 1,
  different: 0,
  matchedDrawings: 0,
  absentDrawings: 0,
  reason: null,
};

const calls = (over = {}) => ({
  list: async () => [root],
  relink: async () => done,
  changed: async () => {},
  ...over,
});

describe('relinking a source folder', () => {
  it('lists folders and reloads the app after a committed relink', async () => {
    const v = idleRelink();
    await refreshRoots(v, calls());
    expect(v.roots).toEqual([root]);
    let reloaded = 0;
    await relinkRoot(v, 1, calls({ changed: async () => void reloaded++ }));
    expect(reloaded).toBe(1);
    expect(v.note).toEqual({
      text: 'Relinked. 2 photos found with identical content. Not found there, so still missing: 1 photo. Copy them there, then choose this same folder again to recheck.',
      error: false,
    });
  });

  it('does not reload when nothing changed, and shows the reason as an error', async () => {
    const v = idleRelink();
    let reloaded = 0;
    const reason = 'Some files there have the same names but different content, so nothing was changed.';
    const refused = { applied: false, redirected: false, matched: 1, absent: 0, different: 1, matchedDrawings: 0, absentDrawings: 0, reason };
    await relinkRoot(v, 1, calls({ relink: async () => refused, changed: async () => void reloaded++ }));
    expect(reloaded).toBe(0);
    expect(v.note).toEqual({ text: reason, error: true });
  });

  it('keeps everything when the picker is closed and shows a failure', async () => {
    const v = idleRelink();
    await relinkRoot(v, 1, calls({ relink: async () => null }));
    expect(v.note).toBeNull();
    await relinkRoot(v, 1, calls({ relink: () => Promise.reject('The library is busy.') }));
    expect(v.note).toEqual({ text: 'The library is busy.', error: true });
    expect(v.busy).toBe(false);
  });

  it('still reloads the map and still says the relink happened when the list refresh fails', async () => {
    const v = idleRelink();
    let reloaded = 0;
    await relinkRoot(
      v,
      1,
      calls({ list: () => Promise.reject('db busy'), changed: async () => void reloaded++ }),
    );
    expect(reloaded).toBe(1);
    expect(v.note).toEqual({ text: expect.stringContaining('Relinked.'), error: false });
    expect(v.listError).toBe('The folder list could not be loaded: db busy');
  });

  it('says so when only the map reload fails', async () => {
    const v = idleRelink();
    await relinkRoot(v, 1, calls({ changed: () => Promise.reject('no points') }));
    expect(v.note?.text).toContain('Relinked.');
    expect(v.note?.text).toContain('The map could not be reloaded: no points');
    expect(v.roots).toEqual([root]);
  });

  it('does not start while another job blocks it or while one relink runs', async () => {
    const v = idleRelink();
    let started = 0;
    const counting = calls({ relink: async () => (started++, done) });
    await relinkRoot(v, 1, counting, () => true);
    expect(started).toBe(0);
    let release: () => void = () => {};
    const slow = () => new Promise<typeof done>((r) => ((started += 1), (release = () => r(done))));
    const first = relinkRoot(v, 1, calls({ relink: slow }));
    await relinkRoot(v, 1, calls({ relink: slow }));
    expect(started).toBe(1);
    release();
    await first;
  });

  it('ignores an older list read that fails after a relink committed, and keeps the outcome', async () => {
    const v = idleRelink();
    let fail: (e: string) => void = () => {};
    const stale = refreshRoots(v, { list: () => new Promise((_, rej) => (fail = rej)) });
    await relinkRoot(v, 1, calls());
    const outcome = v.note;
    fail('mount went away');
    await stale;
    expect(v.note).toEqual(outcome);
    expect(v.listError).toBeNull();
    expect(v.roots).toEqual([root]);
  });

  it('shows a current refresh failure on its own line without replacing the outcome', async () => {
    const v = idleRelink();
    await relinkRoot(v, 1, calls({ list: () => Promise.reject('db busy') }));
    expect(v.note?.text).toContain('Relinked.');
    expect(v.note?.error).toBe(false);
    expect(v.listError).toContain('db busy');
    await refreshRoots(v, { list: async () => [root] });
    expect(v.listError).toBeNull();
  });

  it('drops an older folder list that arrives after a newer one', async () => {
    const v = idleRelink();
    let late: (r: (typeof root)[]) => void = () => {};
    const older = refreshRoots(v, { list: () => new Promise((r) => (late = r)) });
    const newer = { ...root, photos: 9 };
    await refreshRoots(v, { list: async () => [newer] });
    late([root]);
    await older;
    expect(v.roots).toEqual([newer]);
  });

  it('drops a list requested before a relink when it arrives after the relink refreshed it', async () => {
    const v = idleRelink();
    let late: (r: (typeof root)[]) => void = () => {};
    const stale = refreshRoots(v, { list: () => new Promise((r) => (late = r)) });
    const fresh = { ...root, missing: 0 };
    await relinkRoot(v, 1, calls({ list: async () => [fresh] }));
    late([root]);
    await stale;
    expect(v.roots).toEqual([fresh]);
  });

  it('words the lines', () => {
    expect(rootLine(root)).toBe('/old (3 photos, 2 missing)');
    expect(rootLine({ ...root, photos: 1, missing: 0 })).toBe('/old (1 photo)');
    expect(rootLine({ ...root, photos: 0, drawings: 2, missing: 1 })).toBe('/old (2 drawings, 1 missing)');
    expect(rootLine({ ...root, photos: 1, drawings: 1, missing: 0 })).toBe('/old (1 photo and 1 drawing)');
    // Every photo of the folder was removed from the library.
    expect(rootLine({ ...root, photos: 0, missing: 0 })).toBe('/old (0 photos)');
    expect(relinkLine({ ...done, absent: 0, matched: 1 })).toBe('Relinked. 1 photo found with identical content.');
    expect(relinkLine({ ...done, redirected: false, absent: 0, matched: 2 })).toBe(
      'Rechecked. 2 photos found with identical content.',
    );
  });

  it('names drawings apart from photos in a mixed folder (#155)', () => {
    expect(relinkLine({ ...done, matched: 3, matchedDrawings: 1, absent: 0 })).toBe(
      'Relinked. 2 photos and 1 drawing found with identical content.',
    );
    expect(relinkLine({ ...done, matched: 2, matchedDrawings: 2, absent: 0 })).toBe(
      'Relinked. 2 drawings found with identical content.',
    );
    expect(relinkLine({ ...done, matched: 1, absent: 2, absentDrawings: 1 })).toBe(
      'Relinked. 1 photo found with identical content. Not found there, so still missing: 1 photo and 1 drawing. Copy them there, then choose this same folder again to recheck.',
    );
  });

  it('says the library is empty only after a successful read', async () => {
    const v = idleRelink();
    expect(emptyLine(v)).toBe('Loading source folders…');
    await refreshRoots(v, { list: () => Promise.reject('db busy') });
    expect(emptyLine(v)).toBe('The source folders are not available right now.');
    await refreshRoots(v, { list: async () => [] });
    expect(emptyLine(v)).toBe('No photos have been imported yet.');
    // A later failure must not be reported as an empty library, even after an empty success.
    await refreshRoots(v, { list: () => Promise.reject('db busy') });
    expect(emptyLine(v)).toBe('The source folders are not available right now.');
    await refreshRoots(v, { list: async () => [] });
    expect(emptyLine(v)).toBe('No photos have been imported yet.');
  });
});
