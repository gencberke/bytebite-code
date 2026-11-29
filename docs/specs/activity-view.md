# Activity view

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/web/src/components/Sidebar.tsx`, `apps/web/src/sidebarProjectGrouping.ts`.

## Purpose

GEN-77 (R3) makes Sessions discoverable by attention or recent activity across Projects. Existing `screens/session-list-mapping.ts`, Session cards and `sidebar-views.fixture.tsx` supply the summaries and both layouts. The shell toggle and saved view/order need real connections.

## Entities

One saved sidebar view (Projects or Activity) and Activity order (Last activity or Attention) belong to the user. A card has a Session ID, Project when present, title, last meaningful activity, latest reply or actionable reason, state and existing unread marker.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Projects | Toggle or ⌘2 | Show Activity in its saved order without changing the selected Session. |
| Activity | Choose Last activity | Show Working separately. Group remaining Sessions by local calendar date, newest group and activity first. |
| Activity | Choose Attention | Place actionable Sessions in Needs you, running work in Working, and the rest in Recent. Errors precede approval Requests. See open choice for remaining priorities. |
| Visible card | State changes | Move once to its new section. On completion leave Working and use the completion time. Use Today, Yesterday and descending older local dates. Refresh date labels across local midnight. |
| Any view | Open card, or switch back with ⌘1 | Open the same Session through existing navigation or restore Projects ordering. Settings and keyboard changes agree. |

## Commands and events

Set sidebar view(view), set Activity order(order), open Session(id). Reconcile summary events with their sequence. Opening a card uses existing selection and read acknowledgement. Focus traversal and keyboard activation follow the card when its group changes.

## Invariants

A nonarchived Session appears once, including a projectless or pinned Session. Empty sections disappear. A layout switch, reorder or background update never marks a Session read. Project order, pin and fold preferences survive round trips. For equal times use a stable Session ID tie-break.

## Failure modes

On an event gap rebuild from the current summary snapshot. If a card disappears during navigation retain a valid selection and report unavailable. A failed preference write restores the previous saved value.

## Differences from the reference

R3 specifies an Activity layout beyond T3's Project grouping. Follow the three-line design in [surfaces](../design/surfaces.md). Future related Session data may enrich cards when available.

## Open questions

How should the remaining states rank? Recommend errors, approvals, then unanswered questions, ordered newest first within each. Include manual-only limits with errors and running background tasks in Working. Default to Projects and use Attention on first entering Activity so unanswered work is easy to find.
