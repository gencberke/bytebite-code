# Activity view

Status: agreed

[Activity package](https://linear.app/gencberke/issue/GEN-77) · [Combined groups](https://linear.app/gencberke/issue/GEN-400).

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/web/src/components/Sidebar.tsx`, `apps/web/src/sidebarProjectGrouping.ts`.

## Purpose

GEN-77 (R3) makes Sessions discoverable by attention or recent activity across Projects. `screens/session-list-mapping.ts` supplies each Session's state, `screens/activity-sections.ts` groups and orders the summaries, and the Session card composite draws them. The view icon beside search, ⌘1/⌘2 and Settings → General choose the view. Right-click the icon, or press the down arrow on it, to change the grouping and filters ([D-115](../decisions.md#d-115-one-icon-beside-search-switches-the-sidebar-view)). Both are saved as the `general.sidebar` setting ([settings storage](settings-storage.md#defined-keys)).

## Entities

The sidebar starts in Projects. Activity starts with both Attention and Last activity checked. Existing single choices stay as saved. A card has a Session ID, Project when present, the workspace's worktree when the Session runs in one, title, last meaningful activity, state and existing unread marker. Once the list holds another computer's Sessions, a card names its computer after the Project, with Offline when it is out of reach (owner, 2026-12-26). Projects view gives each computer its own part. The view and grouping are the first computer's, so they stay the same whichever computer is on screen. A card without a Project says "Without a project" where the Project would be. A worktree shows its mark before the branch it has checked out. A plain checkout shows no branch: it moves with every switch, and the composer shows it (owner, 2026-11-30).

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Projects | The view icon, ⌘2 or Settings | Show Activity in its saved order without changing the selected Session. |
| Any view | Change a grouping checkbox or a filter in the view icon's menu | Show Activity. For a grouping, save the view and both choices together. Keep the menu open for further changes. |
| Activity | Toggle Attention | When checked, lift actionable Sessions into Needs you above Working. Rank errors, unread failures and limits first, then approvals, questions and paused queues. Sort newest first within each rank. |
| Activity | Toggle Last activity | Below Working and Done, show the remaining Sessions by local day when checked, or in Recent when unchecked. Newest activity comes first. With both off only Working, Done and Recent remain. |
| Visible card | State changes | Move once to its new section. On successful completion move from Working to Done while the Done icon is visible, then to the local day or Recent. Use Today, Yesterday and descending older local dates. Refresh date labels across local midnight. |
| Working card | Its Turn produces a message, a tool call or any other event | Keep its place. Working lists the newest Turn first, so a card moves when a Turn starts or ends, not while one runs (owner, 2026-12-14). |
| Any view | Open card, or switch back with the icon or ⌘1 | Open the same Session through existing navigation or restore Projects ordering. Settings and keyboard changes agree. |

- A Session's state is the sidebar row's state. When the engine reports that a Session cannot continue, it shows Error in place of Done or Idle until the block clears. Needs you holds these errors, a failed latest Turn while the Session is unread (a read failure returns to Recent or its day unless the queue is still waiting for Resume, GEN-290), pending approval Requests or questions, a Limited Session whether read or not ([limit recovery](limit-recovery.md), GEN-72), and, after them, a held queue whose messages wait for Resume (GEN-245); Working holds a working or stopping Turn and running provider or delegated agents, which show the Working mark after their Turn ends too (owner, 2026-12-22, GEN-319). A Session with an unpaused follow-up waiting behind a live task keeps the background ring in Working. On the native desktop a background command alone preserves an unread Done mark. Reading the result immediately reveals the muted background ring while the command runs. With Attention off, actionable Sessions stay in Recent or their day.
- Needs you, Working and Done show their counts. Done follows Working with either grouping on or off. A card shows its state as an icon. A card includes a relative last activity time, even while waiting or working (GEN-407); Compact shows it only while there is no state to show. When the completion mark expires, a still-running task takes its place as a grey ring on the card, Project row and tab. This does not move the Session back to Working. Stop remains in Session details. Project rows omit the time (GEN-290); the icon's name is for assistive technology. Done and Failed keep their mark while unread and for 30 seconds after the Session is read or finishes, whichever comes later ([surfaces](../design/surfaces.md#shell-and-sidebar)).
- Today and Yesterday take precedence. Use just the weekday for other days since local Monday. Earlier headings include the weekday, month and day, adding the year outside the current year. Activity dated after today counts as today. Labels follow the minute clock, so they change within a minute of local midnight.
- In the native app a small pill floats over the top of the list once the last card of Needs you, Working or Done has scrolled out above (owner, 2027-01-02). It shows the section's mark and count, and only for what is out of sight. Needs you takes the mark of its first card. Counts follow the headings, filters included. Pressing one scrolls to its section and unfolds it, and opens or reads no Session. Stacked headings and a fixed row were rejected, because they take height from the cards.
- Section headings fold and unfold their cards in this window. Changing the filter selection reveals all matching sections. ⌘↑/⌘↓ step through visible Sessions in list order, skipping folded Activity sections.

## Activity filters ([GEN-407](https://linear.app/gencberke/issue/GEN-407))

- Settings → Sidebar chooses the card's layout, the harness mark's place and when a card names its computer ([D-103](../decisions.md#d-103-session-cards-are-a-choice)). The choices are saved with the view and groups in `general.sidebar`; a phone keeps its own. Unknown values read as the defaults. On desktop, hover or focus for the latest Turn.
- Status, Project, provider, read status, worktree and last activity are submenus of the view icon's menu, beside the groups. Computer comes first with several computers in the list, or a saved choice that names one. The icon counts the filters that are set, and Clear filters removes them all (D-115). The viewing device remembers the selections in local storage. Projects keeps its own list.
- A phone has no filters and no view menu: its icon only switches the view. Its chips narrow Projects and Activity to one computer, and Activity always uses both groups, whatever the desktop saved (owner, 2026-12-27).
- Match any selected value within a field and every selected field. A Project belongs to one computer. Without a project spans computers. Filter on environment, status (Needs you, independently of grouping, Working, Done, Failed or Idle; Needs you covers approvals, questions, errors, limits and held queues), Project, provider, read state, linked worktree and local activity date. Today and the last 7 or 30 calendar days start at local midnight.
- A Session listed when it opens keeps its card while it stays open, though opening reads it and it may no longer match. It leaves once another Session opens or the filter changes (owner, 2026-12-27).
- Apply selections before grouping, counting and keyboard traversal. Filtering never opens or reads a Session or changes the computer for new work. If a saved filter has no matches, offer a way to clear it. Show the count of hidden actionable Sessions and let Show clear the filters.

## Commands and events

Set sidebar view(view), set Activity grouping(attention, lastActivity), open Session(id). Read session checkouts returns the checkout of each active Session's workspace, read from its Git HEAD once per workspace. The window reads them only while Activity shows: when it opens, when a workspace not read before appears, after a branch switch or a settled Turn, and when the window takes focus. Reads do not overlap, and a read that finds what is shown changes nothing on screen. Projects view reads none. The window shows a choice at once and saves the whole `general.sidebar` value in the order the choices were made; choosing what is already shown saves nothing. Reconcile summary events with their sequence. Opening a card uses existing selection and read acknowledgement. Focus traversal and keyboard activation follow the card when its group changes.

## Invariants

A matching nonarchived Session appears once, including a projectless or pinned Session. Empty sections disappear; Activity with no Sessions shows no headings. A layout switch, reorder or background update never marks a Session read. Project order, pin and fold preferences survive round trips: folded Projects stay folded while Activity shows. For equal times use a stable Session ID tie-break. Working orders by the summary's latest Turn start, and by last activity for a summary saved before that was recorded; every other section orders by last activity. Sections use the Session summary and live task kinds. Ordering uses summary timestamps, so every provider, OpenCode included, is listed the same way; the card names the provider by its mark (GEN-302 slice 8).

## Failure modes

On an event gap rebuild from the current summary snapshot. If a card disappears during navigation retain a valid selection and report unavailable. A failed preference write restores the previous saved value. The refusal is reported where the user is, as the sidebar's other actions are: the composer's notice, or the open Settings page, says the sidebar view could not be saved and the last saved choice is still in use. A failed checkout read keeps the worktrees shown; the next trigger reads again. A workspace outside Git or in a plain checkout shows nothing beside its Project.

## Differences from the reference

R3 specifies an Activity layout beyond T3's Project grouping. Follow the card design in [surfaces](../design/surfaces.md). Future related Session data may enrich cards when available. T3 Code has no Activity view, so the saved choice, its shortcuts and its failure feedback follow this app's other General settings.

## Open questions

None for the independent checkboxes.

## Acceptance

Try all four combinations. Switch between Projects and Activity and reopen the saved grouping. With a working Session and one awaiting an answer, check grouping and navigation to the correct Session.
