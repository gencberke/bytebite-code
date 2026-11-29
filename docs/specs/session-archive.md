# Archive and restore Sessions

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/orchestration-v2/ThreadSettlementService.ts`, `packages/contracts/src/settings.ts`.

## Purpose

GEN-77 / GEN-45 (O20) removes inactive Sessions from ordinary lists and lets the user restore their history. The Session menu has an optional Archive action in its fixture. The existing engine organization and durable history provide identity and storage. Archive needs its own persisted state, query and restore entry.

## Entities

Each Session has an optional archive time, manual or inactivity reason and last restore time. Existing Sessions migrate as unarchived. One global preference selects Off or a whole number of days from 1 to 90. Work eligibility and visibility use the same committed archive state.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Unarchived | Archive from Session menu | Recheck eligibility, record archive and remove from active lists. A pinned Session may still be archived manually. If selected, navigate to an available Session or the existing empty state. |
| Unarchived | Inactivity exceeds configured interval | Skip pinned Sessions, as upstream does. Use the same guarded operation. Measure from the latest user message, Turn request/start/settlement or restore, falling back to creation. Compare elapsed 24-hour days. |
| Busy or actionable | Manual action or inactivity scan | Explain the blocker for manual actions and skip automatic archive. Do not interrupt a Turn, Request, live task, accepted queue or armed recovery. |
| Archived | Open archive list | Show title, Project and archive time, newest archived first. History remains readable. Restore before sending. |
| Archived | Restore | Clear archive state and reset the inactivity anchor. Return the original Session to both sidebar projections. Resuming a provider remains an explicit subsequent action. |
| Pending action | Dismiss menu or abandon action before submission | Leave membership and selection intact. |

## Commands and events

Archive(Session ID), Restore(Session ID), List archived(cursor), Set inactivity period(days or off). Publish membership change after durable commit. Recheck due Sessions at startup, due time and settings changes. Detach quiet runtime ownership after archive through the existing release path.

## Invariants

Archive and restore are idempotent across restart. Preserve Project, pin, provider continuation, messages, attachments and workspace files. A race with Send commits either work on a visible Session or archive with Send refused. No intermediate state accepts hidden work.

## Failure modes

A failed write leaves the previous membership visible and retryable. A failed quiet-runtime release stays tracked for cleanup. A missed sweep catches up after startup using current policy. A restore cannot immediately archive again on yesterday's activity.

## Differences from the reference

T3 distinguishes automatic settlement from an explicit archive. GEN-45 requires automatic archive. PR merge triggers, retention and deletion are deferred.

## Open questions

Which initial policy and restore entry should ship? Recommend Off, with seven days prefilled on enable, and an Archived Sessions entry in General Settings. It makes automatic hiding opt-in and gives restore a stable home.
