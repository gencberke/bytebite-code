# Plans

One plan per substantial package; routine changes need none. Plans describe a
future/current assignment, not a second product spec or a rolling chat transcript.
Tasks and ownership are in Linear ([tracking](../workflows/tracking.md)); a plan
holds the technical detail an issue links to. Historical package assignments are in [archive](../archive/README.md).

| Plan | Lifecycle | Entry gate |
| --- | --- | --- |
| [Engine checks](../archive/engine-checks-2026-11-16.md) | archived | GEN-64/61 implementation and selected-check record; current commands live in testing. |
| [Claude engine](claude-engine.md) | active | The engine work (GEN-59, GEN-87) is done and merged; the plan stays open until the owner accepts connected Claude Sessions ([GEN-15](https://linear.app/gencberke/issue/GEN-15)). |
| [Paged history](paged-history-brief.md) | draft | Retained technical scope and acceptance matrix for the built paging, which the owner accepted in scope ([GEN-11](https://linear.app/gencberke/issue/GEN-11)). No separate old assignment resumes. |
| [Workspace Changes read boundary](changes-read-boundary.md) | active | Covers workspace binding (GEN-95), Git configuration isolation (GEN-93), per-file patches (GEN-96) and partial results for large status listings (GEN-99). |
| [History text and recovery](history-recovery.md) | queued | GEN-13 findings; text fidelity is done (GEN-94). Recovery after a lost anchor (GEN-98), file revision fencing (GEN-97) and body release (GEN-100) remain. |
| [UI system and design acceptance](ui-system-acceptance.md) | queued | GEN-63 and GEN-30; prepare valid evidence for the owner walkthrough. |
| [Session work controls](session-work-controls.md) | draft | Specify next-message selection and provider-specific steering, and verify queue ordering and recovery for GEN-19. |
| [M1 investigations](m1-investigations.md) | queued | The Claude protocol investigation is done ([GEN-14](https://linear.app/gencberke/issue/GEN-14)); installable packaging ([GEN-28](https://linear.app/gencberke/issue/GEN-28)) remains. No current model-call or configuration authority. |
| [Orca reference captures](orca-screenshot-brief.md) | queued, partially performed | Confirm outstanding reference needs before another capture assignment ([GEN-51](https://linear.app/gencberke/issue/GEN-51)). |
| [M1 closeout](m1-closeout.md) | active | The 2026-11-20 assessment of M1 and the order the owner agreed: connection, engine fixes, design parity, packaging, review and acceptance ([GEN-29](https://linear.app/gencberke/issue/GEN-29)). Each track starts when the owner assigns a session. |
| [Structure revision after M1](structure-revision.md) | draft | Research input for the brainstorm with the owner after the M1 review ([GEN-66](https://linear.app/gencberke/issue/GEN-66)). Assigns nothing. |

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
- **Open findings:** issue numbers (including deferred findings), or `none` after review; before review use `not assessed`.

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
