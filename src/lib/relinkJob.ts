import type { RootInfo, Relinked } from './api';

/** Owned by the app so leaving and returning to Settings keeps it. */
export type RelinkView = {
  busy: boolean;
  roots: RootInfo[];
  /** The last outcome, shown under the list. */
  note: { text: string; error: boolean } | null;
};

export const idleRelink = (): RelinkView => ({ busy: false, roots: [], note: null });

type Calls = {
  list: () => Promise<RootInfo[]>;
  relink: (rootId: number) => Promise<Relinked | null>;
  /** Called after a relink that changed the folder, so the map and counts reload. */
  changed: () => Promise<void>;
};

async function guarded(view: RelinkView, work: () => Promise<void>): Promise<void> {
  if (view.busy) return;
  view.busy = true;
  try {
    await work();
  } catch (e) {
    view.note = { text: `${e}`, error: true };
  } finally {
    view.busy = false;
  }
}

export const refreshRoots = (view: RelinkView, c: Calls) =>
  guarded(view, async () => {
    view.roots = await c.list();
  });

export const relinkRoot = (view: RelinkView, rootId: number, c: Calls) =>
  guarded(view, async () => {
    view.note = null;
    const result = await c.relink(rootId);
    if (!result) return;
    view.note = { text: relinkLine(result), error: !result.applied };
    if (result.applied) {
      view.roots = await c.list();
      await c.changed();
    }
  });

const photos = (n: number) => `${n} ${n === 1 ? 'photo' : 'photos'}`;

/** The sentence Settings shows after a relink attempt. */
export function relinkLine(r: Relinked): string {
  if (!r.applied) {
    return r.reason ?? 'The folder was not changed.';
  }
  const rest =
    r.absent > 0
      ? ` Not found there, so still missing: ${photos(r.absent)}. Copy them there and relink again.`
      : '';
  return `Relinked. ${photos(r.matched)} found with identical content.${rest}`;
}

/** One folder's line in the list. */
export function rootLine(r: RootInfo): string {
  const missing = r.missing > 0 ? `, ${r.missing} missing` : '';
  return `${r.path} (${photos(r.photos)}${missing})`;
}
