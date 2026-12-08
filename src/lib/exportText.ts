import type { ExportReport } from './api';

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
