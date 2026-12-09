# Specs

One spec per engine or UI domain. A spec describes behavior precisely enough to implement and test without opening the reference repositories.

A spec is written only for a capability marked **keep** in [t3code-inventory.md](../reference/t3code-inventory.md). Code that changes specified behavior updates the spec in the same change.

## Index

Implemented identifies a domain with an accepted implementation baseline, not a fresh run of later working-tree edits; [testing](../testing.md) records evidence and limits.

| Spec | Status | Covers |
| ---- | ------ | ------ |
| [Session lifecycle](session-lifecycle.md) | implemented | Multi-Session commands, live detail, sequencing, settlement and recovery; A/N obligations. |
| [Codex](codex.md) | implemented | Setup, protocol, approvals, version policy and C/L obligations. |
| [Claude Code](claude-code.md) | agreed (D-44). See [GEN-15](https://linear.app/gencberke/issue/GEN-15) for integration and [GEN-29](https://linear.app/gencberke/issue/GEN-29) for installed acceptance. | Native CLI over stream-JSON with stdio approvals, runtime reuse across compatible Turns in a Session (D-64), runtime modes and capability limits. |
| [Antigravity](antigravity.md) | agreed; first slice implemented, checked against the installed CLI and accepted on 2026-12-05 ([GEN-287](https://linear.app/gencberke/issue/GEN-287)) | `agy acp` over the Agent Client Protocol with a shared ACP client, approvals, questions as forms, Stop, resume through `session/load` and runtime modes. |
| [OpenCode](opencode.md) | agreed; the ACP client additions, the adapter's checks, its Turns (launch per mode, approvals, questions, Stop and resume, Turn usage, scripted and live) and efforts learned from Sessions are on `main`, and the real app registers it; subagents, the slash menu list and the agent endpoint are not built. It is in M2 and its questions are settled (D-74, [GEN-302](https://linear.app/gencberke/issue/GEN-302)) | `opencode acp` on the shared ACP client, permission rules behind the runtime modes, questions as forms, Stop and resume through `session/load`. |
| [Provider usage limits](usage-limits.md) | agreed; engine and adapters implemented ([GEN-202](https://linear.app/gencberke/issue/GEN-202)), popover built ([GEN-113](https://linear.app/gencberke/issue/GEN-113)) | Codex and Claude Code plan usage windows, plan, reset times, refresh triggers and live updates. |
| [Usage history](usage-history.md) | agreed. Delivery results are in [GEN-209](https://linear.app/gencberke/issue/GEN-209) and [GEN-210](https://linear.app/gencberke/issue/GEN-210). | Token use and estimated API-equivalent cost by period, provider, day and model from Codex and Claude Code session history. |
| [Turn progress](turn-progress.md) | draft, engine and adapters implemented | Proposed Plans, task progress, provider-reported Turn usage and latest context. |
| [Message attachments](message-attachments.md) | implemented | Pick, drop, paste, preparation, message ownership, queued inputs and saved previews. Includes the accepted physical Finder drop (GEN-143). |
| [Durable history](durable-history.md) | implemented | Completed content, transactions, migration and H obligations. Accepted at schema v4; the current source is schema v12. |
| [Settings storage](settings-storage.md) | implemented for connected settings | Schema v5 settings table, key-agnostic read/write seam and saved desktop preferences. |
| [Editor links](editor-links.md) | implemented | Saved editor choice, Session file resolution and failure feedback. The native case covers System open and Retry. Installed VS Code and Cursor positioning remains unverified. |
| [Local error log](local-error-log.md) | implemented | Classified application errors, bounded on-device retention and the General settings viewer, including native Retry and focus restoration. |
| [Provider registry](provider-registry.md) | implemented in the engine | Built-in and named instances, directory-bound continuation and runtime ownership. |
| [Passive provider checks](provider-checks.md) | implemented for passive checks | Startup, workspace, Retry and instance fencing for built-in and named Codex and Claude instances. Installed checks cover readiness. |
| [Session continuation](session-continuation.md) | implemented | Fresh-runtime resume, ownership recovery and T/LT obligations. |
| [Provider runtime lifetime and background tasks](provider-runtime-lifetime.md) | agreed (D-64). Delivery and acceptance links are on [GEN-245](https://linear.app/gencberke/issue/GEN-245). | A runtime that outlives its Turn, attachments, live settings, background tasks with output and Stop, and provider-origin Turns. D-64 supersedes D-31. |
| [Queued messages](queued-messages-draft.md) | implemented | FIFO, automatic holds, restart, Resume, captured next-message settings, Codex Default steering and editing a waiting message (GEN-293). Reordering stays out of scope (D-39). |
| [Question Requests](question-requests-draft.md) | implemented for supported blocking Codex and Claude questions | Question shapes, Answer and Stop, answer correlation, and uncertain delivery. |
| [Git capture](git-capture.md) | draft, provisional standalone foundation | Repository detection, capture and diff; not connected to Turn settlement or Revert. |
| [Changed files per Turn](turn-changes.md) | agreed; built in the engine and the timeline ([GEN-251](https://linear.app/gencberke/issue/GEN-251)) | Checkpoint boundaries, shared-worktree overlap, durable file and line totals, and opening current Changes (GEN-251). |
| [Current workspace Changes](workspace-changes.md) | implemented for the accepted panel scope | Read-only staged/unstaged/untracked Git query, Pierre panel and refresh/retry/copy. The owner accepted the scoped panel on 2026-11-15 and the redesigned fixture/app pairs on 2026-11-20. |
| [Branch switching](branch-switching.md) | implemented (D-65, [GEN-263](https://linear.app/gencberke/issue/GEN-263)) | Local branch list, switch and create from the composer, shared-folder confirmation and the New session first-message switch. |
| [Workspace files](workspace-files.md) | draft | Per-Session side panel tabs, the workspace tree, bounded read-only file previews and conversation file-link routing (GEN-253, GEN-85). |
| [Projects and Sessions](projects-and-sessions.md) | agreed for managed launch | Project and Session organization, managed workspaces, separate title model and PJ obligations. |
| [Paged history](paged-history.md) | implemented for the accepted history foundation | Bounded reads, complete retained content, Retry and reading position, accepted in scope on 2026-11-15 ([GEN-11](https://linear.app/gencberke/issue/GEN-11)). The spec records fixture and physical verification limits. |
| [Paged history contract](paged-history-contract.md) | implemented for the accepted history foundation | Generated engine–UI wire, bounded pages and text ranges, event reconciliation and read errors. |
| [Session fork](session-fork.md) | draft, revised from the findings on 2026-12-07; four open questions and four probes before building, M2 ([GEN-67](https://linear.app/gencberke/issue/GEN-67)) | Fork points per provider and their native boundaries, the unsent fork with inherited history, first-Send resolution, Bring back with its handoff and budget, and refusals around Stop, restart, archive, worktrees and the agent endpoint. |
| [Provider subagents](provider-subagents.md) | draft, M2 ([GEN-68](https://linear.app/gencberke/issue/GEN-68)); six open questions with recommendations, built as recommended unless decided otherwise | Codex, Claude Code and Antigravity subagents as children in the parent Session's conversation, live and saved, without settling the parent Turn. |
| [Session delegation and communication](session-delegation.md) | agreed, M2; the agent endpoint is built ([GEN-300](https://linear.app/gencberke/issue/GEN-300)); delegation and messages revised from T3 Code on 2026-12-07, the owner's six answers written in the same day, with a [build plan](../plans/session-delegation.md) ([GEN-69](https://linear.app/gencberke/issue/GEN-69), [GEN-301](https://linear.app/gencberke/issue/GEN-301)) | The agent endpoint and Session credential; `delegate`, `send_message`, `task_status`, `task_cancel`, `task_answer` and `task_wait`; the delegated task, its child Session and child entry in the parent's chat; result delivery once across Stop, Quit and restart; messages with receipts and senders; ceilings, limits and provider differences. |
| [Session worktrees](session-worktrees.md) | draft; built with the recommendations under its open questions, owner review pending, M2 ([GEN-74](https://linear.app/gencberke/issue/GEN-74)) | Launch in the current checkout, an existing linked worktree or a new one, and the removal choice. |
| [Window close and Quit](window-close-and-quit.md) | draft, built and verified natively; owner review pending, M2 ([GEN-76](https://linear.app/gencberke/issue/GEN-76)) | Closing the last window while work continues, reopening, and explicit Quit. |
| [Limit recovery](limit-recovery.md) | draft, built with recommendations, owner review pending, M2 ([GEN-72](https://linear.app/gencberke/issue/GEN-72)) | A Turn stopped by a usage limit, its reported reset, and manual or automatic resume. |
| [Idle compaction](idle-compaction.md) | slices 1–4 built: `/compact` on Codex, Claude Code and Antigravity, the notice, When you return and the setting; Before the cache expires, native and live cases not built, M2 ([GEN-73](https://linear.app/gencberke/issue/GEN-73)) | Compaction as one Turn on Codex, Claude Code and Antigravity, `/compact`, When you return and Before the cache expires, eligibility, queue, Stop and limits, and silence in the shell. |
| [Resource usage and Keep awake](resource-usage-and-keep-awake.md) | draft, no open question; both built 2026-12-08 with the owner's variant A, native cases not run; M2 ([GEN-44](https://linear.app/gencberke/issue/GEN-44)) | CPU and memory per Session and shared runtime in the status bar, sampling only while shown, and the On, Agent and Off modes with their sleep assertion. |
| [Activity view](activity-view.md) | draft, connected in the app; owner review pending ([GEN-77](https://linear.app/gencberke/issue/GEN-77)) | The sidebar's Activity grouping by urgency and recency beside the Projects view, and the saved view and order. |
| [Notifications](notifications.md) | agreed, built ([GEN-41](https://linear.app/gencberke/issue/GEN-41)); Settings states pending owner review | macOS alerts while the app is in the background for completed, failed or limited work and waiting approvals or questions; permission, refusal, the Dock badge and opening the Session. |
| [Session archive](session-archive.md) | draft, connected in the app; owner review pending, M2 ([GEN-45](https://linear.app/gencberke/issue/GEN-45)) | Manual and automatic archive, restore, and what stays in history. |
| [Slash menu](slash-menu.md) | draft, M2; eight open questions wait for the owner ([GEN-75](https://linear.app/gencberke/issue/GEN-75), [GEN-46](https://linear.app/gencberke/issue/GEN-46)) | The provider's own commands and Skills in one composer menu (D-71): where each provider's list comes from and how it stays current, the Codex operation table, hidden Claude names, Skill pills and their dispatch, queued and saved selections, and loading, empty, failed and unsupported states. |

Original package-era [walking skeleton](../archive/specs/walking-skeleton.md), [first Codex Turn](../archive/specs/first-codex-turn.md), [durable history](../archive/specs/durable-history.md) and [Session foundation](../archive/specs/session-foundation.md) are historical records, not current specifications.

Status is `draft` (being written), `agreed` (settled and ready to implement: the behavior follows T3 Code under D-50 or the owner accepted it, and no open question remains), or `implemented` (required acceptance was observed for the recorded baseline; later changes still need their affected checks).

## Template

```markdown
# <Domain>

Status: draft | agreed | implemented
Upstream reference (read-only): <reference repo> at <commit>, <paths in that repo>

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
