# Agent incidents

One new file per identifiable self-induced agent failure, named `YYYY-MM-DD-<short-slug>.md`. Minor tool errors from one task (wrong path, mistyped command) go in one file that lists each.

Each file states: the agent and model that caused it (`- **Agent:**`), the observed effect, evidence, actual or provisional cause, the correction, and remaining risk. Do not relabel agent errors as application defects. Keep private evidence out of Git. There is no CI check for these files yet.
