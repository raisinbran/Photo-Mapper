# Change notes

Each PR that changes what the app does adds one file here, named after its branch topic or issue,
for example `changes/relink-counts.md`. A new file per PR means two open PRs never edit the same
line, so merging one never forces the others to change their version.

A note has exactly two lines (LF or CRLF line endings, no blank lines):

```
Kind: patch
Change: Relinking a folder that holds both photos and drawings names them separately (#155).
```

- `Kind` is `minor` for a feature, a change in behaviour, a file format or the library schema, and
  `patch` for a fix that adds nothing new.
- `Change` is one sentence for the version history that ends with the issue or PR number in
  brackets, like `(#155).` or `(#143, slice 4).` If there is no issue, open the PR first and use
  its number.

A release PR turns the notes into one history row in [Version numbering](../docs/versioning.md),
bumps the version and deletes the notes. Docs, tests, CI and tool-only PRs add no note.
`src/lib/about.test.ts` checks the format of every note.
