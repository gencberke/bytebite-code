# Fork a Session and return its result

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/orchestration-v2/{ThreadForkService,Orchestrator,Adapters/CodexAdapterV2,Adapters/ClaudeAdapterV2}.ts` and `docs/orchestration-v2/thread-lineage-and-context-transfer.md`.

## Purpose

GEN-67 (O12) lets the user explore from a particular settled Turn, then bring the exploration back into the source conversation. The selected point describes conversation history. Files reflect the current workspace.

## Entities

A fork is a separately addressable Session. Its immutable lineage records the immediate source Session, selected Turn, native conversation and inclusive boundary, provider instance and workspace. It starts with its own empty queue, no active Turn and no pending requests. A return transfer identifies the fork, its selected settled endpoint, original base, direct source Session and eventual receiving Turn.

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| Source history | Fork at eligible boundary | Persist a linked idle Session and reveal it. No provider call yet. |
| Idle fork | First Send | Resolve the stored boundary on the original instance, create a distinct native conversation, bind it durably, then dispatch the child's message. |
| Resolving | Boundary rejected, source unavailable or first send cancelled | Show reason or cancellation. Preserve draft and lineage. A known allocated child handle stays associated with this fork. |
| Bound fork | Later Send or restart | Use ordinary continuation with the child's handle. |
| Settled fork | Bring back | Require a successfully provider-finished child endpoint and direct source with no active or queued work. Stage the fork's delta for the source's next explicit message. A newer endpoint from the same fork supersedes its pending transfer. Reject a competing fork's pending transfer. |
| Staged | Cancel before Send | Discard the pending transfer. Both histories remain readable. |
| Staged | Source Send | Record transfer and receiving Turn together. Include a labeled handoff covering the fork's work since its base with that message. Show the origin and delivery state in the source. |

## Commands and events

List eligible points for a Session. Create fork takes a request ID, Session and Turn. Report child ID and pinned point. Report resolution, rejection and native binding under the child ID. Stage return takes child ID and endpoint. Report source ID, transfer ID and base/end. Consume or cancel by transfer ID. Opening either lineage link changes selection only.

## Provider evidence and existing foundation

Codex CLI 0.172.0 contains the app-server checks for a persisted canonical `lastTurnId`. The local pre-M2 protocol capture's `ThreadForkParams.json` defines this as inclusive and rejects an in-progress boundary. T3 passes the native Turn ID to `thread/fork`. Persist that ID per eligible Turn. Do not estimate a boundary by counting visible messages.

Claude Code 2.1.330 advertises `--resume` and `--fork-session`. The installed binary also contains the hidden `--resume-session-at <message id>` option with inclusive chain semantics. T3 closes the live query and uses SDK `forkSession` with `upToMessageId`. Sphyrna uses stream-JSON. It needs a durable transcript message UUID at the Turn boundary, distinct from model message ID, input UUID and Session ID. Hidden option presence alone does not establish interoperability with fork, warm runtime or replay.

The registry, continuation and history already bind Sessions to provider directories and native handles. Neither adapter exposes a fork operation to the engine. Add per-point eligibility, immutable lineage, child binding, staged return and history actions. The adapter must establish an unchanged tip if it offers tip-only support. A tip that advanced before first send is no longer the selected point.

## Invariants

- Offer only settled points with proven native coverage on the owning instance. Empty, active and unmapped history have no action.
- After Turns A and B, fork at A and send C. The child sees A and C, the source sees A and B, and their native handles differ. Repeat after restart and with a later source Turn before child Send.
- Replaying the same request returns one child or transfer. A consumed return belongs to exactly one source Turn. No Git operation is part of either command.

## Failure modes

If allocation may have succeeded when the process died, reconcile an identifiable child before retry. If attribution is uncertain, expose that state and withhold automatic dispatch. A deleted source disables unresolved fork and return, while a bound child can continue independently. Resume a staged return after restart. If the source dispatch outcome is unknown, preserve its receiving Turn and use normal uncertain-delivery recovery.

## Differences from the reference

D-6 fixes the provider. O12 defers summary-based fork. T3's fallback for missing Codex references can revert a newly forked paginated thread. Sphyrna can omit unproven points under GEN-67. D-41 leaves workspace restoration outside this operation.

## Open questions

None for behavior. Provider verification gates the points offered. In particular, demonstrate that the Claude CLI branch excludes B and preserves the source before advertising an earlier boundary.

Research of 2026-12-06: [compaction and native fork](../reference/m2-compaction-and-fork-findings.md). Codex forks through an earlier Turn natively; Antigravity advertises fork, at the latest point as far as is known; the Claude check above is still unrun. No provider event records a per-Turn native boundary yet.
