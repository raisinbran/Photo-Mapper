# Version numbering

Photo Mapper uses [semantic versioning](https://semver.org): `MAJOR.MINOR.PATCH`. The app shows
its version and the date of the commit it was built from in **Settings > About**.

## Rules

- Stay on `0.x` until the V1 acceptance gate passes; V1 is `1.0.0`.
- Every PR that changes what the app does bumps the version in that PR:
  - **Minor** (`0.2.0` to `0.3.0`) for a new feature or a change in behaviour, a file format or the
    library schema.
  - **Patch** (`0.3.0` to `0.3.1`) for a fix that adds nothing new.
- A PR that changes only docs, tests, CI or repository tools does not bump the version.
- The version lives in five places that must agree: `package.json`, both `version` fields at the
  top of `package-lock.json`, `src-tauri/Cargo.toml`, the `photo-mapper` entry in
  `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. `src/lib/about.test.ts` fails if they
  differ or if the version is missing from the history below.
- When two open PRs both bump the version, whichever merges second takes the next number when it
  is updated from `main`. The version lines conflict, so this cannot be missed.
- The "last updated" date is the date of the commit being built (`git log -1 --format=%cs`, read by
  `vite.config.ts`). A build from a folder without Git history shows "Not recorded".

## History

| Version | Date | Change |
| --- | --- | --- |
| 0.2.0 | 2026-12-11 | About section in Settings; version numbering starts. |
| 0.1.0 | 2026-12-11 | Everything up to and including PR #123 (LandXML import, schema 8). The version was not bumped before this. |
