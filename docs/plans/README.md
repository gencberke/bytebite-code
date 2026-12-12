# Plans

One plan per substantial package; routine changes need none. Plans describe a
future/current assignment, not a second product spec or a rolling chat transcript.
Tasks and ownership are in Linear ([tracking](../workflows/tracking.md)); a plan
holds the technical detail an issue links to. Historical package assignments are in [archive](../archive/README.md).

A plan's opening status describes the document's lifecycle. Follow its Linear
link for who is working, what is next and what waits for acceptance.

| Plan | Purpose |
| --- | --- |
| [Delivery recovery](delivery-recovery.md) | Provider receipts, queued attempts and lost wait replies ([GEN-313](https://linear.app/gencberke/issue/GEN-313)). |
| [Live conversation](live-conversation.md) | Stop, navigation, tool details, subagents, reading position, reply rendering and usage limits ([GEN-311](https://linear.app/gencberke/issue/GEN-311), [GEN-312](https://linear.app/gencberke/issue/GEN-312), [GEN-232](https://linear.app/gencberke/issue/GEN-232)). |
| [Workspace Changes read boundary](changes-read-boundary.md) | Workspace binding, Git read isolation, per-file patches and large status listings ([GEN-99](https://linear.app/gencberke/issue/GEN-99)). |
| [Hardening the assembled M1 app before M2](structure-revision.md) | Technical sizing, release measurements, review record and ownership boundaries ([GEN-62](https://linear.app/gencberke/issue/GEN-62), [GEN-187](https://linear.app/gencberke/issue/GEN-187)). |
| [Release 0.1.0 as ByteBite Code](release-0.1.0.md) | Cleanup record, rename decisions and contract for the signed package ([GEN-28](https://linear.app/gencberke/issue/GEN-28)). |
| [The agent endpoint](agent-endpoint.md) | One local MCP endpoint, the Session credential, five tools and per-provider injection ([GEN-300](https://linear.app/gencberke/issue/GEN-300)). |
| [Delegated tasks and messages between Sessions](session-delegation.md) | Code map, slices, probes, design surfaces and the owner's open questions for delegation and messages ([GEN-69](https://linear.app/gencberke/issue/GEN-69), [GEN-301](https://linear.app/gencberke/issue/GEN-301)). |
| [ByteBite's ASCII identity](ascii-character-family.md) | The ocean scene, character family, decorated surfaces and icon ([GEN-271](https://linear.app/gencberke/issue/GEN-271)). |
| [OpenCode provider adapter](opencode-adapter.md) | Code map, slices, probes and owner answers for the OpenCode adapter ([GEN-302](https://linear.app/gencberke/issue/GEN-302)). |

Archived plans (engine checks, Claude engine, M1 investigations, UI system
acceptance, session work controls, Orca reference captures, M1 closeout,
one-session consolidation before M2) are listed in the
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
