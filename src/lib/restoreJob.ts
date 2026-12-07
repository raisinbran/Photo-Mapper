import type { RestoreState } from './api';

/** Owned by the app so leaving and returning to Settings keeps it. */
export type RestoreView = { busy: boolean; state: RestoreState; error: string | null };

export const idleRestore = (): RestoreView => ({
  busy: false,
  state: { staged: null, applied: null },
  error: null,
});

type Calls = {
  load: () => Promise<RestoreState>;
  stage: () => Promise<{ photos: number; tempLeft: string | null } | null>;
  discard: () => Promise<void>;
};

async function guarded(view: RestoreView, work: () => Promise<void>): Promise<void> {
  if (view.busy) return;
  view.busy = true;
  view.error = null;
  try {
    await work();
  } catch (e) {
    view.error = `${e}`;
  } finally {
    view.busy = false;
  }
}

export const refreshRestore = (view: RestoreView, c: Calls) =>
  guarded(view, async () => {
    view.state = await c.load();
  });

export const chooseRestore = (view: RestoreView, c: Calls) =>
  guarded(view, async () => {
    const staged = await c.stage();
    if (staged) view.state = { ...view.state, staged };
  });

export const discardRestore = (view: RestoreView, c: Calls) =>
  guarded(view, async () => {
    await c.discard();
    view.state = { ...view.state, staged: null };
  });

/** The sentences Settings shows. */
export function restoreLines(v: RestoreView): string[] {
  const lines: string[] = [];
  const { applied, staged } = v.state;
  if (applied) {
    lines.push(
      `Restored a backup with ${applied.photos} ${applied.photos === 1 ? 'photo' : 'photos'} when the app started.` +
        (applied.previous ? ` Your previous library was kept in the folder ${applied.previous} inside the library folder.` : ''),
    );
  }
  if (staged) {
    lines.push(
      `A backup with ${staged.photos} ${staged.photos === 1 ? 'photo' : 'photos'} is ready. Quit and reopen the app to restore it. Your current library will be kept aside, not deleted.` +
        (staged.tempLeft
          ? ` A temporary copy named ${staged.tempLeft} could not be removed from the library folder; it holds the same private data, so delete it.`
          : ''),
    );
  }
  return lines;
}
