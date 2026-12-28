import type { ExportReport, InterruptedExport } from './api';

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** One sentence per outcome that happened. A file is replaced only when the person chose that. */
export function exportLines(r: ExportReport): string[] {
  const lines: string[] = [];
  const total = r.results.length;
  lines.push(
    r.cancelled
      ? `Export cancelled. ${plural(r.copied + r.replaced, 'original')} copied before it stopped.`
      : `Export finished: ${r.copied + r.replaced} of ${plural(total, 'original')} copied.`,
  );
  if (r.replaced) lines.push(`Replaced ${plural(r.replaced, 'file')} that already existed in the folder, as you chose.`);
  if (r.skipped) lines.push(`${plural(r.skipped, 'photo')} skipped and the file in the folder left as it was.`);
  const count = (o: string) => r.results.filter((x) => x.outcome === o).length;
  const gone = count('sourceUnavailable');
  const changed = count('sourceChanged');
  const write = count('writeFailed');
  if (gone) lines.push(`${plural(gone, 'original')} could not be read (moved, deleted or no permission).`);
  if (changed) lines.push(`${plural(changed, 'original')} changed since import and was not copied.`);
  if (write) lines.push(`${plural(write, 'file')} could not be written to the folder.`);
  if (r.notStarted) lines.push(`${plural(r.notStarted, 'photo')} not started.`);
  return lines;
}

/**
 * Old temporary-looking files found in the export folder, or null when there are none.
 * A matching name and age do not prove that this app made a file, so the wording only
 * says the names look like leftovers; the app never deletes them.
 */
export function leftoverNotice(r: ExportReport): { text: string; names: string[] } | null {
  const names = r.leftoverTemps ?? [];
  if (!names.length) return null;
  const count = plural(names.length, 'file');
  return {
    text:
      `${count} in this folder ${names.length === 1 ? 'has a name' : 'have names'} like the temporary copies an interrupted export leaves behind. ` +
      'A matching name does not prove this app made the file, so the app has not touched it. ' +
      'If you are sure it is not needed and no export is running, delete it yourself. See export-limits.md in the documentation.',
    names,
  };
}

/**
 * Temporary files this export created and could not remove, by file name. They can hold the same
 * private data as the photos, so this is shown at once, not inside the per-photo details.
 */
export function tempLeftNotice(r: ExportReport): { text: string; names: string[] } | null {
  const names = r.results.flatMap((x) => (x.tempLeft ? [x.tempLeft] : []));
  if (!names.length) return null;
  return {
    text:
      `${plural(names.length, 'temporary file')} from this export could not be removed from the folder. ` +
      `${names.length === 1 ? 'It can hold' : 'They can hold'} the same private data as your photos, so delete ${names.length === 1 ? 'it' : 'them'} yourself.`,
    names,
  };
}

/**
 * An export the app was stopped in the middle of, found at the next start. A copy gets its own name
 * only once it is whole, but nothing records which copies those were, and a file of that name may be
 * a different photo. A matching temporary name does not prove the export made a file, so the app
 * lists those files and never deletes them.
 */
export function interruptedNotice(x: InterruptedExport): { summary: string; text: string; names: string[] } {
  const where = x.folder ? `, to ${x.folder},` : '';
  // Kept short for the side panel; Help ("If an export was stopped") explains why.
  const parts = [
    `The last export${where} did not finish because the app stopped.`,
    'Export again, then check the name conflicts and the skipped and failed photos in the result.',
  ];
  const names = x.possibleLeftovers;
  if (names.length) {
    const one = names.length === 1;
    parts.push(
      `${plural(names.length, 'file')} in that folder ${one ? 'is named' : 'are named'} like unfinished copies. ` +
        `The app has not touched ${one ? 'it' : 'them'}, as a name does not prove the app made a file. ` +
        `${one ? 'It may hold' : 'They may hold'} private photo data: when no export, backup, publish or restore is running, check and delete ${one ? 'it' : 'them'} yourself.`,
    );
  }
  if (x.checked === 'partly') parts.push('Some files in the folder could not be checked, so this list may be incomplete.');
  if (x.checked === 'folderUnavailable') parts.push('The folder could not be opened to check for unfinished copies.');
  if (x.checked === 'markerUnreadable') parts.push('The app could not read which folder it was, so it could not check for unfinished copies.');
  // Shown before the whole text is asked for, so it keeps the panel's controls on screen.
  const summary = names.length
    ? `The last export did not finish. ${plural(names.length, 'leftover file')} may hold private photo data.`
    : x.checked === 'done'
      ? 'The last export did not finish.'
      : 'The last export did not finish. Its folder was not fully checked.';
  return { summary, text: parts.join(' '), names };
}
