# Review lessons

Verified defect mechanisms from this repository's reviews, with the check that
prevents each. Authors and reviewers read the rows that apply to the feature
they touch ([review standard](pr-review-standard.md)). Add a row only when a
genuinely new mechanism is established, and link the original review. This
file records mechanisms, not blame.

| Class | Example | Prevention check |
| --- | --- | --- |
| Deleting what the code did not create | [#172 round 1](https://github.com/raisinbran/Photo-Mapper/pull/172#pullrequestreview-6342258016), [#176 round 2](https://github.com/raisinbran/Photo-Mapper/pull/176#pullrequestreview-6346685987) | Name how the code knows it owns each target before any delete or truncate. Search sibling cleanup paths for the same class. |
| Shared queue or capacity starved by background work | [#166 round 3](https://github.com/raisinbran/Photo-Mapper/pull/166#pullrequestreview-6327163846) | Inspect the real shared queue and every other consumer. A mock that always resolves cannot prove it. |
| Retry or repair that outlives its requester | [#165 round 3](https://github.com/raisinbran/Photo-Mapper/pull/165#pullrequestreview-6326325595) | Check cancel, close, reset and cache clear against every retry path. |
| Wrapped longitude and world copies | [#166 round 3](https://github.com/raisinbran/Photo-Mapper/pull/166#pullrequestreview-6327163846) | Test placement, distance and ranking across visible world copies, not only near the initial view. |
| Failure cached as permanent | [#166 round 3](https://github.com/raisinbran/Photo-Mapper/pull/166#pullrequestreview-6327163846) | Say what invalidates a cached failure when availability changes without a new content revision. |
| Command registered but not admitted | [#176 round 1](https://github.com/raisinbran/Photo-Mapper/pull/176#pullrequestreview-6346425111) | Check the handler, the `COMMANDS` list in `src-tauri/build.rs` and the capability file together. |
| Name classifier broader than the writer | [#176 round 3](https://github.com/raisinbran/Photo-Mapper/pull/176#pullrequestreview-6346976236) | Derive the cleanup matcher from the single function that writes the names, and test near-miss names. |
