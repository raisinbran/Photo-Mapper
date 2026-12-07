import type { ExportReport } from './api';

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** One sentence per outcome that happened. Nothing is ever replaced, and the text says so. */
export function exportLines(r: ExportReport): string[] {
  const lines: string[] = [];
  const total = r.results.length;
  lines.push(
    r.cancelled
      ? `Export cancelled. ${plural(r.copied, 'original')} copied before it stopped.`
      : `Export finished: ${r.copied} of ${plural(total, 'original')} copied.`,
  );
  if (r.skipped) lines.push(`${plural(r.skipped, 'photo')} skipped because a file with that name was already there.`);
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
