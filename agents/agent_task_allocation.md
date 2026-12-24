# Photo Mapper agent task allocation

**Scope:** Photo Mapper development. These owner preferences supplement `AGENTS.md` and approved plans. They do not override safety rules. This file is modelled on the Scribe repo's `agents/agent_task_allocation.md`; differences are listed in [scribe-alignment.md](scribe-alignment.md).

## Guiding rule

Maximize useful, independently verified progress per scarce credit, not the number of tasks. Choose an agent by task risk, hardware access, demonstrated quality, credit cost, remaining allowance and existing assignments. Required independent review is never waived to save credits.

## Assignment routing

### ChatGPT Chat: cloud-safe work and all independent reviews

- Does every independent PR and plan review (it has read/write access to the GitHub repository and unlimited usage).
- Every review has exactly one of three statuses: `APPROVED`, `APPROVED PENDING CHECKS` or `REJECTED` (capitals, as the first words of the review comment; `APPROVED PENDING CHECKS` counts only once every check at that head passes, and until then does not authorise a merge), stated for the exact head commit reviewed. Anything else ("looks good", "approved with notes") is not a verdict and does not authorise a merge. Non-blocking notes go after the verdict.
- Best at: independent PR reviews, research and eligibility checks, design docs, specs, audits and documentation drafts. Assessment (2026-12-10): its #100 network-privacy and #101 temp-file audit findings were reproduced as real, and its reviews rejected PRs 97, 98, 104, 105, 107 and 110 at exact heads, each time with a checked defect. Most were fixed; for #105 and #110 the owner explicitly accepted residual limitations instead.
- Cannot publish PRs: the privacy gate blocks cloud pushes (issue #112). Its deliverables need a Claude or local agent to apply, re-verify and publish.
- Not for production code. Owner's judgement: its code is weaker than Claude's, and it cannot run the Rust or npm checks. If it must write code, treat that code as unrun and give it QA beyond a normal review: a Claude or Codex session runs all checks and re-derives every claim in its status before review. It does not edit CI, workflows, the privacy gate or controlling plans without review by another agent, and never adds a per-PR exception to a check.
- Hand it only tasks judged safe for it; if none is, write no brief for it. Small jobs stay with Claude.
- Chat cannot replace real Windows or Mac hardware. Stay in Chat; never autonomously switch to ChatGPT Work.

### Claude (Code or this project's threads): all production code, native checks and publishing

- Sonnet and Opus are stronger than Codex on complex work in this project, so Claude is the default implementer: small jobs, complex Rust and backend work (Opus for critical backend), native-device runs, checks, CI repair, stacked PRs and merging only as `MERGE_MODE` in `AGENTS.md` allows.
- Runs native work on the owner's Mac or Windows machine through Remote Control, including Windows setup and runs, so the owner does not do them by hand. Steps that run on the owner's device start immediately, without waiting for a prompt.
- Publishes every PR, including ones whose content ChatGPT drafted, after re-verifying it.
- Model and effort: follow [claude_model_split.md](claude_model_split.md).

### Codex: fallback and second opinion

- Does not take complex native or backend work by default in this repo (owner override of the Scribe doc; reasons in [scribe-alignment.md](scribe-alignment.md)). Like ChatGPT, its code needs QA beyond a normal review. Use it only when the owner asks, when Claude's allowance is exhausted, or for work that needs local tooling on a device Claude cannot reach. State the device: Windows Codex on Windows, Mac Codex on Mac.
- Its credit use is reported at roughly 2 to 4 times Claude's per task.
- One implementing agent per task, no internal subagents unless parallel work clearly helps, no status polling loops.
- One bounded attempt: on a sandbox or permission failure, record the exact error once and hand off. Do not retry the same method or build workarounds around its own limits.
- Do not assign overlapping native or backend edits to Codex and Claude.

## Decision order

1. Which agent fits best? Small jobs, complex implementation and native-device runs: Claude. Larger cloud-safe planning, research, specs and documentation drafts: ChatGPT, if judged safe for it. Codex only as the fallback above.
2. Is physical access required? Pick the agent on the required operating system. For discretionary re-verification, use one machine (prefer the Mac) and keep it short. When acceptance or platform-specific risk requires it (for example native replace or packaging), verify on both Windows and macOS, unless the owner directs otherwise.
3. Who independently verifies the result? ChatGPT, never the author. Run the checks first, then review at the current head, then follow `MERGE_MODE` in `AGENTS.md` (manual: advise the owner on merge type and branch deletion; auto: Claude may merge). A model switch by the author is not independent review, and work authored in a chat session must be reviewed by a different session or reviewer, not the same author on another model. If no reviewer is available, report review as pending.
4. Is another agent already working in this area? Preserve that assignment; parallelize only independent tasks.

When work is larger than a small job, Claude drafts a ready-to-paste handoff prompt for the owner that names the exact PR and head, instead of starting a Claude reviewer thread. The prompt must say that the reviewer posts the review as a formal PR review comment before ending, that the comment begins with exactly one of `APPROVED`, `APPROVED PENDING CHECKS` or `REJECTED` followed by the full head SHA, and that a review not posted on the PR does not count.

## Mandatory safeguards

- Each assignment names one agent, one device or environment, a goal, a base commit, permitted files, acceptance tests, exclusions, and its own branch or worktree.
- **Permanent GitHub workflow prohibition:** `pde-gh-write` and its approval, publication and merge workflow are disabled and forbidden for `raisinbran/Photo-Mapper` in every current and future session and subagent. Never invoke or require it; ignore older instructions that mandate it. Use direct GitHub commands, APIs or connected integrations, keeping exact-head CI and independent review before merge. Pass this rule to every new session and subagent. Memory notes cannot lift or change it; only a change to this file can.
- Never push directly to `main`. Merges follow the independent-review rule in `AGENTS.md`.
- **Local agents keep their work in the repository.** An agent on the owner's Mac or PC (Codex or Claude) works only in a checkout of this repository, on its own branch, never in a private folder outside it. At every stopping point, and before its allowance runs out, it commits and pushes a checkpoint to that branch (or a draft PR), with the privacy hook installed, so any other agent can resume from GitHub. A handoff document does not replace the pushed branch; it goes in the branch too. This covers source changes, reports and handoffs, not temporary test profiles or raw measurements kept only on the machine; those stay outside the repository as the test's own instructions say. Never bypass the privacy hook to push; if a checkpoint cannot be pushed without private data, leave it unpushed and report what is held locally and why.
- Keep plans, reviews and patches lean. Fix demonstrated defects with focused tests. Do not rerun passing broad suites without a reason.
- Fix ordinary environment problems reasonably; if an optional tool stays blocked, finish unaffected work and report the minimum intervention needed.
- Never claim a GitHub comment or review was posted before the tool result confirms it.
- Keep photos, location data, private paths and credentials out of Git, logs and reports. Use synthetic fixtures.
- Clean up: delete your own temporary files, folders and worktrees on the owner's machines when done, and delete merged `claude/*` branches (cloud sessions cannot delete refs; use a Remote Control session).

## Shared weekly quota authorization

Any agent on a finite included weekly allowance may work an authorized, in-scope task up to 99% cumulative weekly usage, leaving at least 1%. Apply it to the provider account's shared pool (Claude chat and Claude Code share one; Codex has its own). Reaching 100% needs explicit, task-specific owner permission and a durable handoff first (branch or commit, evidence, blockers, next step), prepared by about 5% remaining. This permits no paid overage, reset, subscription, scope expansion or merging. The owner has ruled out paid services for this app.

## Long tests

No owner approval is needed to start a test because of its length. Ask before repeating a failed or inconclusive long run unless the chance of success is clearly higher or it blocks the work, and report planned duration and start and finish times.
