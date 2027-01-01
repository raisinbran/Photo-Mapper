# Pull request review standard

**Adoption:** proposed until the owner accepts and merges the introducing PR.
This is a review procedure and a measurable improvement target, not evidence
that past reviews met it or that future reviews cannot miss a defect.

## Summary

- Reviewers cover the whole change in the first pass and publish one set of
  findings (sections 1 to 4).
- Authors submit a pre-review record, and answer each rejection by naming the
  defect class and searching sibling paths, not only the cited line
  ([For authors](#for-authors)).
- A third round needs a recorded cause analysis and a fresh independent
  session. If none exists, the owner decides (section 6).
- A review that is not posted on the PR as a comment does not count, whatever was
  concluded elsewhere. The reviewer posts it before ending the session (section 4).
- Every review starts with exactly one of three statuses: `APPROVED`,
  `APPROVED PENDING CHECKS` or `REJECTED`. `APPROVED PENDING CHECKS` counts only
  once every check passes, and a verdict is not merge readiness (section 4).

## For authors

Most repeated rounds in this repository came from a known class of defect
being fixed once per site, not once per class. Authors therefore carry these
duties before and after review.

1. Read the applicable rows of [review lessons](review-lessons.md) for the
   feature you touch.
2. Add this record to the PR body before requesting review. Write N/A with a
   reason for an item that does not apply. A template section in
   `.github/pull_request_template.md` prompts for it; a filled template is not
   proof, and the reviewer still verifies each item.
   - Ownership: for every delete, truncate, overwrite or rename, the code's
     positive ownership of the target, or a specific authorization of that
     target and operation. Automatic cleanup needs positive ownership
     evidence; an explicitly authorized overwrite need not involve a file the
     application created.
   - Shared resources: each cache, queue, lock, temporary name or handle added
     or used, and who else uses it.
   - Lifecycle: cancel, close, reset and retry behavior of new asynchronous
     work.
   - Admission: renderer calls, native handlers, command list and capabilities.
   - Failure exits: partial success and every error path.
   - Regression evidence: which test fails if the change is reverted. This does
     not apply to harmless prose edits.
3. After a rejection, submit one coherent correction with the changed head,
   passing checks and a response to every finding ID. The response names the
   defect class, the search or trace used to find sibling paths within the
   affected feature and its shared consumers, each site found with its
   disposition, and targeted regression evidence. Do not run indiscriminate
   repository-wide searches.

## Purpose and authority

The first review must cover the whole change and return the complete set of
supported findings. The normal sequence is one complete review, one coherent
correction, and one verification review. Three or four rounds must be rare
exceptions that have a recorded cause and a corrective action.

This standard applies to code, tests, documentation, plans and repository
controls. It supplements [AGENTS.md](../AGENTS.md),
[agent task allocation](agent_task_allocation.md) and
[publication controls](../docs/repository-controls.md). Those documents retain
their authority over assignments, privacy checks, publication and merging.
The reviewer does not merge or change the author's branch. A different session
or reviewer must review work the current session authored. An author changing
models does not provide independence.

An issue present and reasonably discoverable in an earlier reviewed revision
is a reviewer miss. Finding it later does not make the earlier review complete.
Neither a passing test suite nor a second reviewer transfers responsibility
away from the lead reviewer who publishes the verdict.

The recent history shows why both review and correction quality matter.
[PR #166's third review](https://github.com/raisinbran/Photo-Mapper/pull/166#pullrequestreview-6327163846)
identified shared-queue and wrapped-coordinate failures that it explicitly
acknowledged could have been raised initially.
[PR #165's third review](https://github.com/raisinbran/Photo-Mapper/pull/165#pullrequestreview-6326325595)
instead identified a retry-lifecycle defect in the new repair helper. These
examples support the requirements below; they do not establish a historical
failure rate.

## 1. Establish the review before reading for defects

Record the following in the review record:

- PR, current head SHA, target branch, current target SHA and merge base.
  For a stacked PR, identify its parent PR and current parent head too.
- Intended user behavior, approved requirements, exclusions and any owner
  decisions that narrow acceptance. Read the issue, PR description, complete
  discussion, previous verdicts and every unresolved finding.
- Complete changed-file inventory and total. Include deletions, renames,
  configuration, permissions, lockfiles, generated files and documentation.
  Resolve pagination or truncated diffs before calling coverage complete.
- Actual CI jobs and results for that head. Read the workflow to determine
  what was checked out and tested. Link the runs; do not infer coverage from
  a green badge, a successful job name or a result from an earlier head.
- The applicable rows of [review lessons](review-lessons.md) for the touched
  feature.
- Review ownership, areas needing another reader, and any unavailable evidence.
  Capture repository status before and after local review; report unexpected
  tracked changes without discarding the author's work.

Formal review normally starts after all applicable automated checks pass.
Pending, failed, cancelled or unexplained skipped checks do not qualify. A
documented path exclusion can make a non-required check inapplicable; it
cannot waive a required check. Read-only preparation may happen earlier.
An explicit owner request can authorize review before CI finishes. Record
that exception and the pending evidence. It does not authorize an `APPROVED`
verdict while required checks remain unproven. A clean review that finishes
while checks are still queued or running uses `APPROVED PENDING CHECKS`.

If the change cannot be read completely in one assignment, divide review
coverage between reviewers or recommend a coherent PR split before issuing a
complete verdict. Line count helps plan effort; it does not establish safety.
For a stack, review each child's integration with its current parent and
verify the final integration before merge. Do not substitute an aggregate
review of changes since a release for the individual PR reviews.

## 2. Complete the first pass

Read the entire combined diff and the complete changed source files. Read
relevant surrounding code in unchanged callers, shared helpers, resource
owners, native handlers and consumers. Search for deleted or renamed symbols
and for every consumer of a changed interface. Follow a user action through
state changes, asynchronous completion, persistence or external effects, and
what the user sees afterward.

Use the following coverage matrix. Record a concrete source, observation or
test for each applicable row. An inapplicable row needs a short reason.
Related rows may share one evidence entry; small documentation changes need
only their applicable rows. A list of checked boxes without evidence is not
a completed review.

| Area | Questions that must be answered when applicable |
| --- | --- |
| Requirements and integration | Does the behavior satisfy the accepted request? Are all entry points, callers, defaults, feature flags and integration steps accounted for? Are unrelated changes or placeholders present? |
| Shared state and resources | Who owns each cache, queue, lock, request, file and handle? Which other features use it? Can background activity cancel, evict, overwrite or starve foreground activity? What invalidates cached failures when availability changes without a new content revision? Inspect the actual shared implementation. |
| Asynchronous lifecycle | What happens on out-of-order completion, repeated actions, cancellation, close, unmount, reset, cache clearing and shutdown? Are retries bounded and still authorized by the current state? Can stale work revive removed UI or repopulate cleared data? |
| Data and failure recovery | Trace success, partial success and every error exit. Check atomicity, migrations, restart recovery, source-file preservation, cleanup failure, missing files, permissions and concurrent operations. |
| Inputs and boundaries | Check empty, single, maximum, over-limit, malformed and non-finite inputs as relevant. Check units, encodings, case, Unicode and coordinate boundaries. Verify that the coordinate, identity or unit used for a decision matches the final output, including pinned dependency behavior. |
| Renderer and native boundary | Trace the UI call through `src/lib/api.ts`, Rust handler, `src-tauri/build.rs` command list and capability permissions. Check IDs, payload validation, error reporting and ownership of paths. |
| Privacy and security | Check consent, CSP, network destinations, data leaving the process, untrusted file contents, logging and capabilities. Read automated publication evidence without exposing private values. No check or credential restriction may be bypassed. |
| UI and map behavior | Check focus, keyboard access, loading, empty and error states, resize and clipping. For maps, include pan, zoom, filters, overlapping features, wrapped longitude/world copies and off-screen anchors as relevant. Validate native layout claims on the actual platform. |
| Performance and capacity | Identify the work per event and the maximum retained data. Check repeated events, batch sizes, memory growth, queue limits and contention at supported sizes. Use measurements for a numerical performance claim. |
| Tests and evidence | Do assertions establish the required observable behavior? Do mocks preserve the behavior being relied on? Are important interactions, failures and regressions exercised? Distinguish a test being present from it running and passing. |
| Documentation and packaging | Verify each changed factual claim against current source or identified evidence. Check links, counts, supported platforms, dependency pins and notices when touched. Preserve accepted decisions and label limitations accurately. |

Continue through all applicable areas after finding a blocker. Do not send
the author a completed rejection after inspecting only the first broken
path. An urgent data-loss or privacy risk can be reported immediately as an
advisory, with the remaining coverage explicitly listed. An advisory is not a
review, carries no status and cannot be cited as one. Finish the review
and consolidate its findings before asking for the ordinary correction cycle.

## 3. Challenge the evidence before publishing

For each important correctness claim, actively try to disprove it. Trace at
least the most plausible failure sequence through the real implementation.
Use a small deterministic reproduction when practical. A source-level proof
can establish a defect; label it separately from an executed reproduction.
Do not present a suspicion as a demonstrated bug.

For a regression fix, verify that the test would fail with the reported bug
restored. Prefer comparing the old revision or changing only that behavior in
a disposable copy when the test's value is uncertain. Check that the failure
is the intended assertion, rather than setup or compilation. Do not demand
new tests for harmless prose edits or tests that merely copy the implementation.
Reuse valid CI evidence and run targeted checks for remaining uncertainty;
do not rerun broad passing suites without a specific reason.

Inspect test doubles at changed boundaries. A mock that always resolves a
preview, ignores cancellation, has no shared capacity limit or substitutes
simple projection arithmetic cannot prove the corresponding real behavior.
Use an integration check or inspect and exercise the shared mechanism.
DOM tests without layout cannot prove clipping, pointer hit-testing or native
window behavior. Cloud results cannot certify Windows or macOS behavior.
For recovery or eventual-success claims, release deferred work and assert the
terminal user-visible result. Absence of an error while work remains pending
does not prove recovery. Check already displayed output and every route that
can re-admit work during invalidation.

When an asynchronous refresh or read controls whether map, export, publish or
other output is current or eligible, reviewers must record a small state table
covering pre-request, pending, success, failure and superseded/out-of-order
states. For each state, name the source of truth, every relevant output
consumer and the gate or reconciliation that keeps its output correct. When a
mutation can commit before its confirming refresh settles, inspect or test that
pending interval explicitly; tests of only settled success and failure do not
establish pending-state safety. Mark a state inapplicable with a reason.

Before the first verdict, perform a separate integration sweep after the
file-by-file pass: look for assumptions that break across modules, consumers
or lifecycles. For changes involving shared asynchronous resources, destructive
file operations, migrations, security boundaries or several subsystems, ask for
a fresh independent session (defined in section 6) to challenge the
highest-risk interactions. Give it the exact revision, requirements and
coverage brief, and have it derive its own findings before it sees the lead
reviewer's. Do not give it only the already discovered findings. Route any
extra session through the allocation and effort rules in `AGENTS.md`; this
standard does not raise the effort ceiling. If no fresh session can be
obtained, record the second read as missing evidence and apply the owner
route in section 6. A second pass by the same session is a recheck, not an
independent review, and must not be described as one. The lead reviewer must
reconcile all findings and fill coverage gaps before publishing.

Evaluate critique rather than accepting it automatically. Check the claimed
failure against the current source and accepted requirements. Record why a
material finding was retained, narrowed or rejected. An unsupported style
preference must not become a merge blocker. A genuine unproven acceptance
condition must not be dismissed as an optional test improvement.

## 4. Publish one evidence-backed decision

Immediately before posting, reread the remote head, target and check results.
If the head changed, review the new delta and its affected interactions before
issuing a verdict. Keep a finding on an older head explicitly historical.
If the target changed, assess the new integration and refresh evidence that
depends on it. Required up-to-date checks still apply.

Every review has exactly one of three statuses, written in capitals as the
first words of the review comment: `APPROVED`, `APPROVED PENDING CHECKS`
or `REJECTED`, followed by the full reviewed head SHA. No other
wording is a status, and anything else, such as "looks good" or "approved with
notes", authorizes nothing. Non-blocking notes go after the status.
`APPROVED PENDING CHECKS <full head SHA>` is for a review finished while checks
at that head are still queued or running:

- It counts as `APPROVED` once every check at that same SHA has passed, with no
  second review. Until then it approves nothing.
- If a check has already failed or been cancelled, do not use it. A check that
  fails or is cancelled later voids it until that check passes at the same SHA.
- Unfinished checks are the only condition allowed. An approval that depends on
  anything else, such as a fix, an answer or missing evidence, is not a status:
  use `REJECTED` or withhold the verdict.
- It applies to reviews posted after this rule is on `main`. "Conditionally
  approved" reviews, in any form, do not count.

A review is not complete until its comment is
posted on the PR: a verdict given only in chat, a report, a file or a summary is not a review
and authorizes nothing. The reviewer posts it before ending the session, and if posting fails,
reports that the review is unposted rather than stating a verdict. Submit it as a PR review with the
`COMMENT` event (or, failing that, a PR conversation comment). That comment, led by the status
and head SHA, is the formal review for this repository. GitHub's own Approve and Request changes
events are not required and are not merge conditions. The reviewer's GitHub account is normally
the PR author's account, and GitHub refuses those events on one's own PR ("Cannot approve your
own pull request"). Never skip or withhold the statused comment because such an event was
refused, and never wait for a second account to submit one.
Supply the reviewed SHA as the review's commit ID when the API supports it.
Follow publication controls for the exact submitted text. After a successful
write, read it back and compare it with that text. A mismatch is an unverified
publication; correct it through the permitted path and verify again before
claiming the intended verdict was posted.

After the write, reread the head, target and applicable check results. If a
change invalidates the reviewed evidence, mark the verdict historical with
a linked correction and complete the affected review before claiming current
approval. This includes a target-only change while the head stays the same,
and a restarted or newly failed check. These are point-in-time checks; the
merge conditions in `AGENTS.md` still apply when the owner merges.

Each finding needs a stable ID, severity, exact file/line or section, triggering
conditions, expected and actual behavior, impact, evidence, and the smallest
required correction with an observable acceptance condition. State confidence
and whether the evidence was executed, read from CI or inferred from source.
Separate blockers from optional suggestions. Report all supported blockers
together; do not cap the findings at an arbitrary number.

`APPROVED` means the complete scoped review found no unresolved blocker,
applicable checks passed at the reviewed head, and required acceptance evidence
is available. Any deferred limitation needs an explicit owner decision and a
link. An unrelated native release check may remain open if it is outside this
PR's accepted scope; name that limit without claiming native acceptance.
`REJECTED` identifies the concrete defect or missing evidence that prevents
approval. It must not imply uninspected areas passed.

A verdict is not merge readiness. Readiness also requires, checked live at
that time: a current `APPROVED` at the current head (or an
`APPROVED PENDING CHECKS` whose checks have all passed at that SHA), passing
exact-head checks, a current target and an up-to-date branch, not a draft,
passing privacy checks and the other merge conditions in `AGENTS.md`. Passing
checks never clear a `REJECTED`. A changed head, or a changed target even with
the same head, makes the earlier verdict historical, and so does a failed check
after an `APPROVED`. The latest current verdict supersedes earlier ones. The
exception is a clean update merge as defined below.
A review of a draft is a scoped verdict only and never makes the PR ready. When
a PR is actually ready, state the merge type and whether to delete the branch.

**Clean update merge (owner decision, 2026-12-17).** An `APPROVED` verdict
carries to a newer head, with no new review, when all of these hold, checked
live by whoever reports readiness:

1. Every commit added since the approved head is a merge of the PR's target
   branch into the PR branch (for example GitHub's Update branch button), and
   none of them resolved a conflict or changed any file beyond what the target
   brought in.
2. The PR still targets the same branch.
3. The PR's own changes are unchanged: the diff from the merge base to the
   head has the same patch ID as it had at the approved head. Measure against
   the PR's own target branch, which is `main` for most PRs and the parent
   feature branch for a stacked PR. Measuring a stacked child against `main`
   would count the parent's changes too, so the IDs could differ even when the
   child's own diff did not. One way to check, with `<target>` as the PR's
   base branch:
   `git diff $(git merge-base origin/<target> <approved>) <approved> | git patch-id --stable`
   and the same for the new head give the same ID. Stacked example from this
   repository: `claude/p4a-ts-helpers` targeted `claude/p4a-registration-store`
   and took a clean merge of it at `07c37a8`. Against that target, the IDs at
   `5f89e1c` (before) and `07c37a8` (after) both start `c45002f1eb`. Against
   `main` as it was then (`c20896d`), they differ (`e1a7010654` and
   `4e89c0be77`).
4. Every check that ran at the approved head, App checks included, has passed
   at the new head.

Any other head change, a conflict resolution, a retarget or a failed check
still makes the approval historical. An `APPROVED PENDING CHECKS` verdict
carries only if every check had passed at the head it names. The report that
calls the PR ready names the approved head, the new head and that the approval carried by this rule.

Use this compact record, expanding only the applicable evidence:

```text
APPROVED, APPROVED PENDING CHECKS or REJECTED <full head SHA>
Round: <substantive round number>
Base: <branch and SHA>; merge base: <SHA>; parent PR/head if stacked
Scope and accepted requirements: <links>
Coverage: <file count and areas, with source/test evidence or N/A reasons>
Checks: <job/run links, tested revisions, results and material limits>
Findings: <stable IDs, evidence, impact, required fix and acceptance>
Optional notes: <separate from blockers>
Prior findings: <each ID and its verified disposition, on a re-review>
Late findings: <classification and cause, on a re-review>
Uncertainty/deferred acceptance: <owner decision or remaining blocker>
Next action: <one correction set or owner merge guidance>
```

The comment must be understandable without private logs or chat history.
Link longer public evidence when needed. Never include private photos,
locations, paths, credentials or attribution trailers.

## 5. Verify a correction as a whole

The author duties for a correction are in [For authors](#for-authors).

The author must submit one coherent correction with the changed head,
passing checks and a response to every finding ID. A disagreement needs
evidence or an owner decision, not silent omission. Corrections must cover
the failure mechanism and affected siblings, rather than only the example
given in the review. The reviewer
checks the class coverage independently, not only the cited line. A genuinely
new regression is still classified as one and not blamed on the original fix.
Raise a question early if the acceptance condition is ambiguous; do not guess
at a succession of different fixes.

The reviewer must compare both the previous reviewed head to the new head
and the new head to its base. Recheck every earlier finding, the correction's
callers and shared resources, the intended behavior and each new error path.
Revisit the coverage matrix where the correction invalidates prior evidence.
Unchanged areas may reuse identified evidence from the previous complete
review. A partial or undocumented earlier review cannot provide that basis.
Resolve a finding only after the fix or accepted disposition is verified.
Then resolve its discussion thread when available; do not bulk-resolve threads
merely because a new commit exists.

An incomplete correction keeps its original finding ID and closure condition.
Record what remains unsatisfied; do not present it as a new requirement.

Any newly discovered blocker after the first complete report must include
one of these classifications and supporting evidence:

| Classification | Required explanation |
| --- | --- |
| Earlier review miss | Show that the condition existed at an earlier reviewed head and what reading, interaction or test was omitted. Identify the missed coverage row and corrective action. |
| Correction regression | Identify the commit that introduced the failure, show how it differs from the old behavior, and explain how regression verification will catch the mechanism. |
| New scope or evidence | Link the changed requirement, dependency, environment or newly obtained observation. Explain why it could not reasonably have been established earlier. Ordinary late inspection is not new evidence. |

If origin is unresolved, state that uncertainty and the evidence needed to
classify it. Do not guess or count unresolved origin as new external evidence.

## 6. Treat a third round as an exception

Before requesting another author correction after the first correction has
been reviewed, stop the piecemeal cycle. Publish the full remaining finding
set and a short cause analysis in the PR. Distinguish reviewer omissions,
incomplete fixes and new regressions using the classifications above.

Ask for a fresh independent session: one that did not author the change or
conduct its earlier rounds. It may be the same product as earlier reviewers
and need not use a different account. Give it the revision, requirements and
coverage brief, and have it derive findings from the current source before
reading the earlier review history. It inspects the affected feature and the
full outstanding scope. Route it through the allocation and effort rules in
`AGENTS.md`.

If none can be obtained, record the missing evidence and ask the owner to
decide among narrowing scope, assigning an independent review or deferring the
PR. Do not waive independence silently. The pause on further ordinary
correction applies only while a required fresh session cannot be obtained and
that owner decision is pending; when one is available, the recovery plan
proceeds without waiting for the owner. A real finding is always reported
immediately and never withheld.
Reassess scope, shared design assumptions and the verification
method. Give the author one consolidated recovery plan with stable acceptance
conditions. Split or redesign only where the evidence justifies it.

A fourth round requires the same recorded analysis plus an explicit explanation
of why the third-round recovery plan failed, and an owner decision on the
recovery approach before the fourth cycle starts. There is no automatic approval,
finding suppression, safety waiver or closure of the PR to meet a round limit.
The remedy for repeated rounds is better diagnosis and review coverage.

## 7. Measure whether this procedure works

**Proposed target:** at least 19 of every 20 consecutively approved PRs finish
within two substantive review rounds. At most one in that rolling
window may require three or more. Four rounds always trigger individual cause
analysis. This target is not a current measured result or a guarantee.

A substantive round is an assessment delivered for the author to act on, or
an approval assessment. Include actionable early reports and multiple reports
on the same head when they cause separate correction cycles. Concurrent
reviewers consolidated before author action count as one round. CI-only
waiting updates, duplicate comments and status polling do not count. Do not
relabel an actionable rejection as preliminary to hide a round.

Record round number, head, verdict, finding IDs and each later finding's
classification in the PR comments, and add one line per PR to
[the review record](review-record.md) when it is approved, abandoned or
replaced. A reviewer miss is recorded even when it
occurs in round two. A defect discovered after approval or merge must be
linked back to the original review as an escape, including its original head
and the missed coverage. Reopening or replacing a PR does not reset its
history for this measurement.

Start the measurement with adoption of this standard. At every third-round
exception and after each 20 approved PRs, the reviewer
performing that review computes the rolling window from the review record
and the linked PR comments:
one-, two-, three- and four-plus-round counts; earlier-review misses;
incomplete corrections; correction regressions; unresolved origins; and
defects found after approval. Include abandoned
PRs and unresolved repeated-round PRs separately so they cannot disappear
from the report. The approved-PR ratio alone cannot establish that repeated
reviews are rare while repeated-round work remains unresolved.
For fewer than 20, report raw counts and the incomplete
sample; do not claim the target has been met. Do not invent a historical
baseline from memory. Repeated reviewer omissions require a specific change
to the review method and verification that it addresses the missed mechanism.

## 8. Scrutiny before adoption

An independent reviewer must check this document against repository rules
and walk through the following cases. Record the applicable section, expected
decision and any ambiguity. These are procedure checks, not application tests.

| Case | Required outcome |
| --- | --- |
| First blocker appears early in a large diff | Continue the inventory and applicable coverage; one complete finding set, with an immediate advisory only if needed. An advisory is not a review and carries no status. |
| A mocked preview passes but a shared queue cancels it | Inspect the real queue and other consumers before approving; mock success does not establish the interaction. |
| A retry fix continues after close or cache clear | Check ownership, cancellation and cleanup together; classify a newly introduced failure as a regression. |
| A placement calculation works near the initial view | Check relevant world wrapping, pan/zoom and clipping boundaries with suitable evidence. |
| Green checks belong to another head or skipped the changed behavior | Withhold approval and identify the missing evidence. |
| New head or target arrives during review | Revalidate the affected scope and evidence; never silently carry approval forward. |
| An approved PR falls behind and the owner presses Update branch | If it is a clean update merge (section 4), the approval carries to the new head once the checks pass; no new review. Otherwise it is historical. |
| Only the target advances while the verdict is being posted | The post-write target check detects the change; mark the verdict historical and reassess the affected integration before claiming current approval. |
| The write succeeds but the posted body differs | Treat publication of the intended verdict as unverified; correct the text through the permitted path and compare the readback again. |
| A later reviewer spots a defect already in the first head | Record the earlier miss and repair the review method; do not describe it as new scope. |
| A finding conflicts with an accepted owner decision | Evaluate the evidence and decision; preserve the decision unless the owner changes it or new evidence requires clarification. |
| A fourth round is needed despite the target | Keep valid blockers, document the failed recovery plan and obtain the fresh assessment. |
| The reported deletion site is fixed, but a sibling cleanup path can still delete an unrelated file | The correction response must name the defect class and list the searched sibling paths. The reviewer checks that class and finds the second path before the correction is called complete (sections 2 and 5). |
| A high-risk first review with only one independent session available | Complete the review, record the missing second read, and ask the owner for a decision on scope, assignment or deferral. Merge gates stay (sections 3 and 6). |
| A second review still rejects and only one independent session exists | Publish the full set and cause analysis, then the owner route applies before another ordinary correction. No merge gate is relaxed (section 6). |
| A fourth round is needed and only one independent session exists | Record why the third-round plan failed. The owner decides the recovery approach before the fourth cycle. Real findings stay (section 6). |
| Review finishes clean while checks are queued or running | Post `APPROVED PENDING CHECKS` with the head SHA. It is not ready until they pass (section 4). |
| Checks later pass on unchanged evidence | The verdict now counts as `APPROVED`; no new review. Verify readiness live (section 4). |
| Checks later fail | The verdict is void until that check passes at the same SHA. A real defect behind the failure gets `REJECTED` (section 4). |
| The target changes while the head is unchanged | The earlier verdict is superseded. Reassess integration and post a current verdict before readiness, unless the PR is then brought up to date by a clean update merge (section 4). |
| A review comment lacks one of the three statuses as its first words, or uses another wording | It is not a review status and authorizes nothing; the reviewer posts a corrected review with a status and the full head SHA (section 4). |
| The author omits the pre-review record, or marks an applicable item N/A without a reason | The reviewer does not complete an approval; the missing item is a finding (For authors). |
| The PR touches a feature with an applicable lessons row that the record does not mention | The reviewer treats the lesson as unchecked and verifies that mechanism directly (For authors, section 2). |
| The template section is present but its items are empty or unsupported | Filled boxes are not proof; the reviewer verifies each item independently (For authors). |
| A third-round PR has an available fresh session | The recovery plan proceeds without an owner reply; only an unavailable session or a fourth cycle needs the owner (section 6). |
| A PR has three actionable rounds, is replaced, then gains approval | Preserve the linked history and record four substantive rounds for the continuing change. It is not a new one-round success. |

After adoption, judge this standard by the review records and escaped defects.
Its presence in `agents/` alone does not establish thoroughness.
