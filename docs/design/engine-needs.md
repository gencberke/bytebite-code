# What the UI needs from the engine

Most UI surfaces are built ahead of the engine on fixture data. The bounded first-Codex screen now maps workspace/model/effort setup, first-message Session/Turn/work Items, live approvals/receipts, lifecycle/error states and reconnects from `crates/sphyrna-contracts/src/lib.rs` through generated types (`../first-codex-brief.md`). Saved completed Items, truthful restart recovery and storage-error presentation are also wired (`../durable-history-brief.md`); Session foundation now wires the real newest-first Session list, per-row state/approval attention, New session draft, selection and ordered detail through entity updates (`../session-foundation-brief.md`); native continuation now enables follow-up on confirmed conversations, read-only reasons otherwise, per-run untested-version acknowledgement and runtime-recovery errors (`../session-continuation-brief.md`); accepted Group 2 wires Project organization, Session rename/pin/unread/delete and the real target picker (acceptance in `../projects-and-sessions-brief.md`); the broader needs below remain for later slices. This file lists, surface by surface, what each composite will need from the engine: the data it shows, the commands it sends and the states it can be in. The engine track reads it when it writes a spec or a contract; the UI track updates it when a surface changes.

It is a list of needs, not a contract. Contracts are Rust types in the contracts crate and their TypeScript is generated (`../architecture.md`, "UI and engine seam"). Each surface's view types are in its `apps/desktop/src/components/<feature>/<feature>-view.ts`; a mapping module turns contracts into those view types (roadmap U3). The engine does not have to match the view types field by field. Formatting (relative times, sizes, "2m") stays on the UI side unless a row says otherwise.

Ids in brackets are rows in `../reference/t3code-inventory.md`. M1 to M3 are the milestones in `../roadmap.md`.

## How to use this file

- **Engine track:** when a spec or a contract covers a surface below, check it against the row. A need the spec rejects or changes goes back to the owner or the UI track, not silently dropped.
- **UI track:** when a composite needs something new from the engine, add it here in the same change. When a need is met by a contract, link the contract and keep the row until the surface is wired.
- **States marked placeholder** come from samples, not a spec. The spec decides them; the UI follows (`../architecture.md`, "States must agree").

## Sessions and the sidebar

`components/session-list/`. [O2, O4, R3] M1; the activity view is M2.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Session list | Per session: id, title, project, branch or worktree name, model, provider instance, last activity time, unread, child count, state. | Real sidebar summary/selection is wired; Project membership, pins and unread are wired by Group 2; branch/child management and activity cards remain later. |
| Session state | One of working, needs approval, needs answer, done, failed, error, delivery unconfirmed, idle. | Working, needs approval, done, failed and idle are wired from the agreed lifecycle. Question/delivery states and activity sorting remain later. |
| Card preview | One line: why the session needs the user, or the latest reply. | The engine or the mapping may cut it. |
| Pinning, unread, rename, archive, delete | Rename/pin/read/delete commands are wired. Archive and optional worktree removal remain later. | Group 2 deletes Sphyrna history only, preserving workspace files and provider history. Generated titles remain X13. |
| Projects | Id, name, color from the fixed project palette, initials. | Color and initials can be UI-derived if the engine has no field for them. |
| Fork | A command from a session, optionally from a point in it. | Orchestration, "Fork". |
| Live updates | Changes to any of the above arrive as events, without a reload. [O18] | The snapshot-plus-sequence subscription. |

## Session timeline

`components/session-timeline/`. [O3, O18, C2, P15, X20, X21] M1.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Turns | Per turn: its user message, Items in order, status (working, stopping, completed, interrupted, failed), duration, model, token count. | The turn bar reads "Worked for 1m 2s · model · 12k tokens". |
| User message | Text, attachments, time, delivery: sending, sent or failed. | |
| Assistant message | Markdown text, streamed while it arrives. | The UI fades in words. Streaming text is live-only until explicit Item completion; completed content is saved under D-24 and `../specs/durable-history.md`. |
| Reasoning | Text and a label such as "Thought for 12s", when the provider shares it. | Shown hidden, folded or open by the X20 setting, which is UI-side. |
| Tool calls | Per call: kind (command, read, list, search, edit, web, mcp, other), verb, target, status (running, succeeded, failed, interrupted, declined, outcome unconfirmed), exit code, duration, command, output. Consecutive calls group into a run with a summary sentence. | Connected mapping groups adjacent calls and keeps per-Item streaming subscriptions; parity evidence is in `ui-implementation-checkpoint.md`. |
| File changes | Per turn: changed files with additions, deletions and hunks. | The turn changes card and the diff view (C2). |
| Tasks and plans | A task list (pending, in progress, done) and a plan in markdown, when the provider sends them. | |
| Notices | Model change, provider error with raw details, interrupted turn. | |
| Interrupted turn | Whether the turn can continue, and with the auto-continue setting on, the time it will continue. | Answer 19, O10. The engine continues; the notice only counts down. |
| File references | Nothing extra: references are parsed from the reply's markdown. Opening one is a command, open file at line in the preferred editor. | CL11, X21; needs the shell. |

