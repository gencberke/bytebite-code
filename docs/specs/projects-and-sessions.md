# Projects and Sessions

Status: agreed

The New session picker distinguishes equal Project names by their root paths. The selected Project exposes its root in the headline tooltip.

Managed projectless launch follows D-50. The original native observations below cover the 2026-11-13 delivery.

Source: inventory O2 (Keep parts except Activity), O24 and R3 Project view,
D-8, D-15, D-30, D-39, D-41 and D-50. Managed launch follows T3 Code
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` in
`apps/server/src/project/ManagedProjectFolders.ts`,
`apps/server/src/os-jank.ts`,
`apps/server/src/orchestration-v2/ThreadLaunchService.ts`,
`apps/server/src/orchestration-v2/ThreadDeletion.ts`,
`apps/server/src/storageCleanup.ts` and
`apps/web/src/hooks/useThreadActions.ts`. See the
[J02 findings](../reference/journey-j02-projects-findings.md#managed-projectless-launch-and-delete),
current [surface designs](../design/surfaces.md),
[engine needs](../design/engine-needs.md), [Session lifecycle](session-lifecycle.md)
and [continuation](session-continuation.md). Original UI answer provenance remains
in the [archived design record](../archive/ui-design-answers-2026-11-13.md).

## Purpose

Organize Sessions the way daily work needs: Projects rooted at folders, Sessions
inside a Project or in a managed workspace, and the list operations on both. It
turns the flat Session list of the foundation into the Project view.

Not here: the Activity view and its orderings, archive, fork and child Sessions
(M2); worktrees (M2); search (M3); tags (cut); a worktree's mark in rows,
which arrives with Git support (group 5; a plain branch is not shown in rows);
provider instance choice (group 3).

## Latest Turn in the sidebar

The Session row shows the start of the most recent assistant message in the
latest Turn. Until a reply arrives, it shows the opening prompt or its first
attachment name. A failed Turn shows its reason. A pending Request takes
precedence and shows the command, approval title or first question. When both
approval and input are pending, approval leads, as in T3 Code's sidebar.

The summary carries one bounded line and the row truncates it beside the
provider mark. A reply updates the line while it streams. After relaunch
the line comes from saved content, with indexed previews for earlier Sessions.

## Session titles

The first accepted message supplies a durable fallback title of at most 64
characters. The committed [global title model](settings-storage.md#defined-keys)
can also generate a concise title from the first message. The title job runs
independently of the first Turn and uses only a bounded excerpt. Its provider
instance, model, and reasoning effort come from that setting. Changes to the
setting affect new Sessions.

The one-shot request has its own owned process and disposable workspace. It
does not receive the coding workspace, conversation reference, runtime mode,
or tool results. Codex uses ephemeral execution in read-only mode with
approvals, shell, browser and desktop actions, web search, subagents, memory,
project instructions, user configuration, plugins, apps, and hooks disabled.
MCP servers defined only in Codex user configuration do not affect titles.
The passive check reads configuration layers in provider precedence order and
evaluates the MCP servers still enabled after dropping the user layers. A
custom endpoint, an enabled server in the retained layers, or a configuration
the adapter cannot verify makes the title choice unavailable. The same reason
appears when saving a selection and when an existing choice becomes
unavailable. Codex rechecks in the disposable directory before sending the
title prompt. Claude uses print mode with an empty tool list,
strict empty MCP settings, hooks and slash commands disabled, no settings
layers, and no Session persistence. A provider error, unusable selection,
invalid response, or deadline leaves the fallback title. A failed title job
adds a classified entry to the [local error log](local-error-log.md). ByteBite Code
never substitutes another title provider.

An explicit rename wins even when the user enters the current title. Deleting
the Session cancels its job. Relaunch restores committed titles and settings.
An interrupted title job leaves the fallback and remains finished across
restart. A repeated creation command returns its existing receipt while the
Session exists and launches no second title job.

Sources: D-39 and T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
(`ThreadTitleRegenerationService.ts`, `CodexTextGeneration.ts`,
`ClaudeTextGeneration.ts`). T3 Code supplies the separate title-job pattern.
The configuration-layer isolation and explicit unavailability reasons are
ByteBite Code's implementation for [GEN-135](https://linear.app/gencberke/issue/GEN-135).
Codex execution flags follow the
[0.167.0 CLI source](https://github.com/openai/codex/blob/rust-v0.167.0/codex-rs/exec/src/cli.rs).

## Entities

| Entity | Identity and fields |
| --- | --- |
| Project | App-owned id. A name, by default the folder's name; a workspace root, which is one existing directory in canonical form; pinned or not; a manual position among Projects. The UI marks it with a monochrome folder. |
| Session | As before, plus: the Project it belongs to, or none; pinned or not; unread or not; a title the user can change. Its workspace is its Project's root, or its own folder when it has no Project. |
| New-session draft | Starts without a Project and can target an existing Project. A projectless draft gets its own workspace on the first send. |

Scope update, 2026-11-14 (D-41): Session-to-Project move/adoption is deferred
beyond M1. The same-root promotion behavior and PJ4 evidence below describe
existing delivery; preserve them without making promotion a new M1 acceptance
gate. Managed projectless launch and ordinary Project/Session organization remain
in scope; cross-root relocation/merge is not implemented by this spec.

A Session's Project does not change except through promotion or Project removal
below. Two Projects never share a workspace root.

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| Any | Add a Project for a folder | Create it at the end of the manual order. If a Project already has that root, select the existing one and create nothing. The folder must exist. |
| Project | Rename, pin or unpin, move to a position | Stored and shown at once. Pinned Projects come first; within pinned and within unpinned the manual order holds. Activity never reorders Projects. |
| Draft | Choose a Project or "Without a project" | A Project uses its existing root. A projectless draft uses the provider check's neutral directory and does not create a Session workspace. |
| Draft ready | Send the first message | The Session is created in the target and selected. Each projectless Session claims a new directory. Sessions in one Project can run concurrently in its shared folder (D-30). |
| Session without a Project | Promote its folder to a Project | Create the Project for that folder, or use the existing one, and attach every Session that has no Project and uses that folder. Histories, ids and provider conversation references are unchanged. |
| Session | Rename | The title changes; an empty title is refused. |
| Session | Pin or unpin | A pinned Session appears in the Pinned section at the top, without its Project shown, and not in its group. |
| Session not selected | Its Turn settles or a Request appears | It becomes unread. |
| Session | Select it, or mark read or unread | Unread is cleared or set. |
| Session, no active Turn | Delete, after a confirmation that says it is permanent | The Session and its delegated descendants lose their history, Requests and receipts together. Active work anywhere in the tree blocks deletion. Workspace files, including managed folders, and the provider's own conversation remain on disk. |
| Session, Turn active | Delete | Refused; stop the Turn first. |
| Project | Remove, after confirmation | Only the Project record is removed. Its Sessions stay, in the same folder, as Sessions without a Project. Nothing on disk changes. |
| Project whose folder is missing | Launch or select | Its Sessions stay listed and readable. Starting or continuing work there is refused with the folder named. |

## Managed workspaces

The desktop host uses the `scratch` subdirectory of its application-local data
directory (on macOS, `~/Library/Application Support/dev.bytebite.code/scratch`).
The data directory must be outside a Git repository. Each managed workspace is
a new plain directory named for the current UTC date, up to five lowercase
ASCII words from the first message (at most 48 characters), and a short Session
ID suffix. A name collision uses the full ID and then a random suffix if needed.

The engine stores the canonical path with the Session's first Turn and receipt
before starting the Turn. Repeated delivery of an accepted command returns the
same Session and workspace. Later sends, including after restart, use that
stored path and the original provider conversation. Existing Session paths and
Projects require no migration. Deleting a Session keeps its managed folder and
files, even after restart. If a folder disappears outside ByteBite Code, its Session
history remains readable and sending fails with the saved path.

An allocation failure refuses the first send and names the folder involved. An
empty folder claimed by a launch that is rejected before commit can be released.
Any files in the folder remain, including if the process stops before the
Session is saved.

## List order

1. Pinned Sessions from every Project, newest first.
2. Project groups: pinned Projects, then the rest, each in manual order. A group's header shows the Project, and while folded what waits in it (below; [D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection)). By default, Sessions in a group are ordered by creation time, newest first.
3. Sessions without a Project, newest first, in a Recents section below the groups.

**Sort sessions** in a Project’s “···” and context menus offers Date created, Last
activity and Name. The choice applies to one Project and is saved in `general.sidebar`
([D-111](../decisions.md#d-111-each-project-chooses-how-its-sessions-are-sorted)).
While a Turn runs, Last activity uses its start, so streaming does not move the row.
A Project on another computer offers only this choice. A phone does not offer it.
Pinned and Recents keep creation order. ⌘↑/⌘↓ follow the order on screen.

A Project group and Recents select the five Sessions used last and display them
in the order above, then a "Show N more" row that
reveals the rest 25 at a time and a "Show less" row that folds back to five (GEN-290, after T3
Code's settled shelf). The limit never hides the selected Session, one being renamed, or one that
needs the user or is at work: a Request, a working Turn, background tasks, a paused queue, an
error, or an unread failure. Pinned Sessions are not limited. How many a group shows is view state
and is not stored.

A folded Project shows how many of its Sessions wait on the user and the mark of its most pressing
one ([D-108](../decisions.md#d-108-project-rows-lose-their-indent-and-folded-projects-say-what-waits)).
An approval, a question, an error, an unread failure and a usage limit count as waiting. A paused
queue, work and background tasks show their mark without a count, then an unread result.

A Project group or Recents is collapsed or expanded by clicking its header. The device remembers the
collapsed ones, so they stay collapsed after relaunch and when a hidden sidebar shows again. Selecting
or renaming a Session in Projects view expands the collapsed group that lists it
([GEN-373](https://linear.app/gencberke/issue/GEN-373)). A pinned Session shows under Pinned, so it
opens no group.
Ordering, membership and Project colors are derived when the list data changes.
Elapsed-time labels refresh independently, and folded groups defer their Session rows.
Draft edits reuse the current list of Session identities. The tab strip resolves
titles and actions for its open tabs in tab order.

## Commands and events

Commands, each with a command id: add Project (folder), rename Project, pin or
unpin Project, move Project (to a position), remove Project; rename Session,
pin or unpin Session, mark Session read or unread, delete Session, promote a
folder to a Project; configure the draft with a Project or the managed target
(an empty workspace value and no Project ID).

The connection snapshot carries Projects in order and, on each Session summary,
its Project, pinned and unread. Changes to any of these arrive as live updates.

## Invariants

1. Every change here is durable before it is reported and survives restart: Projects, their order and pins, Session titles, pins, unread and Project membership.
2. List order is a function of stored state only and is identical after restart.
3. One Project per folder: adding, promoting or migrating never produces two Projects with the same root.
4. Organizing never touches provider state or files: rename, pin, move, promote and unread start no provider work and change nothing on disk outside the store.
5. Promotion and Project removal keep every affected Session's history and continuability.
6. A command naming a missing Project or Session is refused and changes nothing; a repeated command id returns its receipt.
7. A Session is never deleted while its Turn is active, and deletion never leaves a provider runtime running.

## Failure modes

- **Folder removed or renamed outside ByteBite Code:** nothing is repaired automatically. History is readable; work is refused with the reason.
- **Write failure:** as in the foundation; the list keeps the last committed state.
- **Loss during a list operation:** the operation is either fully stored or absent.

## Multi-Session navigation

[GEN-329](https://linear.app/gencberke/issue/GEN-329),
[GEN-366](https://linear.app/gencberke/issue/GEN-366) and
[GEN-367](https://linear.app/gencberke/issue/GEN-367) share a window gesture.
The owner specified the three destinations, and at most two panes (2026-12-23). The
[visual treatment](../design/surfaces.md#shell-and-sidebar) is provisional.

- Only while the sidebar is hidden, entering the left edge opens a temporary
  sidebar over the workspace. Its footer holds Update, Settings, Usage,
  Resources and Keep computer awake when available. Leaving withdraws it
  without pinning it or ending a drag. Its ordinary Session click still works.
- Projects and Activity offer the same right-hand preview on hover or keyboard
  focus. Use the latest Turn's prompt and reply excerpts, state, model and
  activity time where available. A stale read cannot populate a different row.
  Previewing never selects, clears unread, launches work or reads a full history.
- Pressing a draggable row or tab must not start text selection, including
  across a floating preview. Dropping or canceling restores ordinary selection.
- A strip shows an insertion mark. A drop there opens or moves the one tab
  to that position. A reorder within a strip preserves its current selection.
  A sidebar drop on a Composer adds a removable Session reference to that
  draft only. Clicking the link opens the Session or focuses its existing pane.
  The saved and queued form is a trailing paragraph
  `[[read_session session_id="ID"]]`. The receiving agent can call the
  existing [read_session tool](session-delegation.md) under its normal permissions
  after explicit send. A missing Session has no active link. No history,
  credential or additional permission travels with the reference.
- With one pane, the rest of the conversation offers a left, right, top or
  bottom half. With two, a drop on a conversation opens the Session as a tab in
  that pane. Moving a pane's only tab onto the other pane offers the four halves
  again, because its own pane closes. An open tab moves with its draft,
  reading position and panel tabs. An empty pane collapses. Dropping the
  only tab on its own conversation does nothing. Escape, lost input, an
  invalid target or a refused selection never commits a placement.
- The focused pane owns navigation and window shortcuts. Other visible panes
  retain their own conversations, Session details, tools and Composers. The
  window keeps one New session draft and one set of submission receipts by
  target. Closing a pane leaves work, drafts and saved Sessions intact.
  A late response cannot redirect a newer selection or submit a message again.
  The layout lasts for the window. The existing Session panel settings survive
  relaunch. See [the archived delivery plan](../archive/multi-session.md).

## UI

- Sidebar: the Project view above, with group headers, the Pinned section and collapse; Add project sits at the end of the Projects heading. Search and the icon that switches between Projects and Activity sit beside the app name. The session row menu and each Session tab's "···" menu offer Rename (in place), Pin, Mark read or unread, Make this folder a project (when projectless), Move to project…, Copy IDs, Archive and Delete; [Fork](session-fork.md) appears only with a supported fork point. How a row and a group header look is in [surfaces](../design/surfaces.md#shell-and-sidebar).
- Window layout (GEN-317): macOS and Windows restore the main window size and position on launch. Linux restores the size and leaves placement to the compositor. Windows restores a maximized window as maximized and never reopens minimized. The window remembers sidebar visibility and both preferred panel widths across Sessions and launches. Fitting a narrow window temporarily reduces the displayed widths without replacing the preferences.
- Drag a Session row or Activity card from either sidebar, or a tab from any pane. See [Multi-Session navigation](#multi-session-navigation). Clicking the current, read, loaded Session preserves its reading position.
- Session tabs: each pane shows its open Sessions as tabs, each with its provider's mark, title and the Session's state as its sidebar row shows it, and the New session draft as one tab at most. Selecting a Session anywhere (sidebar, ⌘↑/⌘↓, the draft's first message) shows it in its open tab, otherwise in place of the current tab; + opens the draft in a new tab beside the current one. A tab closes by its close button or a middle click anywhere on it. Closing the current tab selects the tab that takes its place, else the one before it. Closing a pane's last tab collapses that pane when another remains. The last tab of the window leaves the draft's tab, which has no close button while it is alone. ⌘T is + and ⌘W closes the current tab. With one tab in the entire window ⌘W is left to the system, which closes the window. A deleted Session's tab goes away. Tabs are view state of the window: nothing is stored, and a relaunch opens with the selected Session in one tab.
- Side panel (after T3 Code's right panel): each Session keeps its own tabbed side panel, open or closed, holding Files, Subagents, opened file tabs and a New tab page (see [workspace files](workspace-files.md#side-panel) and [session delegation](session-delegation.md)). The window bar's side panel button opens or closes the selected Session's panel, reopening on its last active tab. ⌘⇧D shows Changes, or closes the panel when it already shows Changes. As in T3 Code the panels survive a restart (owner choice 2026-11-20): they are kept in the settings store's `sidePanels` key ([Settings storage](settings-storage.md#defined-keys)), and a deleted Session's panel is dropped, including one deleted while the app was closed, while an archived Session keeps its panel.
- New session: the Project picker, opened from the place named in the headline (GEN-290), lists existing Projects, "Without a project" and "Add project…". An empty new draft targets the last Project chosen or opened on this device, including after relaunch. A missing Project falls back to “Without a project”. Recents has a dedicated + for a projectless draft. An existing draft keeps its destination when returning from a Session. The app allocates the workspace on first send. The Session then shows its saved workspace above the conversation. Earlier projectless Sessions keep their folders in Recents and can continue there. To start new work in an existing folder, add it as a Project. A "+" on each group header starts a draft in that Project.
- A Session without a Project offers "Make this folder a project".
- New session checks the provider automatically for the selected target. Setup
  errors offer a retry in the launch view. Settings › Providers contains the
  provider version, command and manual Check again action (D-55).
- Shortcuts from answer 13 that this screen layer now owns: ⌘N new session, ⌘↑ and ⌘↓ previous and next Session in list order.

## Acceptance

Actual app, real store, scripted peers.

| Id | Scenario | Required evidence |
| --- | --- | --- |
| PJ1 | Projects | Add two Projects, rename one, pin one, move one; adding an existing folder selects the existing Project. Order and names are identical after Quit and relaunch and in the store. |
| PJ2 | Sessions in targets | Start Sessions in two Projects and start two projectless Sessions without a folder picker. Their folders differ and the Sessions appear in Recents below the Project groups. After relaunch, both histories are readable and a follow-up starts in the original folder with the same provider conversation. Verify that an existing projectless Session retains its original folder. |
| PJManaged | Managed workspace | Start without a preselected fixture folder using the Project picker. Two first sends create separate app-managed workspaces in Recents. Both histories survive relaunch. Follow-up reuses the original path and provider conversation. |
| PJ3 | Session operations | Rename, pin, unpin; a Turn settling in an unselected Session marks it unread and selecting clears it; manual mark works. No provider traffic from any of these. |
| PJ4 | Promotion | Two Sessions in one plain folder: promote, both join the new Project with identical ids and history; a continuable one still continues. |
| PJ5 | Delete and remove | A deleted Session is gone from the list and the store after relaunch while its workspace files, including files in a managed folder, are unchanged and no provider was contacted; delete is refused while its Turn is active. Removing a Project leaves its Sessions listed without a Project, with identical history. |
| PJ6 | Missing folder | Remove a Project's folder: its Sessions are readable, a new Session or follow-up there is refused with the folder named, other Projects work. |

Headless: a repeated command id for each new command kind returns its receipt
without a second change, and concurrent pin and move commands leave a consistent
order.

## New session preferences

In the New session model picker, save the selected provider instance and model as the
Project default, replace it or clear it. Resolve by Project id, including
after a rename. Never change an existing Session’s provider. Effort stays under
provider model memory.

Without a default, a draft entering another Project starts with the provider instance
and model of the Project's latest Turn ([#6](https://github.com/gencberke/bytebite-code/issues/6)).
It is read from the Project's active Sessions and not stored; Sessions an agent
started and compactions do not count. Suggest them only while that instance is ready
and offers the model; otherwise, as at launch before the provider check ends, use
ordinary model memory without a notice. A draft already in the Project keeps its
choice, and returning to an empty draft keeps a model picked there until the Project's
last used model changes. Neither a default nor a suggestion changes model memory.

Plain Tab inserts four spaces at the caret or indents the selected lines, keeping
the selection direction. A highlighted completion takes priority. Modified Tab
and arrow keys keep their platform navigation and selection behavior, including
Shift+Tab to go back. Escape then Tab moves forward.
Text drops in the draft stay native, while dropped files use attachment intake.
Indentation, command and file completion use the editor's undo history where
available. Completing an unchanged token still places the caret after its space.
Two Escape presses within two seconds stop the working Turn; a held key counts
once. Another key, any change to the draft, leaving the message box, another Turn or Session, or the
Turn's end starts over. Closing a menu, a tooltip, the quote button, Find or a queue edit does not
count.
The Stop button acts at once (GEN-378).
After Stop settles as interrupted, **Edit stopped message** restores the
complete opening text and [copies of its files](message-attachments.md#ownership)
while the draft has no text or files; Up does the same after any Turn when
it has no Skills or comments either. A message longer
than its preview is read whole first. Skills do not come back. A message sent
with review comments is not offered, or is refused once read when its preview
was too short to show them.
The next Send creates a follow-up and preserves earlier work and history.

## Differences from the reference

No tags (owner answer 17). No project scripts or icons. Project order is manual only. Sessions without
a Project are first-class and can be promoted.

## Open questions

None. Owner answers of 2026-11-13, already applied above:

1. Deleting a Session removes its ByteBite Code history permanently, leaves files and the provider's conversation alone, and is refused while a Turn is active.
2. Removing a Project removes only its record; its Sessions become Sessions without a Project.
3. Unread is part of this package.
4. Promotion attaches every Session without a Project that uses the folder.

## Delivery status (2026-11-13)

The implementation follows this spec without a new product decision. Product
and harness strict review found no residual correctness finding. Actual native
folder input subsequently closed PJ1/PJ2/PJ5/PJ6; all 49 native variants and the
combined check passed. See [Projects and Sessions delivery record](../archive/projects-and-sessions-brief.md), "Native input
follow-up", for exact evidence and preserved earlier verification gaps.
