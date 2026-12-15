# J04 — Control ongoing work research

Status: provisional research; not an approved design. Current implementation state is tracked in Linear; the [journey record](../journeys.md) keeps evidence. **Read** = source inspection; **observed** = executed observation; **inferred** = conclusion or proposal. No reference app was run. On 2026-11-14 T3 HEAD matched `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, Orca HEAD matched `668089d638c0b72ddf43384696438f61b3b72193`.

The cited T3 `feature-lifecycles.md` declares **target V2 behavior**, not a claim
that every described path is implemented. Its design is read evidence for breadth;
real packages require implementation/provider traces in depth. Where code and
that document differ, the concrete implementation is recorded separately.

## Rows and scope

**Read:** [inventory](t3code-inventory.md) O5, O6, O8, O11 and [plan](../archive/mock-first-m1-run.md): queue/delete, capability-gated steer, Stop/stopping, model/options and permission/plan modes, and drafts/navigation during work. Queue editing and reordering and cross-provider switching are outside M1. Normal completion advances queue; Stop, failure and restart retain accepted queue but pause it. Every queued message captures selected model/options; steer uses current work's capability.

## Breadth — behavior and presentation

**Read:** T3 `docs/orchestration-v2/feature-lifecycles.md` Steering And Queueing: a queue is a new run after active work; native steer revises the active run. The reference also describes interrupt/restart steering fallback, but ByteBite Code's M1 choice is capability-gated steering, not an instruction to implement that fallback. Interruption acknowledgement is not the terminal event. **Inferred mock walk:** submit a Turn → type a follow-up → queue it with captured settings → see it in dock → optionally delete → on normal completion next queued Turn starts. In another scenario steer available work and show its receipt; Stop shows stopping, then interrupted and queue paused, with explicit resume. Switch away and back while work/draft/queue persist in mock state. Offer mode/model selection with clear effective versus pending state.

**Read:** [Orca composer findings](orca-composer-findings.md) records queue dock, compact model/options and permission controls, and send/stop in one slot; typed draft keeps Send, empty active draft shows Stop; paused dock offers Resume. Orca offers edit/reorder, excluded here. The [surface designs](../design/surfaces.md) and composites take precedence. **Inferred:** narrow layouts retain an accessible Stop and an explanation when steer is unavailable.

## Depth — failure, recovery and provider constraints

### Implemented reference behavior and races

**Read, T3 implementation at the pinned commit:** `apps/server/src/orchestration-v2/Orchestrator.ts` creates a queued run with its own user message, ordinal, captured `modelSelection`, queue position and optional `queueHeld`. `QueuedRunOrder.ts` orders queued runs by position then ordinal, except that T3's automatic delegated-completion deliveries have priority; those deliveries are outside J04. `startNextQueuedRun` checks that the Session is active, has no active run, and the selected queue entry is eligible before starting. `queued-run.cancel` rejects an ID that is no longer queued and records the queued run/attempt/node as cancelled. Normal user messages retain their captured model selection at dispatch; T3 makes exceptions for some automatic messages. `ProviderRuntimeRecoveryService.ts` holds surviving queued messages after process loss; `ProviderRuntimeRecoveryService.test.ts` asserts recovered queued work remains held. These are source/test reads, not an execution of the reference.

**Read:** the same `Orchestrator.ts` uses a per-Session command lock and command receipts; a repeated command ID returns the prior receipt rather than executing it as a new command, while reuse for another Session is rejected. `startNextQueuedRun` also checks provider availability/policy and active/background work; a failed queued start becomes a failed run with an error, rather than remaining queued. T3 holds the remainder for several failure classes, but its code treats validation failures and provider identity specially. **Inferred ByteBite Code boundary:** serialize enqueue, delete, resume, Stop, terminalization and dispatch against one Session and one active Turn identity. Admission of a command is not proof the provider received it. If delete races dispatch, either delete wins before start or it is rejected as no longer queued; never delete the new active Turn. If the provider start result is uncertain, keep the message and explicit uncertain outcome, rather than retrying with a fresh identity and risking a duplicate. ByteBite Code's owner-agreed rule pauses the accepted queue after *any* failure; do not copy T3's narrower failure-class exceptions.

**Read:** `Orchestrator.ts` holds queued runs when Stop has `holdQueue`, and `ProviderTurnControlService.ts` targets the recorded provider Session, thread and Turn; a stale target is rejected. Interrupt and terminal projection are separate: the control service waits briefly for terminal projection after issuing interrupt, and reports an unresponsive adapter timeout; `Adapters/CodexAdapterV2.ts` sends `turn/interrupt` with native thread/turn IDs and waits for a queued native start before doing so. `RunExecutionService.test.ts` includes a Stop-versus-finalization-gap scenario. **Inferred:** publish stopping immediately after admitted Stop, keep it distinct from interrupted until a trustworthy terminal or recovery outcome, and fence queued dispatch when Stop wins. A terminal event racing Stop must not start a new queued Turn after the Stop has been accepted. If the process is lost, retire process-bound effects and recover the work/queue state; do not replay a deliberately stopped Turn.

**Read, important differences:** T3's `Orchestrator.ts` converts a late `steer_active` submission to a new Turn when the target has already completed, and a fresh user send can release a held queue. Its target lifecycle also describes interrupt/restart fallback steering. **Inferred ByteBite Code recommendation:** do neither silently: keep explicit steer tied to the active Turn, return a late/rejected or delivery-uncertain result with the draft recoverable, and resume a held queue only through an explicit user action. This preserves the owner's selected queue-versus-steer intent and the pause rule; the precise send/resume interaction still needs a draft spec.

**Read:** `ProviderTurnControlService.ts` rechecks that the target run/attempt and provider Turn still match, rejects a steer whose Turn has ended or whose live provider Session is gone, then delivers the persisted message to the adapter. `CodexAdapterV2.ts` requires an active native Turn and calls `turn/steer` with `threadId`, `expectedTurnId` and input. The expected ID protects against a completion/replacement race; an RPC transport failure alone does not reveal whether the provider applied the instruction. **Inferred:** a steer receipt needs pending/delivered/rejected/uncertain states, with the original Turn and message IDs, and no automatic conversion or blind resend after uncertainty.

**Observed, installed Codex 0.167.0:** one bounded stdio probe using `gpt-6-luna`/`medium` accepted a steer with the active `expectedTurnId` and returned that Turn ID; output incorporated the phrase but did not obey its requested placement. A different-thread Turn ID was rejected; a stale earlier Turn on the same thread was not tested. This is provider research, not ByteBite Code integration or capability acceptance. See [Codex controls findings](codex-controls-findings.md) for the mode, runtime policy, evidence and limits.

### Selections and provider limits

**Read:** `ProviderSessionTransitionPolicy.ts` compares continuation identity, instance, workspace, runtime mode and model selection. A provider-classified selection change can apply on the next Turn, require restart/resume, require a handoff, or be rejected; missing classification rejects. Interaction mode is applied on the next Turn. `packages/provider-core/src/server/selectionTransition.ts` calls Codex's model selection turn-scoped; `CodexAdapterV2.ts` builds `turn/start` from the chosen model, approval/sandbox policy and interaction mode. Its declared runtime-mode-switch capability and the transition policy's `restart_and_resume` on a changed runtime mode are different layers, not evidence that an in-flight Turn changes. `RuntimePolicy.ts` maps an unavailable stored runtime mode to Supervised for T3; ByteBite Code must not advertise that fallback as an equivalent native policy.

**Read, Codex:** T3's pinned adapter declares native interrupt and active steer supported and implements the wire calls above; it advertises model/runtime switching and structured planning. This is an adapter implementation claim, not verified acceptance by the installed CLI or ByteBite Code. The allowed model/options and exact native enforcement must be discovered for the selected version. **Read, Claude:** [Claude findings](claude-protocol-findings.md) are a separate investigation; active steering, mode-change timing and enforcement remain unknown here. **Inferred:** while working, show the active Turn's effective selection separately from any future selection, apply only an admitted native setting at its verified boundary, and preserve a queued message's captured model/options. Changing a future control must not rewrite the active Turn or an existing queue entry.

**Inferred implementation checks:** exercise completion versus Stop, completion versus steer, delete versus dispatch, repeated command/receipt after lost acknowledgement, provider start rejection versus uncertainty, restart with a held queue, changing selection after enqueue, and navigation while active. Assert the visible timeline, composer and Session list agree and that no duplicate provider start occurs; the existing mock cannot establish real process behavior.

**Read:** T3 lifecycle describes native steer and interrupt/restart fallback as different semantics; Stop holds queue and only a later terminal event closes work. [Plan](../archive/mock-first-m1-run.md) specifies accepted queue survives failure/Stop/restart paused and forbids automatically restarting deliberately stopped work. **Inferred:** a race between Stop, queue dispatch and provider terminal event needs serialization and an observable receipt; do not send queued work until its permitted transition. A rejected or uncertain steer must remain distinguishable from a confirmed instruction; do not silently convert it into a new Turn. Preserve accepted queue on dispatch failure and explain how to resume.

**Read:** T3 `docs/user/permission-modes.md` states modes have provider-specific enforcement and Claude can still ask in Full access. Inventory O8 requires only native-enforced modes and says equivalence is not established. **Read, Codex:** inventory P7 lists native steer in T3; ByteBite Code support for exact version and concurrent races needs verification. **Read, Claude:** native steer and effective permission/plan mode transitions need investigation. **Inferred:** show only capabilities actually supported, retain native mode semantics and report rejected changes; the precise timing of a change during work remains an owner/spec choice.

## ByteBite Code today

**Read:** `apps/desktop/src/components/composer/queued-messages.tsx` and composer fixtures provide visual pieces; [plan coverage](../archive/mock-first-m1-run.md#journey-board) lists Stop as connected and queue, paused state, captured settings and steer uncertainty as gaps. Fixture presence is not connected behavior.

## Proposed read model and actions

**Inferred:** active work ID/status and stop receipt; ordered queue entries with ID, text, attachments and immutable captured selection; queue pause reason and resume eligibility; current effective provider capability, model/options and modes, pending change and errors; composer draft keyed by Session. Actions queue/delete/resume, steer by active ID, stop, change selection/mode. Idempotent command receipts and transition ownership prevent duplicate sends; mock updates sidebar/timeline/composer together.

## Open choices

- **Inferred recommendation:** retain queue until explicit resume after Stop/failure/restart; advance automatically only on normal completion, as D-39 says. Exact interplay with automatic continuation needs the conversation-control spec.
- **Inferred recommendation:** distinguish a selected option for future Turns from effective active-work settings, and show rejected/uncertain updates. Exact provider mode mappings remain unverified and provisional.


## GEN-60 queue decision comparison

2026-11-16, read-only source inspection at verified T3 Code HEAD
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`; no reference app or tests were run.
Paths below are relative to `apps/server/src/orchestration-v2/`.

