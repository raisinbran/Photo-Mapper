# Claude model routing

Applies when Claude is assigned the work. It does not reassign work between agents, authorize spending beyond `agent_task_allocation.md`, or count a model switch as independent review. Modelled on the Scribe repo's `agents/claude_model_split.md`; differences are in [scribe-alignment.md](scribe-alignment.md).

## Starting choices

| Work | Starting configuration |
| --- | --- |
| Critical backend or infrastructure (initial scaffolding, SQLite schema and migrations, IPC and capability changes, CSP, import and export data paths) | Opus, medium effort |
| Risky planning | Opus, medium effort, plan mode, naming files, failure modes, tests and acceptance |
| Routine UI, docs, mechanical edits, bounded tests, test and task selection | Sonnet 5.5, medium effort, in its own thread |
| Narrow exploration and log inspection | Sonnet or Haiku subagents with explicit model and effort |
| Larger well-defined multi-file work | Opus plans, Sonnet executes, only if the execution is large enough to justify the model-switch cache miss |

New tasks that are neither critical backend work nor in need of Opus get their own Sonnet thread rather than reusing an Opus thread. Running several threads in parallel is fine; do not limit them without evidence of higher cost.

**Effort ceiling:** never start a session, subagent or task above Medium effort without the owner's explicit permission in chat plus a one-line justification. Low is fine for detailed briefs. Pass this to every session and subagent you start.

**Stop rule:** after two failures of the same acceptance test without a new useful diagnosis, stop and reassess approach, effort or model using the failed command, output, diff and attempts. This is a trigger to reassess, not permission for automatic reruns.

## Switching cost

Each model has its own prompt cache, so the first request after `/model` rereads the conversation uncached. Avoid repeated switches. Keep effort stable for a cohesive task. Weigh context reconstruction, rereading and owner time before transferring work. A good handoff names its base commit, verified evidence, uncertainty, next test and stop conditions, and avoids long log dumps. Detailed guidance belongs here, not in more imports from `AGENTS.md`.

## Measure before changing defaults

Record model and effort per phase (plan, execution, review), retries and outcome in the task's usage row (policy: `agent_task_allocation.md`). Compare similar tasks by accepted outcome, retries and quota change, and do not invent an exact quota multiplier or run duplicate implementations just to collect data.
