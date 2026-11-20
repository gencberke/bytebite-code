# What the UI needs from the engine

This is the data and capability needs list for UI composites. What each surface looks like is in [surfaces](surfaces.md) and the [style guide](STYLEGUIDE.md); the connected scope and parity evidence are in [the checkpoint](ui-implementation-checkpoint.md); open work is tracked in Linear ([tracking](../workflows/tracking.md)). The engine track checks these needs when writing a spec or contract; the UI track updates them as surfaces change.

It is a list of needs, not a contract. Contracts are Rust types in the contracts crate and their TypeScript is generated ([architecture.md](../architecture.md), "UI and engine seam"). Each surface's view types are in its `apps/desktop/src/components/<feature>/<feature>-view.ts`; a mapping module turns contracts into those view types (roadmap U3). The engine does not have to match the view types field by field. Formatting (relative times, sizes, "2m") stays on the UI side unless a row says otherwise.

Ids in brackets are rows in [t3code-inventory.md](../reference/t3code-inventory.md). M1 to M3 are the milestones in [roadmap.md](../roadmap.md).

## How to use this file

- **Engine track:** when a spec or a contract covers a surface below, check it against the row. A need the spec rejects or changes goes back to the owner or the UI track, not silently dropped.
- **UI track:** when a composite needs something new from the engine, add it here in the same change. When a need is met by a contract, link the contract and keep the row until the surface is wired.
- **States marked placeholder** come from samples, not a spec. The spec decides them; the UI follows ([architecture.md](../architecture.md), "States must agree").

## Sessions and the sidebar