**Read:** T3 has a plan/commit/effect seam, not a generally pure decision core.
`Orchestrator.ts:13410–13440` prepares decisions through Effect services; message
handling reads projections (`:5719`), time (`:6262`), adapter capabilities
(`:6270–6288`) and checkpoint preparation (`:6316–6329`). Plan creation/commit
are separated at `:13913` and `:14033–14048`. `EventSink.ts:665–733` atomically
stores receipt, events, projection and outbox entries, then publishes after
commit. The pinned source already implements `EffectOutbox.ts`, although its
orchestration README still describes an outbox as later work.

**Read:** smaller input-only rules exist: `CommandPolicy.ts:92–179` resolves
message intent from a supplied projection, and `GuestShareDecider.ts:103–111`
accepts state, command and time and returns a Result. They demonstrate a useful
responsibility boundary without requiring the main Orchestrator to be pure.

**Read:** the queue is durable server state (`Orchestrator.ts:6352–6375`),
ordered by position/ordinal except for delegated completion priority
(`QueuedRunOrder.ts:12–31`). Stop holds queued work (`:11268–11289`), recovery
retains that hold (`ProviderRuntimeRecoveryService.ts:420–441`), and cancellation
requires an entry still be queued (`Orchestrator.ts:10143–10158`). T3's outbox
serializes provider effects per thread (`EffectOutbox.ts:313–350`). Answers are
persisted as resolved before response delivery (`Orchestrator.ts:9509–9517`,
`:9717–9731`; `RuntimeRequestService.ts:78–123`).

**Inference applied to GEN-60:** use explicit values, owned proposals and a
Result admission outcome; retain engine observation, revalidation, commit and
execution. Preserve ByteBite Code's FIFO, every-failure pause, explicit Resume,
provider-task cleanup fence and submitted-answer uncertainty. T3's automatic
hold release on fresh user send (`Orchestrator.ts:6217–6240`), failure exceptions
(`:1806–1848`) and durable outbox are not adopted. The Rust implementation is
independently written. The architecture boundary and its separately observed
checks live in [architecture](../architecture.md#queue-decision-boundary) and
[the journey record](../journeys.md#gen-60-queue-decision-boundary).
