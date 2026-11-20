# Projects and Sessions

Status: implemented (2026-11-13); agreed behavior verified by final native acceptance
Source: inventory O2 (Keep parts except Activity), O24 and R3 Project view;
D-8, D-15, D-30; current [surface designs](../design/surfaces.md),
[engine needs](../design/engine-needs.md), [Session lifecycle](session-lifecycle.md)
and [continuation](session-continuation.md). Original UI answer provenance remains
in the [archived design record](../archive/ui-design-answers-2026-11-13.md).

## Purpose

Organize Sessions the way daily work needs: Projects rooted at folders, Sessions
inside a Project or directly in a folder, and the list operations on both. It
turns the flat Session list of the foundation into the Project view.

Not here: the Activity view and its orderings, archive, fork and child Sessions
(M2); worktrees (M2); search (M3); tags (cut); generated titles (roadmap group
7); a worktree's mark in rows, which arrives with Git support (group 5; a plain branch is not shown in rows); provider
instance choice (group 3).

## Entities

| Entity | Identity and fields |
| --- | --- |
| Project | App-owned id. A name, by default the folder's name; a workspace root, which is one existing directory in canonical form; pinned or not; a manual position among Projects. Its tile color and initials are derived in the UI. |
| Session | As before, plus: the Project it belongs to, or none; pinned or not; unread or not; a title the user can change. Its workspace is its Project's root, or its own folder when it has no Project. |
| Recent folder | Not stored on its own: the distinct folders of Sessions without a Project, most recently used first. |
| New-session draft | Now names a target: a Project, or a folder without a Project. |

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
| Draft | Choose a Project, or "Without a project…" and a folder | The draft checks provider availability for that folder as today. |
| Draft ready | Send the first message | The Session is created in the target and selected. The busy-workspace rule of the foundation applies (D-30). |
| Session without a Project | Promote its folder to a Project | Create the Project for that folder, or use the existing one, and attach every Session that has no Project and uses that folder. Histories, ids and provider conversation references are unchanged. |
| Session | Rename | The title changes; an empty title is refused. |
| Session | Pin or unpin | A pinned Session appears in the Pinned section at the top, without its Project shown, and not in its group. |
| Session not selected | Its Turn settles or a Request appears | It becomes unread. |
| Session | Select it, or mark read or unread | Unread is cleared or set. |
| Session, no active Turn | Delete, after a confirmation that says it is permanent | Its history, Requests and receipts are removed from Sphyrna for good. Workspace files and the provider's own conversation are not touched. |
| Session, Turn active | Delete | Refused; stop the Turn first. |
| Project | Remove, after confirmation | Only the Project record is removed. Its Sessions stay, in the same folder, as Sessions without a Project. Nothing on disk changes. |
| Project whose folder is missing | Launch or select | Its Sessions stay listed and readable. Starting or continuing work there is refused with the folder named. |

## List order

1. Pinned Sessions from every Project, newest first.
2. Project groups: pinned Projects, then the rest, each in manual order. A group's header shows the Project, without a count ([D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection)). Inside a group, Sessions are ordered by when they were started, newest first; activity never moves a Session.
3. Sessions without a Project, newest first, in a Recents section below the groups.

A group is collapsed or expanded by clicking its header; that is view state and is not stored.

## Commands and events

Commands, each with a command id: add Project (folder), rename Project, pin or
unpin Project, move Project (to a position), remove Project; rename Session,
pin or unpin Session, mark Session read or unread, delete Session, promote a
folder to a Project; configure the draft with a Project or a folder.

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

- **Folder removed or renamed outside Sphyrna:** nothing is repaired automatically. History is readable; work is refused with the reason.
- **Write failure:** as in the foundation; the list keeps the last committed state.
- **Loss during a list operation:** the operation is either fully stored or absent.

## UI

