# Specs

One spec per engine or UI domain. A spec describes behavior precisely enough to implement and test without opening the reference repositories.

A spec is written only for a capability marked **keep** in [t3code-inventory.md](../reference/t3code-inventory.md). Code that changes specified behavior updates the spec in the same change.

## Index

Implemented identifies a domain with an accepted implementation baseline, not a fresh run of later working-tree edits; [testing](../testing.md) records evidence and limits.

| Spec | Status | Covers |
| ---- | ------ | ------ |
| [Session lifecycle](session-lifecycle.md) | implemented | Multi-Session commands, live detail, sequencing, settlement and recovery; A/N obligations. |
| [Codex](codex.md) | implemented | Setup, protocol, approvals, version policy and C/L obligations. |
| [Claude Code](claude-code.md) | agreed (D-44); built and connected, owner acceptance pending ([GEN-15](https://linear.app/gencberke/issue/GEN-15)) | Native CLI over stream-JSON with stdio approvals, one runtime per Turn, verification order, runtime modes and capability table. |
| [Turn progress](turn-progress.md) | draft, engine and adapters implemented | Proposed Plans, task progress, provider-reported Turn usage and latest context. |
| [Message attachments](message-attachments.md) | agreed; engine scope | Preparation, original bytes and message ownership, queued inputs, and native provider blocks. |
| [Durable history](durable-history.md) | implemented | Completed content, transactions, migration and H obligations. Accepted at schema v4; the current source is schema v9. |
| [Settings storage](settings-storage.md) | draft, provisional engine foundation | Schema v5 settings table and key-agnostic read/write seam. Appearance is connected. Session view and editor have typed saved values. |
| [Editor links](editor-links.md) | draft, host operation implemented | Saved editor choice, Session file resolution, positioned launch and failure feedback. |
| [Local error log](local-error-log.md) | draft, recorder and host read built | Classified application errors, bounded on-device retention and the Settings read action. |
| [Provider registry](provider-registry.md) | draft, provisional engine foundation | Instance-keyed routing, capability data and schema v6 runtime ownership; no instance management UI. |
| [Passive provider checks](provider-checks.md) | draft, provisional engine foundation | Startup, workspace, retry, instance fencing and check failures, connected for Codex and Claude; rechecking when provider settings change remains open. |
| [Session continuation](session-continuation.md) | implemented | Fresh-runtime resume, ownership recovery and T/LT obligations. |
| [Queued messages](queued-messages-draft.md) | draft; add, remove, resume and dispatch are built and connected | FIFO, automatic holds, restart and dispatch failure. The desktop offers Resume for held work (D-51). Editing and reordering are outside M1 (D-39). |
| [Question Requests](question-requests-draft.md) | draft; answering is built for Codex and Claude | Question shapes, answer correlation, cancellation and uncertainty. Cancelling one question is not built. |
| [Git capture](git-capture.md) | draft, provisional standalone foundation | Repository detection, capture and diff; not connected to Turn settlement or Revert. |
| [Current workspace Changes](workspace-changes.md) | draft; connected source and selected native flow verified | Read-only staged/unstaged/untracked Git query, Pierre panel and refresh/retry/copy. The owner accepted the panel in scope on 2026-11-15; no Turn/checkpoint scope or Git write. |
| [Projects and Sessions](projects-and-sessions.md) | implemented, except starting a Session without a folder ([GEN-18](https://linear.app/gencberke/issue/GEN-18)) | Project and Session organization and PJ obligations. |
| [Paged history](paged-history.md) | draft; built and verified in the real app, accepted by the owner in scope on 2026-11-15 ([GEN-11](https://linear.app/gencberke/issue/GEN-11)) | [Completion evidence](../journeys.md#a4-foundation-completion) records all 15 native PH1–PH9 cases, bounded real-store reads and measured cache/RSS/CPU limits. Fixture identity, physical-input/motion timing and owner acceptance remain open under the [recovery plan](../archive/architecture-recovery-2026-11-15.md). |

Original package-era [walking skeleton](../archive/specs/walking-skeleton.md), [first Codex Turn](../archive/specs/first-codex-turn.md), [durable history](../archive/specs/durable-history.md) and [Session foundation](../archive/specs/session-foundation.md) are historical records, not current specifications.

Status is `draft` (being written), `agreed` (settled and ready to implement: the behavior follows T3 Code under D-50 or the owner accepted it, and no open question remains), or `implemented` (required acceptance was observed for the recorded baseline; later changes still need their affected checks).

## Template

```markdown
# <Domain>

Status: draft | agreed | implemented
Source: <reference repo> at <commit>, <paths read>

## Purpose
What this domain is responsible for, in two or three sentences, and what it is not.

## Entities
Each entity: identity, owner, fields that matter, lifecycle states.

## States and transitions
A table of state, trigger, next state, side effects. Include failure and cancel paths.

## Commands and events
What can be asked of this domain and what it reports, with payloads.

## Invariants
Statements that must always hold. Each one should be checkable by a test.

## Failure modes
What can go wrong (process dies, malformed output, restart mid-turn) and the required behavior.

## Differences from the reference
What we deliberately do differently or leave out, and why.

## Open questions
Decisions the owner still has to make.
```

Write specs in language-neutral terms. No Effect, TypeScript or Rust idioms in the behavior sections.