## Requests

`components/session-requests/`. [O7, O8, D-7] M1.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Approval | Title, subject (command or path), reason, access scope, raw details, option references and consequence details. | Wired for bounded Codex command/file/permission approvals. Retain native option ids/order when supplied; decision variants use stable references mapped to exact native payloads. |
| Question | One or more questions: prompt, options with descriptions, multi-select, free text allowed, optional. | |
| Answer | A command with the chosen option ids and free text per question. | |
| Receipt | After it settles: resolved, cancelled or expired, with the answers worded. | "No longer answerable" for expired (answer 5). |
| Plan approval | Leaving plan mode is the provider's own Request. | Options wait on the D-7 and O8 specs. |

## Composer

`components/composer/`. [O3, O5, O6, O11, O21, P15, P18] M1; skills (P18) are M2.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Turn state | idle, working or stopping, for the send button and Esc. | |
| Send, queue, steer, stop | Commands. Steering needs the provider's capability; without it Mod+Enter is not offered. | Capabilities, never a driver name. |
| Queued messages | List with id and text; steer one now, delete one. | Editing and reordering wait (backlog). |
| Runtime mode | The provider's modes with label and description, and the current one. | Fixed Codex workspace-write/on-request/user is wired under D-23; a general mode set still waits on D-7. |
| Plan mode | Whether the provider supports an interaction mode, and the current one. | |
| Models | Per provider instance: models with label, description, effort levels (with the default), fast mode support, and other session options (select or toggle). | Connected draft uses the two-step picker: model, then effort. Saved Sessions show frozen configuration under the current spec; in-Session switching remains later work. |
| Context usage | Used and window size in tokens, and whether it is an estimate. | Shown once reported (P15). |
| Attachments | Accept images and files; per attachment a status (pending, ready, unavailable) and a preview for images. | O21. |
| Skills | The provider's skills: id, token ("/code-review"), label, description, scope; and a loading state. | P18. Sphyrna's own `/` commands are not chosen yet. |

## New session

`components/new-session/`. [O2, O24, P2, G2] M1; worktrees (G2) are M2.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Projects and recent folders | For the picker; adding a project and choosing a folder use the system dialog (shell). | |
| Provider instances | Id, provider, name when there are several, and why one cannot start a session now ("Not signed in"). | Installed Codex availability/auth/model catalog and native folder selection are wired for the first Turn. Project targets are wired in Group 2; general provider instances remain later work. |
| Git checkout | For the chosen folder: whether it is Git, the checked-out branch, local branches, existing worktrees with name and branch. | Answer 19: a new worktree starts from a chosen branch. |
| Start | A command carrying the folder or project, instance, workspace choice (checkout, new worktree from a branch, existing worktree) and the first message. | Wired: StartSession creates a Session/first Turn from the reusable draft. The draft retains workspace/selection; confirmed Sessions accept follow-up; Project/folder targets are wired in Group 2; worktree choices remain later. |

## Changes panel

`components/changes-panel/`. [C1, C2, C3, D-8] M1.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Scopes | All changes and each turn with changes, with time and whether it can be reverted. | |
| Files | Per scope: path, change kind (added, modified, deleted, renamed), counts, hunks; large files load on request. | |
| States | ready, loading, error with a message, no Git. | No Git offers Initialize Git (answer 9). |
| Revert | A command per turn scope. | What exactly is restored waits on the C3 spec. |

## Session search

`components/session-search/`. [O19] M3.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Recent sessions | For an empty query. | |
| Results | Sessions whose title matches, with match ranges; messages that match, with message id, author, a short snippet cut around the match and its ranges. | The UI does no filtering. |
| Open at a message | Opening a message result scrolls the session to that message. | |

## Status bar

`components/status-bar/`. Answer 15.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Resource usage | CPU and memory of Sphyrna and the provider processes it runs, in total and per live session. | Not in the inventory yet; the owner asked for it. |
| Working sessions | The number of sessions with a running turn. | Derivable from session states. |
| Keep computer awake | Mode (on, agent, off) and whether it is active now; setting the mode. | Not in the inventory; needs a shell or engine capability. |

## Settings

`components/settings/`. [X20, D-11, O10, R6, P2, P4, P6] Spread over M1 to M3, per row in the roadmap.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Stored settings | Sidebar view and activity order, keep running when the window closes, auto-continue, theme, color theme, motion, transparency (two switches and an amount), detail levels, notifications. | Some are UI-only; where they are stored is the engine's or the shell's call. |
| Provider instances | Per instance: command, status (ready with version, not found, signed out with a hint), and a check-again command. | Adding and configuring an instance waits on the P2 spec. |
