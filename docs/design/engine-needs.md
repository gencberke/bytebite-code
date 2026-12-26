# What the UI needs from the engine

This is the data and capability needs list for UI composites. What each surface looks like is in [surfaces](surfaces.md) and the [style guide](STYLEGUIDE.md); fixture revisions are in [the checkpoint](ui-implementation-checkpoint.md). Linear holds verification, acceptance and open work ([tracking](../workflows/tracking.md)). The engine track checks these needs when writing a spec or contract; the UI track updates them as surfaces change.

Rust types in the contracts crate define the engine contract and generate the
TypeScript consumed by the app. A feature mapping turns contracts into the view
types its composites need (`components/<feature>/<feature>-view.ts`).
Formatting such as relative times and sizes stays on the UI side unless a row
says otherwise. See [UI and engine seam](../architecture.md#ui-and-engine-seam).

Ids in brackets are rows in [t3code-inventory.md](../reference/t3code-inventory.md). M1 to M3 are the milestones in [roadmap.md](../roadmap.md).

## How to use this file

- **Engine track:** when a spec or a contract covers a surface below, check it against the row. A need the spec rejects or changes goes back to the owner or the UI track, not silently dropped.
- **UI track:** when a composite needs something new from the engine, add it here in the same change. When a need is met by a contract, link the contract and keep the row until the surface is wired.
- **States marked placeholder** come from samples, not a spec. The spec decides them; the UI follows ([architecture.md](../architecture.md), "States must agree").

## Dashboard

[Dashboard](../specs/dashboard.md) consumes Project and Session summaries,
plan limits and seven-day usage history. A cancellable DashboardQuery for
one selected model returns a DashboardReply with Project IDs, suggested
questions, answer, relevant note indices or draft. Delivery uses the existing
Session commands and their receipts.

## Side chat

The [Side chat proposal](../specs/side-chat.md) needs availability for the
parent Session, the effective model and permissions, the snapshot boundary
and any omissions. Keep the side draft, quoted passage, ordered messages,
active Turn, tool receipts, Requests and outcome separate from the parent.
Stop targets side work alone. Distinguish hiding the panel from discarding
a chat. Undo needs the closed chat's identity and deadline. Restoring it
does not restart a command.
Returning a quote needs the result of saving it to the original draft.

## Sessions and the sidebar

`components/session-list/`. [O2, O4, R3] M1; the activity view is M2.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Session list | Per session: id, title, project, worktree name (a plain branch is not shown in rows), provider instance, last activity time, unread, child count, state, the latest turn's text. | Real sidebar summary/selection, Project membership, pins, unread, Activity cards, worktrees and child navigation are wired. |
| Session state | One of working, background, needs approval, needs answer, limited, queue paused, done, failed, error, delivery unconfirmed, idle. | Working, background, needs approval, needs answer, limited, queue paused, done, failed, error and idle are wired alongside Activity attention/last-activity sorting; `delivery-unconfirmed` remains unmapped in `sessionState`. |
| Latest turn line | One line on an Activity card: the latest turn, or why the Session needs the user. The UI shortens it from the right by the child count, worktree mark and harness mark. | The Session summary carries a bounded preview; Projects rows omit the latest Turn line. |
| Pinning, unread, rename, archive, delete | Rename, pin, read/unread, archive, restore, inactivity/deletion timers and delete (with optional worktree removal) are wired. | Deletion removes ByteBite Code history only unless worktree removal is chosen; provider history is preserved. Generated titles are wired (X13). |
| Projects | Id, name, root, pinned, position. | Rendered with a monochrome folder mark (`ProjectIcon`); Projects carry no color or initials. |
| Fork | A command from a session, optionally from a point in it. | Orchestration, "Fork". |
| Live updates | Changes to any of the above arrive as events, without a reload. [O18] | Snapshot-plus-sequence subscription. A4 supplies an acceptance-only receiver pause that causes actual broadcast lag and the normal resyncRequired path. The [assembled regression](../journeys.md#a4-foundation-completion) covers streaming, nested open output/anchors, current controls and stale selection/removal reads. The hook does not fabricate domain events; production behavior is unchanged by its absence. |

## Session timeline

`components/session-timeline/`. [O3, O18, C2, P15, X20, X21] M1.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Turns | Per turn: its user message, Items in order, status (working, stopping, completed, interrupted, failed), duration, model and reported usage coverage. | The settled Turn line shows complete, partial or unavailable usage. A real Finalizing state needs an explicit provider phase. |
| User message | Text, attachments, time, delivery: sending, sent or failed. | Saved and queued messages carry `MessageAttachment` metadata. Preview reads require the Session ID, either an Item ID or a queue entry ID, and the attachment ID. See [the attachment contract](../specs/message-attachments.md#host-and-ui-connection). |
| Assistant message | Markdown text, streamed while it arrives. | The UI reveals newly arrived text at a steady pace, without a per-word fade (D-61). Streaming text is live-only until explicit Item completion; completed content is saved under D-24 and [durable-history.md](../specs/durable-history.md). |
| Reasoning | Text and a label such as "Thought for 12s", when the provider shares it. | Shown hidden, folded or open by the X20 setting, which is UI-side. |
| Tool calls | Per call: kind (command, read, list, search, edit, web, mcp, other), verb, target, status (running, succeeded, failed, interrupted, declined, outcome unconfirmed), exit code, duration, command, output. Consecutive calls group into a run with a summary sentence. | Connected mapping groups adjacent calls and keeps per-Item streaming subscriptions. The [checkpoint](ui-implementation-checkpoint.md) links the fixture and issue result. |
| File changes | Provider-reported file Items with counts and hunks; current workspace Changes comes from its own query. | D-43 does not require a per-Turn rollup; provider cards do not prove the complete workspace diff. |
| Tasks and plans | A task list (pending, in progress, done) and a plan in markdown, when the provider sends them. | Session control supplies the running [task tray](../specs/turn-progress.md); paged Turn progress supplies saved task lists. Plans stay Items. See [GEN-284](https://linear.app/gencberke/issue/GEN-284) for installed-provider verification. |
| Notices | Model change, provider error with raw details, interrupted turn. | |
| Interrupted turn | Whether the turn can continue, and with the auto-continue setting on, the time it will continue. | Answer 19, O10. The engine continues; the notice only counts down. |
| File references | Reply Markdown links carry a path and optional position in the saved Session's workspace. | CL11, X21. General saves whether file links open in the [side panel](../specs/workspace-files.md) or the chosen [editor](../specs/editor-links.md). The side panel is the default when available. System opens the file without positioning. |

A failed Turn can include one bounded provider process excerpt. The outcome
notice keeps it under Details and saved history retains it with its Turn.

## Requests

`components/session-requests/`. [O7, O8, D-7] M1.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Approval | Title, subject (command, path or connector), reason, access scope, details, option references and consequence details. | Codex and Claude show supported MCP consent in the shared approval card. Decision variants use stable references mapped to exact native payloads. |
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
| Queued messages | List with id and text; steer one now, edit one, delete one. | Reordering waits ([GEN-19](https://linear.app/gencberke/issue/GEN-19)); editing is GEN-293. |
| Runtime mode | Provider-native choices, descriptions, warnings and selected next-message mode. | Connected for Codex and Claude, including Full access. Active and queued messages retain accepted modes. |
| Plan mode | Catalog support and next-message Plan selection. | Engine and adapters only; no control in the app (D-60), and choosing a permission leaves a saved Plan. Claude Plan overrides its effective permission while retaining the execution choice; Codex Plan keeps the selected sandbox. Durable plan cards remain visible in folded history. |
| Models | Per provider instance: models with labels and effort levels (with the default). | The model and effort picker configures the next message in a new or saved Session. The setup contract carries no model description. |
| Session location | Saved workspace path, optional Project and checkout metadata. | New session names its Project and branch in the headline; an open Session shows its folder, branch and worktree in Session details. |
| Context usage | Latest Turn context used in tokens and its window size when reported. | Shown in Session details (Model section), with a percentage only when a window size is reported (P15). |
| Attachments | Pick, drop or paste supported files, prepare them with visible status, and preview prepared content. Send or Queue waits for captured preparations and keeps the draft if one fails. | O21. Connected through host preparation and preview reads and the `submitAttachedMessage` command. Supported formats, limits and text-only steering are in the [attachment spec](../specs/message-attachments.md). See [GEN-23](https://linear.app/gencberke/issue/GEN-23) and the [physical Finder drop](https://linear.app/gencberke/issue/GEN-143). |
| Skills | The provider's commands and skills: id, token ("/code-review"), label, description, scope; and a loading state. | P18. Provider commands and Skills are wired; ByteBite Code adds no commands of its own (R8 is out of M2). |

## New session

`components/new-session/`. [O2, O24, P2, G2] M1; worktrees (G2) are M2.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Project or managed workspace | For the picker; adding a Project uses the system folder dialog. The managed target uses an empty draft path and no Project. | The managed workspace is allocated on first send. The saved workspace path is shown in the projectless Session. |
| Provider instances | Id, provider, name when there are several, and why one cannot start a session now ("Not signed in"). | Checks and model catalogs follow the selected instance. A saved Session keeps its instance. Named profiles are managed in Settings. |
| Git checkout | For the chosen folder: whether it is Git, the checked-out branch, local branches, existing worktrees with name and branch. | The [local branch picker](../specs/branch-switching.md) and [linked worktree choices](../specs/session-worktrees.md) are connected in New session and saved Sessions ([GEN-263](https://linear.app/gencberke/issue/GEN-263)). |
| Start | A reusable draft carrying the Project or managed target, optional worktree choice and provider instance, with a command for the first message. | StartSession takes the current target, worktree choice and provider from the draft and saves the workspace path with the first Turn. |

## Changes panel

`components/changes-panel/`. D-43 selects current uncommitted workspace Changes
for the first real view. C3 exact Revert remains deferred beyond M1 (D-41).

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Scope | Current uncommitted workspace state, including external edits. | No Turn selector, checkpoint comparison or authorship claim. |
| Files | Path, layer, change kind, counts and complete raw patch; staged/unstaged/nonignored untracked state and large/binary/conflict availability. | Connected via the [bounded workspace query](../specs/workspace-changes.md); independent layer+path identities preserve staged/unstaged cancellation. The old mock checkpoint source is separate. |
| States | ready/clean, loading, error/retry, no Git and unavailable. | The [UI baseline](ui-implementation-checkpoint.md) links accepted workspace Changes states and later comparisons. Keep Sessions usable when Git is unavailable. Branch switching uses its own control and spec. |
| Revert | A command per turn scope. | Deferred beyond M1 (D-41); retained design need, not a current integration requirement. |

## Session search

`components/session-search/`. [O19] M3.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Recent sessions | For an empty query. | `search_sessions` takes the window's active Session id. Resolve Project and live state from the connected Session list. |
| Results | Sessions whose title matches, with match ranges; messages that match, with message id, author, a short snippet cut around the match and its ranges. | [Session search](../specs/session-search.md) returns ranked rows. The UI does no filtering. It supplies the last pick for this query when known. |
| Open at a message | Opening a message result scrolls the session to that message. | The result carries Session, Turn, Item, text revision and the literal Find query. Reveal through paged history. |
| Find in one Session | Total count, active index and occurrence within a specific Item. | `find_in_session` takes a reading position and relative offset. Pass the result's expected text revision on a palette jump. Ignore superseded responses. |

## Status bar

`components/status-bar/`. The real status bar wires Settings, the app/provider
update indicator, provider usage limits, resource usage and Keep awake.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Resource usage | CPU and memory of ByteBite Code and the provider processes it runs, in total and per live session. | X16/M2 (D-39). Wired via `WatchResourceUsage` / `ResourceUsageChanged` ([spec](../specs/resource-usage-and-keep-awake.md)). |
| Usage | Per provider: plan and its usage limits (a 5-hour and a weekly window), the used share and when each resets. | Wired via the snapshot's `usageLimits`, `usageLimitsChanged`/`usageLimitsRemoved` and `refreshUsageLimits` ([spec](../specs/usage-limits.md)), with the Usage popover and Settings → Usage history. |
| Keep computer awake | Mode (on, agent, off) and whether it is active now; setting the mode. | R7/M2 (D-39). Wired via `read_keep_awake` / `keep-awake-changed` and the saved setting ([spec](../specs/resource-usage-and-keep-awake.md)). |
| Provider updates | Per-instance versions, progress and result, with Update, Retry, Dismiss or a copyable manual command where available. An update covers the provider kind. Existing Turns can finish while that provider refuses new messages and holds previously queued work. | P6, M1 (D-54). The status indicator and provider rows use the `ProviderUpdates` snapshot/event payload and `refreshProviderUpdates`, `updateProviders`, `dismissProviderUpdate` and `setProviderUpdateChecks` commands. See the [provider updates spec](../specs/provider-checks.md#provider-updates) for installer and Update all eligibility and [GEN-80](https://linear.app/gencberke/issue/GEN-80) for native evidence. |

## Settings

`components/settings/`. [X20, D-11, O10, R6, P2, P4, P6] Spread over M1 to M3, per row in the roadmap.

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Stored settings | Sidebar view and activity order, keep running when the window closes, auto-continue, theme, color theme, contrast, motion, translucency (one Transparency choice: off/medium/high/max driving window material), font, interface and code sizes, each Session's side panel (`sidePanels`), detail levels, notifications. | Some are UI-only; where they are stored is the engine's or the shell's call. |
| Provider instances | Each instance has a status and a Check again action. Named profiles can be added, edited or removed. | [Provider registry](../specs/provider-registry.md) and [provider checks](../specs/provider-checks.md) cover management and automatic checks. A known-broken version keeps the composer's draft available. |
| Title generation | One global provider-instance/model selection; generating, fallback and manually renamed title states. | X13/D-39: separate from the coding conversation; first-message fallback and manual rename are preserved. |
| Editor and local logs | Preferred editor, actionable file/line-open failures and access to logs. | General settings connects the [editor preference and host operation](../specs/editor-links.md#preference-and-request) and the [local error log](../specs/local-error-log.md). |

## Window

| Need | Shape the UI expects | Notes |
| --- | --- | --- |
| Top rows (overlay title bar) | The macOS traffic lights sit on the sidebar's 36 px top row, which reserves their inset. That row and the main frame's provide drag regions. Session tabs are view state. | The host configures the overlay, hidden title and traffic-light position. The owner accepted the window chrome fixture/app pairs in [GEN-130](https://linear.app/gencberke/issue/GEN-130). Those comparisons establish appearance. Physical window dragging still needs evidence ([GEN-32](https://linear.app/gencberke/issue/GEN-32)). |
