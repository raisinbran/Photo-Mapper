/** Text for the About card. The version comes from the native side (Cargo.toml). */
export const APP_NAME = 'Photo Mapper';
export const AUTHOR = 'BJC';
export const COPYRIGHT = `© 2026 ${AUTHOR}, all rights reserved; internal use only`;

/** The last commit's date, set at build time by `vite.config.ts`. */
export const LAST_UPDATED: string = __PM_LAST_UPDATED__;

export function versionLine(version: string | null | undefined, updated = LAST_UPDATED): string {
  return `${APP_NAME} ${version ?? '-'}, last updated ${updated}`;
}