- Sidebar: the Project view above, with group headers, the Pinned section and collapse; the Projects heading ends with Add project. The New session row sits under the search pill at the top of the sidebar. The session row menu and the window bar's More menu offer Rename (in place), Pin, Mark read or unread and Delete; Fork and Archive stay hidden until their packages.
- Session tabs: the window bar shows open Sessions as tabs, each with its provider's mark and title, and the New session draft as one tab at most. Selecting a Session anywhere (sidebar, ⌘↑/⌘↓, the draft's first message) shows it in its open tab, otherwise in place of the current tab; + opens the draft in a new tab beside the current one. Closing the current tab selects the tab that takes its place, else the one before it; closing the last tab leaves the draft's tab, which has no close button while it is alone. A deleted Session's tab goes away. Tabs are view state of the window: nothing is stored, and a relaunch opens with the selected Session in one tab.
- Side panel (after T3 Code's right panel): each Session keeps its own side panel, open or closed and showing its tool list or one tool. The window bar's side panel button opens or closes the selected Session's panel; it reopens on the tool shown last, otherwise on the tool list. The list offers only available tools (Changes today, letter D); a tool's letter opens it while focus is not in a text field, and the arrow keys move between tools. A tool's back button returns to the list. ⌘⇧D shows Changes, or closes the panel when it already shows Changes. As in T3 Code the panels survive a restart (owner choice 2026-11-20): they are kept in the settings store's `sidePanels` key ([Settings storage](settings-storage.md#defined-keys)), and a deleted Session's panel is dropped on the next save.
- New session: the Project picker with existing Projects, "Without a project…" (folder dialog, recent folders) and "Add project…"; a "+" on each group header starts a draft in that Project.
- A Session without a Project offers "Make this folder a project".
- Shortcuts from answer 13 that this screen layer now owns: ⌘N new session, ⌘↑ and ⌘↓ previous and next Session in list order.

## Acceptance

Actual app, real store, scripted peers.

| Id | Scenario | Required evidence |
| --- | --- | --- |
| PJ1 | Projects | Add two Projects, rename one, pin one, move one; adding an existing folder selects the existing Project. Order and names are identical after Quit and relaunch and in the store. |
| PJ2 | Sessions in targets | Start Sessions in a Project, in a second Project and in a plain folder. The list shows the groups and the folder Session under Recents below them; each Session's history opens under the right entry after relaunch. |
| PJ3 | Session operations | Rename, pin, unpin; a Turn settling in an unselected Session marks it unread and selecting clears it; manual mark works. No provider traffic from any of these. |
| PJ4 | Promotion | Two Sessions in one plain folder: promote, both join the new Project with identical ids and history; a continuable one still continues. |
| PJ5 | Delete and remove | A deleted Session is gone from the list and the store after relaunch while its workspace files are unchanged and no provider was contacted; delete is refused while its Turn is active. Removing a Project leaves its Sessions listed without a Project, with identical history. |
| PJ6 | Missing folder | Remove a Project's folder: its Sessions are readable, a new Session or follow-up there is refused with the folder named, other Projects work. |

Headless: a repeated command id for each new command kind returns its receipt
without a second change, and concurrent pin and move commands leave a consistent
order.

## Differences from the reference

No tags (owner answer 17). No project scripts, defaults or icons (X20's
project-defaults part is Later). Project order is manual only. Sessions without
a Project are first-class and can be promoted.

## Open questions

None. Owner answers of 2026-11-13, already applied above:

1. Deleting a Session removes its Sphyrna history permanently, leaves files and the provider's conversation alone, and is refused while a Turn is active.
2. Removing a Project removes only its record; its Sessions become Sessions without a Project.
3. Unread is part of this package.
4. Promotion attaches every Session without a Project that uses the folder.

## Delivery status (2026-11-13)

The implementation follows this spec without a new product decision. Product
and harness strict review found no residual correctness finding. Actual native
folder input subsequently closed PJ1/PJ2/PJ5/PJ6; all 49 native variants and the
combined check passed. See [Projects and Sessions delivery record](../archive/projects-and-sessions-brief.md), "Native input
follow-up", for exact evidence and preserved earlier verification gaps.
