# Compact an idle provider conversation

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/orchestration-v2/IdleCompaction.ts`, `apps/server/src/orchestration-v2/IdleCompactionService.ts`, `packages/shared/src/claudeCompaction.ts`, `packages/contracts/src/settings.ts`.

## Purpose

GEN-76 / GEN-73 (O17) reduces the provider context of an idle Session while preserving the complete local conversation. Current runtime ownership and Turn usage provide the Session and usage inputs. The engine lacks a due-time reservation and timeline outcome.

## Entities

One candidate belongs to the latest completed ordinary Turn and its provider conversation. Eligibility requires the same available instance, a continuable Session, and no active Turn, accepted queue, pending Request or live background task. An operation records its identity and terminal outcome.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Idle, opted in | Latest Claude usage reports at least 200,000 used tokens and a known future prompt-cache expiry | Schedule for two minutes before expiry. If already inside the window, evaluate now. |
| Scheduled | New work, settings change, archive, or expiry | Discard an ineligible candidate. A newer Turn supplies its own candidate. |
| Due | Recheck eligibility and claim workspace | Start one provider compaction. A released quiet attachment may resume the same conversation within the window. |
| Compacting | Ordinary Send | Retain input through normal queue admission. Never steer user prose into compaction. Stop requests cancellation. |
| Compacting | Provider confirms completion, fails or acknowledges Stop | Record compacted, failed or interrupted respectively. Release reservation. Only normal completion may advance a ready queue. |

## Commands and events

Configure idle compaction (off by default for scheduled work). Report context(Session, Turn, tokens, expiry?). Start compaction(Session, ordinary Turn) and publish one timeline item with its lifecycle. Claude uses `/compact` and provider completion evidence. An ordinary successful prompt response alone is insufficient.

## Invariants

A maintenance operation never schedules itself. Missing cache expiry skips scheduling. No local message, attachment or history page is replaced with a provider summary. A racing Send either prevents dispatch or remains accepted exactly once.

## Failure modes

Record interrupted for an in-flight operation lost on restart. Re-evaluate undelivered candidates against the present clock. If cancellation is uncertain, fence the runtime before dispatching new work. Surface provider refusal and avoid retrying during the same idle spell.

## Differences from the reference

T3's scheduled path is Claude-specific. Codex 0.172.0 exposes `thread/compact/start`, but that does not supply a cache-expiry scheduling rule. Claude cache-write TTL evidence still needs adapter mapping. The upstream default resolves to compact-on-return, with scheduling before cache expiry opt-in. Compact-on-return is a separate trigger outside the automatic idle operation described here.

## Open questions

The owner decided on 2026-12-06 (D-71) that idle compaction is tried on Codex, Claude Code and Antigravity, not on Claude Code alone. Open for the research in [GEN-73](https://linear.app/gencberke/issue/GEN-73): which idle trigger Codex gets, since `thread/compact/start` exists but no cache-expiry rule does, and whether Antigravity can compact over ACP at all, which is not yet examined.

From the [research](../reference/m2-compaction-and-fork-findings.md) of 2026-12-06: Claude Code 2.1.330 contains its own idle compaction setting, reported as on by default. Should the app run its own rule for Claude Code at all? Recommend first probing whether Claude's runs in the print mode the adapter uses; if it does, show its result and add no second rule. Antigravity lists `/compact`, but whether it compacts over ACP is unprobed, and T3 Code switches compaction off for it.
