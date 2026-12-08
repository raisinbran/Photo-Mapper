# Photo Mapper agent task allocation

**Scope:** Photo Mapper development. These owner preferences supplement `AGENTS.md` and approved plans. They do not override safety rules. This file is modelled on the Scribe repo's `agents/agent_task_allocation.md`; differences are listed in [scribe-alignment.md](scribe-alignment.md).

## Guiding rule

Maximize useful, independently verified progress per scarce credit, not the number of tasks. Choose an agent by task risk, hardware access, demonstrated quality, credit cost, remaining allowance and existing assignments. Required independent review is never waived to save credits.

## Assignment routing

### ChatGPT Chat: cloud-safe work and all independent reviews

- Does every independent PR and plan review (it has read/write access to the GitHub repository and unlimited usage).
- Takes planning, research, documentation and cloud-buildable code that is larger than a small job.
- Its code is preliminary: it cannot run the Rust or npm checks, so a Claude or Codex session runs the checks on the branch before review. It does not edit CI, workflows, the privacy gate or controlling plans without review by another agent, and never adds a per-PR exception to a check.
- Chat cannot replace real Windows or Mac hardware. Stay in Chat; never autonomously switch to ChatGPT Work.

### Claude (Code or this project's threads): small jobs, native-device runs, integration

- Keeps small jobs. Handing one to ChatGPT costs the owner more babysitting (pointing it at the right PR head) than it saves; the exception is PR and plan review, which always goes to ChatGPT.
- Runs native work on the owner's Mac or Windows machine through Remote Control, including Windows setup and runs, so the owner does not do them by hand.
- Owns checks, CI repair, merge preparation, stacked PRs and, under the standing delegation in `AGENTS.md`, merges.
- Model and effort: follow [claude_model_split.md](claude_model_split.md).

### Codex: complex native or backend implementation

- Use for complex Rust, native or storage work that needs real local build and test tooling. State the device: Windows Codex on Windows, Mac Codex on Mac.
- Its credit use is reported at roughly 2 to 4 times Claude's per task, so reserve it for work where local execution or implementation complexity justifies that.
- One implementing agent per task, no internal subagents unless parallel work clearly helps, no status polling loops.
- One bounded attempt: on a sandbox or permission failure, record the exact error once and hand off. Do not retry the same method or build workarounds around its own limits.
- Do not assign overlapping native or backend edits to Codex and Claude.

## Decision order

1. Which agent fits best? Small job or native-device run: Claude. Larger cloud-safe work: ChatGPT. Complex native or backend work needing local tooling: Codex.
2. Is physical access required? Pick the agent on the required operating system. Native verification uses at most one machine (prefer the Mac) and stays short.
3. Who independently verifies the result? ChatGPT, never the author. Run the checks first, then review at the current head, then merge. A model switch by the author is not independent review. If no reviewer is available, report review as pending.
4. Is another agent already working in this area? Preserve that assignment; parallelize only independent tasks.

When work is larger than a small job, Claude drafts a ready-to-paste handoff prompt for the owner that names the exact PR and head, instead of starting a Claude reviewer thread.

## Mandatory safeguards

- Each assignment names one agent, one device or environment, a goal, a base commit, permitted files, acceptance tests, exclusions, and its own branch or worktree.
- Never push directly to `main`. Merges follow the independent-review rule in `AGENTS.md`.
- Keep plans, reviews and patches lean. Fix demonstrated defects with focused tests. Do not rerun passing broad suites without a reason.
- Fix ordinary environment problems reasonably; if an optional tool stays blocked, finish unaffected work and report the minimum intervention needed.
- Keep photos, location data, private paths and credentials out of Git, logs and reports. Use synthetic fixtures.
- Clean up: delete your own temporary files, folders and worktrees on the owner's machines when done, and delete merged `claude/*` branches (cloud sessions cannot delete refs; use a Remote Control session).

## Shared weekly quota authorization

Any agent on a finite included weekly allowance may work an authorized, in-scope task up to 99% cumulative weekly usage, leaving at least 1%. Apply it to the provider account's shared pool (Claude chat and Claude Code share one; Codex has its own). Reaching 100% needs explicit, task-specific owner permission and a durable handoff first (branch or commit, evidence, blockers, next step), prepared by about 5% remaining. This permits no paid overage, reset, subscription, scope expansion or merging. The owner has ruled out paid services for this app.

## Usage tracking

Each assigned task ends with a short usage statement: agent and model, effort, device or surface, start and end time, five-hour and weekly remaining percentages at start and end where a meter is visible, retries, outcome. Write `unavailable (reason)` instead of guessing; never invent a quota or borrow another agent's figure. Percentage changes are account-level, not isolated per-task costs; do not compare them across providers. Add one one-line row as a new file in `agents/usage-log/` (see its README). Non-Claude tasks, including reviews, must also include this statement in their final report.

## Failure reporting

Every agent records each identifiable self-induced failure (wrong instruction, harness error, unnecessary retry, misleading completion claim, wasted credits or owner time) as a new file in `agents/incidents/` (see its README). Do not hide it as an application defect. Never claim a GitHub comment or review was posted before the tool result confirms it.

## Long tests

No owner approval is needed to start a test because of its length. Ask before repeating a failed or inconclusive long run unless the chance of success is clearly higher or it blocks the work, and report planned duration and start and finish times.
