import { describe, expect, it } from 'vitest';
import { idleRelink, refreshRoots, relinkLine, relinkRoot, rootLine } from './relinkJob';

const root = { id: 1, label: 'src', path: '/old', photos: 3, missing: 2 };
const done = { applied: true, matched: 2, absent: 1, different: 0, reason: null };

const calls = (over = {}) => ({
  list: async () => [root],
  relink: async () => done,
  changed: async () => {},
  ...over,
});

describe('relinking a source folder', () => {
  it('lists folders and reloads the app after a relink that applied', async () => {
    const v = idleRelink();
    await refreshRoots(v, calls());
    expect(v.roots).toEqual([root]);
    let reloaded = 0;
    await relinkRoot(v, 1, calls({ changed: async () => void reloaded++ }));
    expect(reloaded).toBe(1);
    expect(v.note).toEqual({
      text: 'Relinked. 2 photos found with identical content. Not found there, so still missing: 1 photo. Copy them there and relink again.',
      error: false,
    });
  });

  it('does not reload when nothing changed, and shows the reason as an error', async () => {
    const v = idleRelink();
    let reloaded = 0;
    const refused = {
      applied: false,
      matched: 1,
      absent: 0,
      different: 1,
      reason: 'Some files there have the same names but different content, so nothing was changed.',
    };
    await relinkRoot(v, 1, calls({ relink: async () => refused, changed: async () => void reloaded++ }));
    expect(reloaded).toBe(0);
    expect(v.note).toEqual({ text: refused.reason, error: true });
  });

  it('keeps everything when the picker is closed and shows a failure', async () => {
    const v = idleRelink();
    await relinkRoot(v, 1, calls({ relink: async () => null }));
    expect(v.note).toBeNull();
    await relinkRoot(v, 1, calls({ relink: () => Promise.reject('The library is busy.') }));
    expect(v.note).toEqual({ text: 'The library is busy.', error: true });
    expect(v.busy).toBe(false);
  });

  it('ignores a second request while one is running', async () => {
    const v = idleRelink();
    let n = 0;
    let release: () => void = () => {};
    const slow = () => new Promise<typeof done>((r) => ((n += 1), (release = () => r(done))));
    const first = relinkRoot(v, 1, calls({ relink: slow }));
    await relinkRoot(v, 1, calls({ relink: slow }));
    expect(n).toBe(1);
    release();
    await first;
  });

  it('words the lines', () => {
    expect(rootLine(root)).toBe('/old (3 photos, 2 missing)');
    expect(rootLine({ ...root, photos: 1, missing: 0 })).toBe('/old (1 photo)');
    expect(relinkLine({ ...done, absent: 0, matched: 1 })).toBe('Relinked. 1 photo found with identical content.');
  });
});
