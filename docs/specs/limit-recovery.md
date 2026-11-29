# Resume after a provider usage limit

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/orchestration-v2/UsageLimitRecoveryWorker.ts`, `packages/contracts/src/settings.ts`.

## Purpose

GEN-76 / GEN-72 (O16) lets a user continue a limited Session manually or after its provider-reported reset. Existing [plan readings](usage-limits.md) describe accounts. The adapters and engine still need a distinct, durable cause on the failed Turn.

## Entities

A recovery belongs to the Session, provider instance, failed Turn and optional reset instant from that failure. It records arm, cancellation and continuation receipt. Global automatic limit resume defaults off independently of restart continuation.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Running | Provider identifies an exhausted allowance | Settle failed, mark limited, hold FIFO. Show the reason and local reset time when supplied. |
| Limited | Auto enabled and valid reset after the failure | Arm once for that instant. Without a usable reset offer manual Resume only. |
| Armed | Due or Resume now | Recheck latest Turn, ownership, auto setting for timed delivery, workspace admission, pending Requests and archive. Atomically claim one continuation. |
| Limited or armed | Manual Resume | Use the same claim, including with no reset. Dispatch a new follow-up asking to continue where the Turn left off. |
| Armed | Cancel, disable auto, Stop or newer Turn | Invalidate the arm. Old wakes cannot dispatch. |
| Claimed | Accepted or again limited | Keep original failure in history. New failure gets its own recovery identity and needs a fresh future reset to arm. |

## Commands and events

Report limit(Session, Turn, instance, reason, reset?). Read status, Resume and Cancel identify the failed Turn. Publish recovery changes in the snapshot and event stream. Use the normal continuation route with the same provider conversation and settings. Do not replay the original prompt or consume a queued message as the retry.

## Invariants

Timer, manual click and restart for one claim create at most one follow-up. Restoring an existing arm rechecks eligibility. Never newly arm a reset more than 24 hours overdue. A past-at-failure reset cannot cause a loop. Ordinary context overflow, transient transport failure and a full plan meter alone cannot mark a Session limited.

## Failure modes

An unparseable or missing reset leaves Resume available. An unavailable workspace or provider reports the obstacle without losing the offer. Unknown delivery after a crash requires reconciliation or explicit user action. Preserve previously held queued messages under [queue rules](queued-messages-draft.md).

## Differences from the reference

The reference also offers separately configurable snoozing. O16 commits to reset and continuation. The ten-second restart countdown covers process interruption and does not supply a quota reset.

## Open questions

None for the specified recovery flow.
