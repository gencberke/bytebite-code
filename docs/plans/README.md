# Plans

One plan per substantial package; routine changes need none. Plans describe a
future/current assignment, not a second product spec or a rolling chat transcript.
Tasks and ownership are in Linear ([tracking](../workflows/tracking.md)); a plan
holds the technical detail an issue links to. Historical package assignments are in [archive](../archive/README.md).

| Plan | Lifecycle | Purpose |
| --- | --- | --- |
| [M1 closeout](m1-closeout.md) | active | Connect and review the assembled M1 features, then package and accept the hardened app on both providers ([GEN-29](https://linear.app/gencberke/issue/GEN-29)). |
| [Workspace Changes read boundary](changes-read-boundary.md) | active | Workspace binding, Git configuration isolation, per-file patches and partial results for large status listings (GEN-93, GEN-95, GEN-96, GEN-99). |
| [Paged history](paged-history-brief.md) | draft | Technical scope and acceptance matrix for the built paging ([GEN-11](https://linear.app/gencberke/issue/GEN-11)). |
| [Hardening the assembled M1 app before M2](structure-revision.md) | active | Fix retry, reconnect and storage recovery first, measure the release build, and consolidate engine and UI ownership before packaging ([GEN-66](https://linear.app/gencberke/issue/GEN-66)). |
| [Release 0.1.0 as ByteBite Code](release-0.1.0.md) | draft | The cleanup record, what the package contains item by item, the reach of the rename and the order to the first installed release ([GEN-28](https://linear.app/gencberke/issue/GEN-28), [GEN-124](https://linear.app/gencberke/issue/GEN-124)). Awaits the owner's choices. |
| [One-session work consolidated before M2](pre-m2-chat-runtime-panel.md) | active | Let a provider runtime and its background work outlive the Turn, make the timeline calmer, and add Files and Background tasks to a tabbed right panel ([GEN-245](https://linear.app/gencberke/issue/GEN-245), D-62). Researched; the runtime spec and the fixtures come next. |
| [ByteBite's ASCII identity](ascii-character-family.md) | active | An ocean drawn in characters behind New session (still first, moving only if its measured cost in the app is small), ByteBite's poses, the crew, a few decorated surfaces and the icon, all from vector silhouettes. The owner accepted the direction from a measured fixture prototype; the scene's look pass waits for the owner's look ([GEN-272](https://linear.app/gencberke/issue/GEN-272), under [GEN-271](https://linear.app/gencberke/issue/GEN-271)). |

Archived plans (engine checks, Claude engine, M1 investigations, UI system
acceptance, session work controls, Orca reference captures) are listed in the
[archive](../archive/README.md).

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
