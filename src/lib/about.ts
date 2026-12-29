import { DEFAULT_DATE_FORMAT, formatDate } from './dates.svelte';

/** Text for the About card. The version comes from the native side (Cargo.toml). */
export const APP_NAME = 'Photo Mapper';
export const AUTHOR = 'BJC';
export const COPYRIGHT = `© 2026 ${AUTHOR}, all rights reserved; internal use only`;

/** The last commit's date, set at build time by `vite.config.ts`. */
export const LAST_UPDATED: string = __PM_LAST_UPDATED__;

/** The short commit id of the build ('' without Git), set at build time. */
export const BUILD_COMMIT: string = __PM_BUILD_COMMIT__;
/** Change notes merged since the last release, counted at build time. */
export const PENDING_CHANGES: number = __PM_PENDING_CHANGES__;

/** For example "Photo Mapper 0.8.1 + 3 changes (abc1234), last updated 2026-12-13". */
export function versionLine(
  version: string | null | undefined,
  updated = LAST_UPDATED,
  pending = PENDING_CHANGES,
  commit = BUILD_COMMIT,
): string {
  const since = pending > 0 ? ` + ${pending} ${pending === 1 ? 'change' : 'changes'}` : '';
  const id = commit ? ` (${commit})` : '';
  return `${APP_NAME} ${version ?? '-'}${since}${id}, last updated ${formatDate(updated, DEFAULT_DATE_FORMAT)}`;
}
