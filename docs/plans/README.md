# Plans

One plan per substantial package; routine changes need none. Plans describe a
future/current assignment, not a second product spec or a rolling chat transcript.
Read [status](../status.md) for current ownership and [backlog](../backlog.md) for
open work. Historical package assignments are in [archive](../archive/README.md).

| Plan | Lifecycle | Entry gate |
| --- | --- | --- |
| [Paged history](paged-history-brief.md) | draft | First visual draft rejected; review the simple top-edge loading replacement (D-38), reconcile technical drafts, then assign implementation with one completion owner. |
| [Mock-first app](mock-first-app.md) | active | Method, structure and original ten-journey mock owner-agreed (D-39, D-40). Assigned by the owner on 2026-11-14 as an unattended run with no deadline: an outcome ladder from the transition to an M1 candidate. Authority and limits are in its run assignment. D-41 defers Session-to-Project move and exact Revert beyond M1; their mock evidence is retained. |
| [M1 investigations](m1-investigations.md) | queued | Separate request for Claude protocol and/or installable packaging; no current model-call or configuration authority. |
| [Orca reference captures](orca-screenshot-brief.md) | queued, partially performed | Confirm outstanding reference needs before another capture assignment. |

A new plan begins with `Status: draft`, `queued`, `active` or `blocked`, followed
by the goal/user outcome, scope/exclusions, path owners, one completion owner,
dependencies, acceptance, impact-based check selection, known decisions and next
step. Roles are model-independent; one session may hold several. A draft may describe proposed test budgets; it
cannot grant them. Record current task authority explicitly when work is assigned.
When complete, transfer facts and residuals, then archive the plan/evidence under
[documentation maintenance](../workflows/documentation.md). Do not leave completed
plans here or generate a new brief for each conversation.

## Implementation review

Keep this short record in the plan, separate from its lifecycle:

- **State:** `not reviewed`, `findings open`, `no blocking findings`, or `review required`; use `not applicable` with a reason for plans without implementation.
- **Last review:** reviewer/agent identity, date, reviewed scope and commit or exact dirty-tree snapshot; link the report or summarize the result inline.
- **Open findings:** backlog IDs/links (including deferred findings), or `none` after review; before review use `not assessed`.

The completion owner maintains the record from the reviewer's report. Identify
the reviewer beyond a model name; distinguish self-checks from independent review.
Tests, plan/spec review and visual review do not establish implementation review.

When code in the reviewed scope or a relevant dependency changes, including a
finding's fix, set `review required` and name the changed scope/revision. Preserve
the last review and findings until a follow-up covers the changes; unrelated
edits do not invalidate it. Keep archived reviews historical: a later change's
existing plan or handoff carries the new state and links the earlier review.
No new tracker or report file is required. Recording a state does not dispatch a
review or add a review gate where the task did not require one.