`components/session-list/`. [O2, O4, R3] M1; the activity view is M2.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Session list | Per session: id, title, project, worktree name (a plain branch is not shown in rows), model, provider instance, last activity time, unread, child count, state, the latest turn's text. | Real sidebar summary/selection is wired; Project membership, pins and unread are wired by Group 2; the latest turn's text has no engine source yet ([GEN-123](https://linear.app/gencberke/issue/GEN-123)); worktree/child management and activity cards remain later. |
| Session state | One of working, needs approval, needs answer, done, failed, error, delivery unconfirmed, idle. | Working, needs approval, needs answer, done, failed and idle are wired from the agreed lifecycle. Error and delivery-unconfirmed states and activity sorting remain later. |
| Latest turn line | One line on a row and an Activity card: the latest turn, or why the Session needs the user. The UI shortens it from the right by the child count, worktree mark, model and mark. | The engine or the mapping may cut it. No engine source yet ([GEN-123](https://linear.app/gencberke/issue/GEN-123)). |
| Pinning, unread, rename, archive, delete | Rename/pin/read/delete commands are wired. Archive and optional worktree removal remain later. | Group 2 deletes Sphyrna history only, preserving workspace files and provider history. Generated titles remain X13. |
| Projects | Id, name, color from the fixed project palette, initials. | Color and initials can be UI-derived if the engine has no field for them. |
| Fork | A command from a session, optionally from a point in it. | Orchestration, "Fork". |
| Live updates | Changes to any of the above arrive as events, without a reload. [O18] | Snapshot-plus-sequence subscription. A4 supplies an acceptance-only receiver pause that causes actual broadcast lag and the normal resyncRequired path. The [assembled regression](../journeys.md#a4-foundation-completion) covers streaming, nested open output/anchors, current controls and stale selection/removal reads. The hook does not fabricate domain events; production behavior is unchanged by its absence. |

## Session timeline

`components/session-timeline/`. [O3, O18, C2, P15, X20, X21] M1.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Turns | Per turn: its user message, Items in order, status (working, stopping, completed, interrupted, failed), duration, model and reported usage coverage. | The settled Turn bar shows complete, partial or unavailable usage. A real Finalizing state needs an explicit provider phase. |
| User message | Text, attachments, time, delivery: sending, sent or failed. | |
| Assistant message | Markdown text, streamed while it arrives. | The UI fades in words. Streaming text is live-only until explicit Item completion; completed content is saved under D-24 and [durable-history.md](../specs/durable-history.md). |
| Reasoning | Text and a label such as "Thought for 12s", when the provider shares it. | Shown hidden, folded or open by the X20 setting, which is UI-side. |
| Tool calls | Per call: kind (command, read, list, search, edit, web, mcp, other), verb, target, status (running, succeeded, failed, interrupted, declined, outcome unconfirmed), exit code, duration, command, output. Consecutive calls group into a run with a summary sentence. | Connected mapping groups adjacent calls and keeps per-Item streaming subscriptions; parity evidence is in [ui-implementation-checkpoint.md](ui-implementation-checkpoint.md). |
| File changes | Provider-reported file Items with counts and hunks; current workspace Changes comes from its own query. | D-43 does not require a per-Turn rollup; provider cards do not prove the complete workspace diff. |
| Tasks and plans | A task list (pending, in progress, done) and a plan in markdown, when the provider sends them. | Session control supplies the running dock; paged Turn progress supplies saved task lists. Plans stay Items. |
| Notices | Model change, provider error with raw details, interrupted turn. | |
| Interrupted turn | Whether the turn can continue, and with the auto-continue setting on, the time it will continue. | Answer 19, O10. The engine continues; the notice only counts down. |
| File references | Nothing extra: references are parsed from the reply's markdown. Opening one is a command, open file at line in the preferred editor. | CL11, X21; needs the shell. |

A failed Turn can include one bounded provider process excerpt. The outcome
notice keeps it under Details and saved history retains it with its Turn.

## Requests

`components/session-requests/`. [O7, O8, D-7] M1.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Approval | Title, subject (command, path or connector), reason, access scope, details, option references and consequence details. | Wired for bounded Codex command/file/permission and MCP connector approvals. Retain native option ids/order when supplied; decision variants use stable references mapped to exact native payloads. |
| Question | One or more questions: prompt, options with descriptions, multi-select, free text allowed, optional. | |
| Answer | A command with the chosen option ids and free text per question. | |
| Receipt | After it settles: resolved, cancelled or expired, with the answers worded, and the time it settled. | "No longer answerable" for expired (answer 5). The approval contract has no settle time, so connected receipts omit the time the design shows. |
| Plan result | Durable Plan content and an explicit next-message mode choice. | Claude ExitPlanMode proposes a plan but cannot change the accepted Turn; implementation starts on a user-selected later Turn. |

## Composer

`components/composer/`. [O3, O5, O6, O11, O21, P15, P18] M1; skills (P18) are M2.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Turn state | idle, working or stopping, for the send button and Esc. | |
| Send, queue, steer, stop | Commands. Steering needs the provider's capability; without it Mod+Enter is not offered. | Capabilities, never a driver name. |
| Queued messages | List with id and text; steer one now, delete one. | Editing and reordering wait ([GEN-19](https://linear.app/gencberke/issue/GEN-19)). |
| Runtime mode | Provider-native choices, descriptions, warnings and selected next-message mode. | Connected for Codex and Claude, including Full access. Active and queued messages retain accepted modes. |
| Plan mode | Catalog support and next-message Plan selection. | Connected. Claude Plan overrides its effective permission while retaining the execution choice; Codex Plan keeps the selected sandbox. Durable plan cards remain visible in folded history. |
| Models | Per provider instance: models with label, description, effort levels (with the default), fast mode support, and other session options (select or toggle). | Connected draft uses the two-step picker: model, then effort. Saved Sessions show frozen configuration under the current spec; in-Session switching remains later work. The setup contract carries no model description, so connected picker rows show labels only. |
| Context usage | Latest Turn context used in tokens and its window size when reported. | The composer shows the known count. It shows a percentage only with a reported window size (P15). |
| Attachments | Accept images and files; per attachment a status (pending, ready, unavailable) and a preview for images. | O21. |
| Skills | The provider's skills: id, token ("/code-review"), label, description, scope; and a loading state. | P18. Sphyrna's own `/` commands are not chosen yet. |

## New session

`components/new-session/`. [O2, O24, P2, G2] M1; worktrees (G2) are M2.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Project or managed workspace | For the picker; adding a Project uses the system folder dialog. The managed target uses an empty draft path and no Project. | The managed workspace is allocated on first send. The saved workspace path is shown in the projectless Session. |
| Provider instances | Id, provider, name when there are several, and why one cannot start a session now ("Not signed in"). | Installed Codex and Claude availability/auth/model catalogs and draft selection are wired; checks and compatibility notices follow the instance, and saved Sessions retain it. Account/instance management remains later work. |
| Git checkout | For the chosen folder: whether it is Git, the checked-out branch, local branches, existing worktrees with name and branch. | Answer 19: a new worktree starts from a chosen branch. |
| Start | A reusable draft carrying the Project or managed target and provider instance, with a command for the first message. | StartSession takes the current target and provider from the draft and saves the workspace path with the first Turn. Worktree choices remain later. |

## Changes panel

`components/changes-panel/`. D-43 selects current uncommitted workspace Changes
for the first real view. C3 exact Revert remains deferred beyond M1 (D-41).

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Scope | Current uncommitted workspace state, including external edits. | No Turn selector, checkpoint comparison or authorship claim. |
| Files | Path, layer, change kind, counts and complete raw patch; staged/unstaged/nonignored untracked state and large/binary/conflict availability. | Connected via the [bounded workspace query](../specs/workspace-changes.md); independent layer+path identities preserve staged/unstaged cancellation. The old mock checkpoint source is separate. |
| States | ready/clean, loading, error/retry, no Git and unavailable. | Selected native states verified; pending fixture/owner acceptance. Keep Sessions usable; Git initialization/branch actions are later (D-43). |
| Revert | A command per turn scope. | Deferred beyond M1 (D-41); retained design need, not a current integration requirement. |

## Session search

`components/session-search/`. [O19] M3.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Recent sessions | For an empty query. | |
| Results | Sessions whose title matches, with match ranges; messages that match, with message id, author, a short snippet cut around the match and its ranges. | The UI does no filtering. |
| Open at a message | Opening a message result scrolls the session to that message. | |

## Status bar

`components/status-bar/`. Answer 15. The status bar is icons only; the real app shows only the icons it can back, today Settings.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Resource usage | CPU and memory of Sphyrna and the provider processes it runs, in total and per live session. | X16, moved from M3 to M2 by D-39; measurement still needs a spec. |
| Usage | Per provider: plan and its usage limits (a 5-hour and a weekly window), the used share and when each resets. | Pending design; no engine source ([GEN-113](https://linear.app/gencberke/issue/GEN-113)). |
| Keep computer awake | Mode (on, agent, off) and whether it is active now; setting the mode. | R7/M2 (D-39); needs a shell/engine capability and lifecycle spec. |
| Provider updates | Per provider instance: installed and newest version; whether Sphyrna can run the update or only the command the user runs (`brew upgrade --cask codex`); the update's state (available, running, finished, failed, still on the old version after updating) with the installer's latest line while it runs and its output after a failure; an update action for every updatable instance, a retry, and dismissing a failed or still-outdated notice. Sending to an instance is refused while its update runs. | P6, M1 (D-54, [GEN-80](https://linear.app/gencberke/issue/GEN-80)). Designed and owner approved in [GEN-137](https://linear.app/gencberke/issue/GEN-137): `ProviderUpdateIndicator` and the provider row's update block. |

## Settings

`components/settings/`. [X20, D-11, O10, R6, P2, P4, P6] Spread over M1 to M3, per row in the roadmap.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Stored settings | Sidebar view and activity order, keep running when the window closes, auto-continue, theme, color theme, motion, transparency (sidebar, conversation and Glass composer switches, an amount and a material), each Session's side panel (`sidePanels`), detail levels, notifications. | Some are UI-only; where they are stored is the engine's or the shell's call. |
| Provider instances | Per instance: command, status (ready with version, not found, signed out with a hint, unsupported or known broken version with the engine's message), and a check-again command. | P2/P4: automatic startup/settings-change checks plus create/edit/remove flow still need specs. Version statuses come from [GEN-136](https://linear.app/gencberke/issue/GEN-136); the composer shows the same message above it and keeps the draft when the version is broken. |
| Title generation | One global provider-instance/model selection; generating, fallback and manually renamed title states. | X13/D-39: separate from the coding conversation; first-message fallback and manual rename are preserved. |
| Editor and local logs | Preferred editor and actionable file/line-open failures; access to local error logs. | CL11/X21/X15, M1. The settings surfaces are still missing. |

## Window

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Window bar (overlay title bar) | The window draws no title bar of its own; the macOS traffic lights sit on the 36 px window bar, which reserves their inset and is the drag region. Session tabs are view state and need nothing stored. | PAR-1. The host configuration sets the overlay title bar, hidden title and traffic-light position (`src-tauri/tauri.conf.json`); how it looks in the running app has not been compared. Host-owned. |
