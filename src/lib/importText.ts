import type { ImportReason, ImportReport } from './api';

const REASONS: Record<ImportReason, string> = {
  notAFile: 'Not a file',
  unsupportedType: 'Not a JPEG or PNG file',
  unsupportedName: 'File name cannot be stored',
  tooLarge: 'Larger than 512 MB',
  unreadable: 'Could not be read',
  notAnImage: 'Not a readable JPEG or PNG image',
  imageTooLarge: 'Image is too large to open',
  duplicate: 'Already in the library under another name',
  database: 'Could not be saved to the library',
};

export function reasonText(reason: ImportReason): string {
  return REASONS[reason];
}

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** One sentence per outcome that happened, in the order a reader cares about. */
export function summaryLines(r: ImportReport): string[] {
  const lines: string[] = [];
  const processed = r.added + r.updated + r.unchanged + r.duplicates + r.failed;
  lines.push(
    r.cancelled
      ? `Import cancelled after ${processed} of ${plural(r.selected, 'file')}. Finished files were kept.`
      : `Import finished for ${plural(r.selected, 'selected file')}.`,
  );
  if (r.added) lines.push(`${plural(r.added, 'new photo')} added.`);
  if (r.updated) lines.push(`${plural(r.updated, 'changed photo')} updated.`);
  if (r.unchanged) lines.push(`${plural(r.unchanged, 'photo')} already in the library.`);
  if (r.duplicates) lines.push(`${plural(r.duplicates, 'duplicate')} skipped.`);
  if (r.failed) lines.push(`${plural(r.failed, 'file')} could not be imported.`);
  return lines;
}

export function libraryLine(c: ImportReport['counts']): string {
  const parts = [`${plural(c.total, 'photo')} in the library`, `${c.located} with a location`];
  if (c.missing) parts.push(`${c.missing} with missing originals`);
  return `${parts.join(', ')}.`;
}

/**
 * What the map leaves out or cannot open, or null when nothing needs saying. Photos without a
 * usable location are listed but not drawn; photos whose original is missing are still drawn
 * from the catalogue, so they are noted, not counted as off the map.
 */
export function offMapLine(c: ImportReport['counts']): string | null {
  const parts: string[] = [];
  const unlocated = c.total - c.located;
  if (unlocated) parts.push(`Not on the map: ${plural(unlocated, 'photo')} without a usable location.`);
  if (c.missing)
    parts.push(`${plural(c.missing, 'photo')} ${c.missing === 1 ? 'has' : 'have'} a missing original.`);
  return parts.length ? parts.join(' ') : null;
}
