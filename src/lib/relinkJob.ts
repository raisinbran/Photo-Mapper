import type { RootInfo, Relinked } from './api';

/** Owned by the app so leaving and returning to Settings keeps it. */
export type RelinkView = {
  busy: boolean;
  roots: RootInfo[];
  /** The last outcome, shown under the list. */
  note: { text: string; error: boolean } | null;
  /** Newest list request; an older answer is dropped. */
  seq: number;
};

export const idleRelink = (): RelinkView => ({ busy: false, roots: [], note: null, seq: 0 });

type Calls = {
  list: () => Promise<RootInfo[]>;
  relink: (rootId: number) => Promise<Relinked | null>;
  /** Called after a relink that was committed, so the map and counts reload. */
  changed: () => Promise<void>;
};

/**
 * Every folder-list read goes through here; only the newest request may apply its answer.
 * Returns the error text, or null on success (also when a newer request superseded this one).
 */
async function loadRoots(view: RelinkView, c: Pick<Calls, 'list'>): Promise<string | null> {
  const seq = ++view.seq;
  try {
    const roots = await c.list();
    if (seq === view.seq) view.roots = roots;
    return null;
  } catch (e) {
    return `${e}`;
  }
}

export async function refreshRoots(view: RelinkView, c: Pick<Calls, 'list'>): Promise<void> {
  const failure = await loadRoots(view, c);
  if (failure) view.note = { text: `The folder list could not be loaded: ${failure}`, error: true };
}

export async function relinkRoot(
  view: RelinkView,
  rootId: number,
  c: Calls,
  /** Whether an import, an export or another job forbids starting now. */
  blocked: () => boolean = () => false,
): Promise<void> {
  if (view.busy || blocked()) return;
  view.busy = true;
  view.note = null;
  try {
    const result = await c.relink(rootId);
    if (!result) return;
    view.note = { text: relinkLine(result), error: !result.applied };
    if (!result.applied) return;
    // The relink is committed. Refreshing the list and the map are separate steps: a failure in
    // either is reported without hiding that the relink itself happened.
    const problems: string[] = [];
    const listFailure = await loadRoots(view, c);
    if (listFailure) problems.push(`The folder list could not be refreshed: ${listFailure}`);
    try {
      await c.changed();
    } catch (e) {
      problems.push(`The map could not be reloaded: ${e}`);
    }
    if (problems.length > 0) {
      view.note = { text: `${view.note.text} ${problems.join(' ')}`, error: true };
    }
  } catch (e) {
    view.note = { text: `${e}`, error: true };
  } finally {
    view.busy = false;
  }
}

const photos = (n: number) => `${n} ${n === 1 ? 'photo' : 'photos'}`;

/** The sentence Settings shows after a relink attempt. */
export function relinkLine(r: Relinked): string {
  if (!r.applied) {
    return r.reason ?? 'The folder was not changed.';
  }
  const rest =
    r.absent > 0
      ? ` Not found there, so still missing: ${photos(r.absent)}. Copy them there, then choose this same folder again to recheck.`
      : '';
  const head = r.redirected ? 'Relinked.' : 'Rechecked.';
  return `${head} ${photos(r.matched)} found with identical content.${rest}`;
}

/** One folder's line in the list. */
export function rootLine(r: RootInfo): string {
  const missing = r.missing > 0 ? `, ${r.missing} missing` : '';
  return `${r.path} (${photos(r.photos)}${missing})`;
}
