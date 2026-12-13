# Version numbering

Photo Mapper uses [semantic versioning](https://semver.org): `MAJOR.MINOR.PATCH`. The app shows
its version and the date of the commit it was built from in **Settings > About**.

## Rules

- Stay on `0.x` until the V1 acceptance gate passes; V1 is `1.0.0`.
- A PR that changes what the app does no longer bumps the version. It adds one change note in
  [`changes/`](../changes/README.md) instead: a new file of its own, so two open PRs never touch the
  same line. A PR that changes only docs, tests, CI or repository tools adds no note.
- A release is its own small PR, opened when the owner asks for a new version. Only one release PR
  is open at a time. It:
  - picks the next number from the notes: **minor** (`0.8.0` to `0.9.0`) if any note is `minor`,
    otherwise **patch** (`0.8.0` to `0.8.1`);
  - sets that number in the five places below and adds one history row that sums up the notes, with
    their PR or issue numbers;
  - deletes every note in `changes/` except the README.
- Notes can merge into `main` while a release PR is open, and updating the release branch brings
  them in without a conflict. So after every update from `main`, and again just before it is
  reviewed for merging, the release PR is redone from what is now in its `changes/` folder: pick
  the number again (a new `minor` note turns a patch release into a minor one), rewrite the history
  row from all of the notes, and delete all of them. The folder must hold only the README at the
  head that is reviewed and merged.
- **Settings > About** shows the version of the last release, then how many change notes the build
  has beyond it and the short id of the commit it was built from, then that commit's date, for
  example `Photo Mapper 0.8.1 + 3 changes (abc1234), last updated 2026-12-13`. The count and the
  id are read at build time by `vite.config.ts`; a build from a folder without Git history leaves
  out the id. The notes themselves list what changed.
- The version lives in five places that must agree: `package.json`, both `version` fields at the
  top of `package-lock.json`, `src-tauri/Cargo.toml`, the `photo-mapper` entry in
  `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. `src/lib/about.test.ts` fails if they
  differ, if the version is missing from the history below, or if a change note is malformed.
- The date in the history below is the day the release PR merged into `main`: the committer date
  recorded in the merge commit (`git log -1 --format=%cs` on that commit). That date is in the time
  zone recorded with the commit, not converted to UTC, and it is the date **Settings > About** shows
  for a build of that commit. A release PR writes the day it expects to merge; if it merges on
  another day, the next release corrects it.
- The "last updated" date is the date of the commit being built (`git log -1 --format=%cs`, read by
  `vite.config.ts`). A build from a folder without Git history shows "Not recorded".
- Rows up to 0.8.1 come from the earlier rule, when every app-changing PR bumped the version itself.

## History

| Version | Date | Change |
| --- | --- | --- |
| 0.8.1 | 2026-12-13 | Relinking a folder that holds both photos and drawings counts them separately, so drawings are no longer called photos (#155). |
| 0.8.0 | 2026-12-13 | Remove photos from the library without touching their files; a removed photo's id is never reused; library schema 11 (#143, slice 4). |
| 0.7.1 | 2026-12-13 | After adding or removing photos from a project or tag, keyboard focus stays where you moved it during a slow change. |
| 0.7.0 | 2026-12-13 | File name search, list sort and a map area filter (#143, slice 3). |
| 0.6.0 | 2026-12-13 | Projects screen; add photos to projects and tags from the photo list; filter by project and tag (#143, slice 2). |
| 0.5.0 | 2026-12-13 | Projects and tags stored in the library, with commands to manage them (no screens yet); library schema 10 (#143, slice 1). |
| 0.4.0 | 2026-12-12 | Choose the units of a DXF drawing that declares none; library schema 9 (#139). |
| 0.3.0 | 2026-12-12 | About section in Settings; these numbering rules written down (#126). |
| 0.2.0 | 2026-12-11 | Print the map view to PDF (#132). Merged later on 0.2.0 without their own bump: print panel fixes (#134), coordinate-system suggestions from photo locations and Florida State Plane (#135), and the worldwide coordinate-system catalog (#136). |
| 0.1.0 | 2026-12-11 | Everything up to and including PR #125 (LandXML import, schema 8, solid DXF fills, the issue handoff publisher). The version was not bumped before this. |
