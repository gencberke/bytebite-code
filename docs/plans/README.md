# Plans

One plan per substantial package; routine changes need none. Plans describe a
future/current assignment, not a second product spec or a rolling chat transcript.
Tasks and ownership are in Linear ([tracking](../workflows/tracking.md)); a plan
holds the technical detail an issue links to. Historical package assignments are in [archive](../archive/README.md).

Start with one assigned outcome from the roadmap or an existing issue.
Link to the behavior and design. Describe only how to deliver the change,
in the order dependencies require. A short checklist is enough for a small
change. Spend detail on risky seams, migration, rollback or verification.
Retire the plan once those obligations transfer to their permanent homes.

A plan's opening status describes the document's lifecycle. Follow its Linear
link for who is working, what is next and what waits for acceptance.

| Plan | Purpose |
| --- | --- |
| [Documentation and project workflows](documentation.md) | Give owners, agents, contributors and users a short route from feedback to a supported release ([GEN-379](https://linear.app/gencberke/issue/GEN-379)). |
| [Multi-Session workspace](multi-session.md) | Sidebar previews, Session references and nested conversation panes ([GEN-367](https://linear.app/gencberke/issue/GEN-367)). |
| [Visual replies](visual-replies.md) | Local interactive explanations and ordinary streaming ([GEN-357](https://linear.app/gencberke/issue/GEN-357)). |
| [M3 reliability review](m3-review.md) | Cross-feature failure recovery and search measurements ([GEN-347](https://linear.app/gencberke/issue/GEN-347)). |
| [External Sessions](external-sessions.md) | Read, select and continue existing Codex and Claude Code histories ([GEN-79](https://linear.app/gencberke/issue/GEN-79)). |
| [Diff line comments](diff-comments.md) | Capture selected Changes in a draft and preserve explicit send and retry ([GEN-50](https://linear.app/gencberke/issue/GEN-50)). |
| [Provider activity](provider-activity.md) | Auxiliary requests, shared limit reads and Claude child usage ([GEN-369](https://linear.app/gencberke/issue/GEN-369)). |
| [Provider diagnostics](provider-diagnostics.md) | Bounded local provider communication records and access ([GEN-81](https://linear.app/gencberke/issue/GEN-81)). |
| [Session search](session-search.md) | Ranked saved conversations, opening a message and Find in one Session ([GEN-49](https://linear.app/gencberke/issue/GEN-49)). |
| [M2 stabilization](m2-stabilization.md) | Combined December 13 candidate, delivery safety, measurements and review ([GEN-310](https://linear.app/gencberke/issue/GEN-310)). |
| [Delivery recovery](delivery-recovery.md) | Provider receipts, queued attempts and lost wait replies ([GEN-313](https://linear.app/gencberke/issue/GEN-313)). |
| [Live conversation](live-conversation.md) | Stop, navigation, tool details, subagents, reading position, reply rendering and usage limits ([GEN-311](https://linear.app/gencberke/issue/GEN-311), [GEN-312](https://linear.app/gencberke/issue/GEN-312), [GEN-232](https://linear.app/gencberke/issue/GEN-232)). |
| [Workspace Changes read boundary](changes-read-boundary.md) | Workspace binding, Git read isolation, per-file patches and large status listings ([GEN-99](https://linear.app/gencberke/issue/GEN-99)). |
| [The agent endpoint](agent-endpoint.md) | One local MCP endpoint, the Session credential, twelve tools and per-provider injection ([GEN-300](https://linear.app/gencberke/issue/GEN-300)). |
| [Delegated tasks and messages between Sessions](session-delegation.md) | Code map, slices, probes, design surfaces and the owner's answers for delegation and messages ([GEN-69](https://linear.app/gencberke/issue/GEN-69), [GEN-301](https://linear.app/gencberke/issue/GEN-301)). |
| [ByteBite's ASCII identity](ascii-character-family.md) | The ocean scene, character family, decorated surfaces and icon ([GEN-271](https://linear.app/gencberke/issue/GEN-271)). |
| [OpenCode provider adapter](opencode-adapter.md) | Code map, slices, probes and owner answers for the OpenCode adapter ([GEN-302](https://linear.app/gencberke/issue/GEN-302)). |
| [Windows phase](windows-phase.md) | Experimental Windows 11 port, outstanding work and platform checks (D-86, [GEN-330](https://linear.app/gencberke/issue/GEN-330)). |

A plan may exist only on the implementing branch. Use the issue's checkout
and check its source before treating a missing file as missing work. An
active plan records a technical scope with remaining obligations. Only the
current issue and assignment identify a live writer. For the current phase
start with [stabilization](../roadmap.md#stabilization-before-m3).

Archived plans (first release, pre-M2 hardening, engine checks, Claude engine, M1 investigations, UI system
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
