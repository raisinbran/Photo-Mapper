import type { RootInfo, Relinked } from './api';

/** Owned by the app so leaving and returning to Settings keeps it. */
export type RelinkView = {
  busy: boolean;
  roots: RootInfo[];
  /** The last outcome, shown under the list. */
  note: { text: string; error: boolean } | null;
  /** Why the newest folder-list read failed, kept apart from `note` so it never hides an outcome. */
  listError: string | null;
  /** Whether a folder list has ever been read successfully, so empty can mean empty. */
  loaded: boolean;
  /** Newest list request; an older answer is dropped. */
  seq: number;
};

export const idleRelink = (): RelinkView => ({ busy: false, roots: [], note: null, listError: null, loaded: false, seq: 0 });

type Calls = {
  list: () => Promise<RootInfo[]>;
  relink: (rootId: number) => Promise<Relinked | null>;
  /** Called after a relink that was committed, so the map and counts reload. */
  changed: () => Promise<void>;
};

/**
 * Every folder-list read goes through here; only the newest request may apply its answer, and
 * an older request's failure is ignored just like its result. Returns the error text of the
 * newest request, or null (also when a newer request superseded this one).
 */
async function loadRoots(view: RelinkView, c: Pick<Calls, 'list'>): Promise<string | null> {
  const seq = ++view.seq;
  try {
    const roots = await c.list();
    if (seq === view.seq) {
      view.roots = roots;
      view.listError = null;
      view.loaded = true;
    }
    return null;
  } catch (e) {
    if (seq !== view.seq) return null;
    view.listError = `The folder list could not be loaded: ${e}`;
    return `${e}`;
  }
}

/** Never touches `note`: a list failure is shown on its own line. */
export async function refreshRoots(view: RelinkView, c: Pick<Calls, 'list'>): Promise<void> {
  await loadRoots(view, c);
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
    const outcome = relinkLine(result);
    view.note = { text: outcome, error: !result.applied };
    if (!result.applied) return;
    // The relink is committed. Refreshing the list and the map are separate steps, and a failure
    // in either is reported without hiding that the relink itself happened. The outcome text is
    // kept in a local so no refresh can replace it.
    await loadRoots(view, c);
    try {
      await c.changed();
    } catch (e) {
      view.note = { text: `${outcome} The map could not be reloaded: ${e}`, error: true };
    }
  } catch (e) {
    view.note = { text: `${e}`, error: true };
  } finally {
    view.busy = false;
  }
}

const photos = (n: number) => `${n} ${n === 1 ? 'photo' : 'photos'}`;
const drawings = (n: number) => `${n} ${n === 1 ? 'drawing' : 'drawings'}`;

/** A count of files split by kind: "2 photos", "1 drawing" or "2 photos and 1 drawing". */
function files(total: number, drawn: number): string {
  const shot = total - drawn;
  if (drawn === 0) return photos(shot);
  if (shot === 0) return drawings(drawn);
  return `${photos(shot)} and ${drawings(drawn)}`;
}

/** The sentence Settings shows after a relink attempt. */
export function relinkLine(r: Relinked): string {
  if (!r.applied) {
    return r.reason ?? 'The folder was not changed.';
  }
  const rest =
    r.absent > 0
      ? ` Not found there, so still missing: ${files(r.absent, r.absentDrawings)}. Copy them there, then choose this same folder again to recheck.`
      : '';
  const head = r.redirected ? 'Relinked.' : 'Rechecked.';
  return `${head} ${files(r.matched, r.matchedDrawings)} found with identical content.${rest}`;
}

/** One folder's line in the list. */
export function rootLine(r: RootInfo): string {
  const missing = r.missing > 0 ? `, ${r.missing} missing` : '';
  return `${r.path} (${files(r.photos + r.drawings, r.drawings)}${missing})`;
}

/** What to say when the list has no folders: only a successful read means the library is empty. */
export function emptyLine(v: RelinkView): string {
  // A current failure outranks an older successful read: the empty list may be out of date.
  if (v.listError) return 'The source folders are not available right now.';
  return v.loaded && v.roots.length === 0 ? 'No photos have been imported yet.' : 'Loading source folders…';
}
