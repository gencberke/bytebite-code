# Specs

One spec per engine or UI domain. A spec describes behavior precisely enough to implement and test without opening the reference repositories.

A spec is written only for a capability marked **keep** in `../reference/t3code-inventory.md`. Code that changes specified behavior updates the spec in the same change.

## Index

| Spec | Status | Covers |
| ---- | ------ | ------ |
| [Walking skeleton](walking-skeleton.md) | implemented | Step 3: in-memory Session/Turn lifecycle, streamed Items, fake provider process, Stop/failure, UI reconnection and actual-app acceptance. |
| [First Codex Turn](first-codex-turn.md) | implemented | Step 4: one real Codex coding Turn, workspace-write/on-request, file operations, live approvals and deterministic plus real-provider native acceptance. Delivery and all four review corrections accepted, including the concurrent-discovery follow-up. |
| [Durable history](durable-history.md) | implemented | First subset of step 5: completed-message storage, truthful crash recovery, ownership and non-destructive SQLite failure; no provider resume or subsequent message. |
| [Session foundation](session-foundation.md) | agreed | Roadmap package 1a: store, contracts and live stream for many Sessions and Turns, migration from the first schema, starting and selecting Sessions. |
| [Session continuation](session-continuation.md) | draft | Roadmap package 1b: follow-up messages and Codex resume after restart, reaping of lost runtimes, untested versions (D-28) and unsupported activity (D-29). Protocol points await the brief's investigation. |
| [Projects and Sessions](projects-and-sessions.md) | agreed | Roadmap group 2: Projects, Sessions with or without a Project, promotion, rename, pin, unread, delete and the Project view. |

Status is one of: `draft` (being written), `agreed` (owner accepted, ready to implement), `implemented` (code and tests match).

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
