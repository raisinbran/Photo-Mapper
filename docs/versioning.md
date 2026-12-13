# Version numbering

Photo Mapper uses [semantic versioning](https://semver.org): `MAJOR.MINOR.PATCH`. The app shows
its version and the date of the commit it was built from in **Settings > About**.

## Rules

- Stay on `0.x` until the V1 acceptance gate passes; V1 is `1.0.0`.
- Every PR that changes what the app does bumps the version in that PR:
  - **Minor** (`0.4.0` to `0.5.0`) for a new feature or a change in behaviour, a file format or the
    library schema.
  - **Patch** (`0.5.0` to `0.5.1`) for a fix that adds nothing new.
- A PR that changes only docs, tests, CI or repository tools does not bump the version.
- The version lives in five places that must agree: `package.json`, both `version` fields at the
  top of `package-lock.json`, `src-tauri/Cargo.toml`, the `photo-mapper` entry in
  `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. `src/lib/about.test.ts` fails if they
  differ or if the version is missing from the history below.
- When two open PRs bump the version, Git can merge identical edits without a conflict, and the
  test checks only that the files agree, not that the number went up. So whenever an app-changing
  PR is updated from `main`, check that its version is still higher than `main`'s, and take the
  next number if it is not.
- The date in the history below is the day the PR merged into `main`, as the merge commit records
  it (`git log -1 --format=%cs` on that commit). It follows the time zone of whoever merged, not
  UTC, and it is the date **Settings > About** shows for a build of that commit. A PR writes the day
  it expects to merge; if it merges on another day, the next PR that adds a history row corrects it.
- The "last updated" date is the date of the commit being built (`git log -1 --format=%cs`, read by
  `vite.config.ts`). A build from a folder without Git history shows "Not recorded".

## History

| Version | Date | Change |
| --- | --- | --- |
| 0.8.1 | 2026-12-13 | Reload the list again after it fails to reload following a removal, with export and removal off until it works; help and limits say what a cached preview holds and how removed photos' numbers behave across a restore (#143). |
| 0.8.0 | 2026-12-13 | Remove photos from the library without touching their files; a removed photo's id is never reused; library schema 11 (#143, slice 4). |
| 0.7.1 | 2026-12-13 | After adding or removing photos from a project or tag, keyboard focus stays where you moved it during a slow change. |
| 0.7.0 | 2026-12-13 | File name search, list sort and a map area filter (#143, slice 3). |
| 0.6.0 | 2026-12-13 | Projects screen; add photos to projects and tags from the photo list; filter by project and tag (#143, slice 2). |
| 0.5.0 | 2026-12-13 | Projects and tags stored in the library, with commands to manage them (no screens yet); library schema 10 (#143, slice 1). |
| 0.4.0 | 2026-12-12 | Choose the units of a DXF drawing that declares none; library schema 9 (#139). |
| 0.3.0 | 2026-12-12 | About section in Settings; these numbering rules written down (#126). |
| 0.2.0 | 2026-12-11 | Print the map view to PDF (#132). Merged later on 0.2.0 without their own bump: print panel fixes (#134), coordinate-system suggestions from photo locations and Florida State Plane (#135), and the worldwide coordinate-system catalog (#136). |
| 0.1.0 | 2026-12-11 | Everything up to and including PR #125 (LandXML import, schema 8, solid DXF fills, the issue handoff publisher). The version was not bumped before this. |
