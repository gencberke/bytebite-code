# J04 — Control ongoing work research

Status: provisional research; not an approved design or implemented queue. **Read** = source inspection; **observed** = executed observation; **inferred** = conclusion or proposal. No reference app was run. On 2026-11-14 T3 HEAD matched `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, Orca HEAD matched `668089d638c0b72ddf43384696438f61b3b72193`.

The cited T3 `feature-lifecycles.md` declares **target V2 behavior**, not a claim
that every described path is implemented. Its design is read evidence for breadth;
real packages require implementation/provider traces in depth. Where code and
that document differ, the concrete implementation is recorded separately.

## Rows and scope

**Read:** [inventory](t3code-inventory.md) O5, O6, O8, O11 and [plan](../plans/mock-first-app.md): queue/delete, capability-gated steer, Stop/stopping, model/options and permission/plan modes, and drafts/navigation during work. Queue editing and reordering and cross-provider switching are outside M1. Normal completion advances queue; Stop, failure and restart retain accepted queue but pause it. Every queued message captures selected model/options; steer uses current work's capability.

## Breadth — behavior and presentation

**Read:** T3 `docs/orchestration-v2/feature-lifecycles.md` Steering And Queueing: a queue is a new run after active work; native steer revises the active run. The reference also describes interrupt/restart steering fallback, but Sphyrna's M1 choice is capability-gated steering, not an instruction to implement that fallback. Interruption acknowledgement is not the terminal event. **Inferred mock walk:** submit a Turn → type a follow-up → queue it with captured settings → see it in dock → optionally delete → on normal completion next queued Turn starts. In another scenario steer available work and show its receipt; Stop shows stopping, then interrupted and queue paused, with explicit resume. Switch away and back while work/draft/queue persist in mock state. Offer mode/model selection with clear effective versus pending state.

**Read:** [Orca composer findings](orca-composer-findings.md) records queue dock, compact model/options and permission controls, and send/stop in one slot; typed draft keeps Send, empty active draft shows Stop; paused dock offers Resume. Orca offers edit/reorder, excluded here. The [surface designs](../design/surfaces.md) and composites take precedence. **Inferred:** narrow layouts retain an accessible Stop and an explanation when steer is unavailable.

## Depth — failure, recovery and provider constraints

**Read:** T3 lifecycle describes native steer and interrupt/restart fallback as different semantics; Stop holds queue and only a later terminal event closes work. [Plan](../plans/mock-first-app.md) specifies accepted queue survives failure/Stop/restart paused and forbids automatically restarting deliberately stopped work. **Inferred:** a race between Stop, queue dispatch and provider terminal event needs serialization and an observable receipt; do not send queued work until its permitted transition. A rejected or uncertain steer must remain distinguishable from a confirmed instruction; do not silently convert it into a new Turn. Preserve accepted queue on dispatch failure and explain how to resume.

**Read:** T3 `docs/user/permission-modes.md` states modes have provider-specific enforcement and Claude can still ask in Full access. Inventory O8 requires only native-enforced modes and says equivalence is not established. **Read, Codex:** inventory P7 lists native steer in T3; Sphyrna support for exact version and concurrent races needs verification. **Read, Claude:** native steer and effective permission/plan mode transitions need investigation. **Inferred:** show only capabilities actually supported, retain native mode semantics and report rejected changes; the precise timing of a change during work remains an owner/spec choice.

## Sphyrna today

**Read:** `apps/desktop/src/components/composer/queued-messages.tsx` and composer fixtures provide visual pieces; [plan coverage](../plans/mock-first-app.md#journey-board) lists Stop as connected and queue, paused state, captured settings and steer uncertainty as gaps. Fixture presence is not connected behavior.

## Proposed read model and actions

**Inferred:** active work ID/status and stop receipt; ordered queue entries with ID, text, attachments and immutable captured selection; queue pause reason and resume eligibility; current effective provider capability, model/options and modes, pending change and errors; composer draft keyed by Session. Actions queue/delete/resume, steer by active ID, stop, change selection/mode. Idempotent command receipts and transition ownership prevent duplicate sends; mock updates sidebar/timeline/composer together.

## Open choices

- **Inferred recommendation:** retain queue until explicit resume after Stop/failure/restart; advance automatically only on normal completion, as D-39 says. Exact interplay with automatic continuation needs the conversation-control spec.
- **Inferred recommendation:** distinguish a selected option for future Turns from effective active-work settings, and show rejected/uncertain updates. Exact provider mode mappings remain unverified and provisional.
