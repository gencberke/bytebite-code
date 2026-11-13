# J03 — Conversation and work research

Status: research for mock breadth and subsequent depth; proposals are provisional, not an approved design or implemented capability. Evidence labels: **read** means source inspection, **observed** means an executed observation, **inferred** means a proposal or conclusion. No reference app was run. T3 Code HEAD matched pinned `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`; Orca HEAD matched `668089d638c0b72ddf43384696438f61b3b72193` on 2026-11-14.

The cited T3 `feature-lifecycles.md` declares **target V2 behavior**, not a claim
that every described path is implemented. Its design is read evidence for breadth;
real packages require implementation/provider traces in depth. Where code and
that document differ, the concrete implementation is recorded separately.

## Rows and scope

**Read:** [inventory](t3code-inventory.md) O1, O3, O4, O9, O18, P15 and [journey plan](../plans/mock-first-app.md): first/follow-up messages, streaming text, reasoning, tools/output, task/plan, reported usage, and working through finalizing to completed/failed/interrupted/unconfirmed. A tool failure need not fail its Turn. Plan acceptance and questions are distinct. Provider switching, plan limits and estimated costs are outside this journey's M1 scope.

## Breadth — behavior and presentation

**Read:** T3 `docs/orchestration-v2/feature-lifecycles.md` Starting A Run, Plans And Todo Lists and Completion Barriers: sending creates a user message and queued run; provider start makes it running; root terminal flushes streams and finalizes artifacts, then captures a checkpoint before terminal publication. Only the root completes the run. A proposed plan and live todo progress are separate artifacts. **Read:** inventory O4 permits a non-Git workspace without a checkpoint. **Inferred mock sequence:** empty Session → send first message → user message plus working indicator → incremental reasoning, tool and output, task progress and assistant text → finalizing → completed; then a follow-up creates a new Turn. Switch Session while working and return to the same live state; keep sidebar work status synchronized. Include a failed tool followed by a successful answer and usage unavailable, so neither becomes fabricated failure or zero usage.

**Read:** [Orca timeline findings](orca-timeline-findings.md) describes `NativeChatStructuredSession.tsx`, `NativeChatMessageList.tsx`, `NativeChatWorkingStatus.tsx`, `NativeChatToolRun.tsx`, and `NativeChatTaskList.tsx` at the pinned Orca commit: user bubble, unboxed assistant text, collapsed reasoning/tool groups, live activity and elapsed Turn bar; settled work folds while final prose and tasks stay visible. Context ring is absent until reported. [Surface designs](../design/surfaces.md) and existing composites take precedence over these observations. **Inferred:** finalizing needs a distinct pending state, with no premature completed badge; its design is a pending gap.

## Depth — failure and provider semantics

**Read:** [Codex spec](../specs/codex.md) requires a terminal event rather than an acknowledgement to settle; streamed output can remain after interruption. Nonblocking unsupported activity is a notice; unsupported blocking requests fail explicitly. **Read:** inventory O4/O18 requires ordered items and settlement after applicable follow-up; metrics are separate from checkpoint duration. **Inferred:** expose checkpoint failure or uncertainty separately from provider outcome and do not silently assert success; exact retry/recovery and timing require a draft settlement spec. An interrupted or failed Turn preserves partial output, permits later navigation and reports the actual outcome. A terminal event not yet confirmed must remain unconfirmed, not completed.

**Read, Codex:** the current spec covers streamed text and tools and terminal events, not complete usage/settlement integration. **Read, Claude:** inventory P8 identifies a planned provider; support and reporting detail for this journey remain unverified. **Inferred:** neither provider's usage should be synthesized from missing events; native event semantics and restart outcomes need provider-specific evidence before real integration.

## Sphyrna today

**Read:** `apps/desktop/src/screens/session-turn-content.tsx`, `timeline-item.tsx`, and `components/session-timeline/` provide mappings and timeline composites; [plan coverage](../plans/mock-first-app.md#journey-board) lists existing messages, streaming, tools and outcomes, with finalizing and unavailable usage gaps. Fixtures are not proof of a connected journey or visual acceptance.

## Proposed read model and actions

**Inferred:** Session ID, ordered Turns and ordered typed Items with stable IDs; Turn execution and settlement status separately; text deltas, tool state/output, tasks/plan, optional reported metrics and checkpoint state. `send(message, selection)` creates a Turn and streams updates; selection and action receipt must belong to that Turn. Sidebar, timeline and composer derive from the same Session state. Keep stop and request actions in their respective journeys.

## Open choices

- **Inferred recommendation:** show finalizing separately until the required capture resolves; retain provider completion and explain capture failure separately. Alternative: report completed immediately, which obscures the required barrier. Failure handling remains a specification choice.
- **Inferred recommendation:** show unavailable usage as unavailable/absent, never `0`; whether a per-Turn metric is visible needs design. No provider-specific estimate is justified yet.
