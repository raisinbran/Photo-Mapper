# Usage log

One one-line row per assigned task, as its own new file `YYYY-MM-DD-<short-task-id>.md`, added in that task's PR (no standalone accounting PRs). Never edit an existing row in place; corrections go through a normal PR.

Row format (single line): `date (Pacific) | agent/model/effort per phase | device or surface | task id or PR and category | 5h remaining start-end | week remaining start-end | retries | acceptance (accepted, pending, failed, inconclusive) | incidents`

Use `unavailable (reason)` or `not applicable`; never invent figures. Keep account identifiers, screenshots, session content and private data out of Git. There is no CI check for rows yet.
