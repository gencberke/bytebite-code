# Native Session notifications

Status: agreed

D-50 and [GEN-41](https://linear.app/gencberke/issue/GEN-41).

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/web/src/components/ThreadNotificationCoordinator.logic.ts`, `apps/web/src/components/ThreadNotificationCoordinator.tsx`, `apps/web/src/threadNotifications.ts`, `apps/web/src/components/settings/NotificationSettings.tsx`, `packages/contracts/src/settings.ts`.

## Purpose

[GEN-41](https://linear.app/gencberke/issue/GEN-41) (R6) tells the user, while ByteBite Code is in the background, that a Session's work completed or failed or that it waits for an answer. Clicking the notification brings the app forward on that Session. The behavior follows T3 Code (D-50); the controls follow the approved Notifications page of Settings, which has a master switch and the Work completes and Input is needed switches.

## Entities

- **Preferences:** `enabled` (initially off), `workCompletes` (initially on) and `inputNeeded` (initially on). They are saved with the other desktop preferences ([settings storage](settings-storage.md)). The category switches keep their values while the master is off.
- **System permission:** not determined, authorized, denied or unavailable. The operating system owns it. Windows reports the current setting without prompting. Each delivery reads it; the Notifications page reads it when it opens and again when the app returns to the foreground while it is open.
- **Notification kinds:** completion, failure, usage limit, approval and question. Completion, failure and usage limit belong to Work completes. Approval and question belong to Input is needed.
- **Attention key:** the Session, its latest Turn and the kind. One key notifies at most once.
- **Completion mark:** per Session, the newest settlement (the Turn and its settle time) already notified or deliberately skipped, and the observation's baseline: a Session settled in the connection's snapshot counts settlements up to its last activity as handled.
- **Shown notification:** at most one per Session. It is tagged by Session, so a newer one replaces the older one.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Master off | User turns it on | Read the system permission. If not determined, ask macOS once. Save `enabled` only when authorized. Denied or unavailable leaves the switch off and shows how to allow notifications in System Settings. |
| Master on | User turns it off | Stop delivery and remove shown notifications and the Dock badge. The category switches show their saved values, disabled. |
| Master on, app in background | A Session's latest Turn completes and the Session becomes idle | If Work completes is on and the completion mark is older, deliver "Session completed" with the Session title and update the mark. |
| Master on, app in background | The latest Turn fails, or stops on a usage limit ([limit recovery](limit-recovery.md)) | If Work completes is on, deliver "Session failed" or "Usage limit reached" once for that attention key. |
| Master on, app in background | A new approval or question waits in a Session | If Input is needed is on, deliver "Approval needed" or "Input needed" once for that attention key. |
| Master on, app in foreground | Any of the events above | Deliver nothing and update the completion mark, so the event is not replayed later. In-app toasts are not part of R6. |
| Notification shown | User clicks it | Reveal the window, reopening it if it was closed under the continue policy, focus it and open that Session. Show the Session's current state even if the request was already answered. Clicking never answers anything. |
| Notifications shown | App comes to the foreground | Remove every shown notification and clear the Dock badge. |
| Master on | System permission is withdrawn | Deliver nothing. The Notifications page, when open or opened, reads the permission again and shows that notifications are not allowed. |

The app is in the background when its window is hidden, minimized or closed under the continue policy ([window close](window-close-and-quit.md)), or another app is in front. The Dock badge counts the notifications currently shown.

## Commands and events

- Read and save notification preferences.
- Read the system permission and request it.
- Deliver a notification with its Session, kind, title and body.
- Remove one Session's notification, or all of them, and set the Dock badge count.
- A host event reports a clicked notification with its Session; another reports that the app came to the foreground.

Observation uses the committed Session snapshot and event stream the UI already reads. It keeps running while the window is hidden or closed under the continue policy.

The preferences are one saved value, `notifications`, with the three switches. The host owns permission, delivery, removal, the badge, clicks and the foreground: it shows nothing while its window is shown, not minimized and focused, and a click, a Dock reopen or the window gaining focus removes every shown notification, also ones an earlier run left; once nothing can be shown, coming forward asks macOS nothing. A delivery that waited on macOS while the app came forward or its notification was removed takes back what it showed. A click that starts the app waits in the host until the window takes it. macOS's notification center is used only from an installed app bundle; an unbundled build reports notifications as unavailable, and acceptance builds record deliveries instead ([native testing](../testing-native.md)).

## Invariants

- The first observation of a Session after startup or reconnect never notifies. An event already handled before a restart is not delivered again.
- A Turn stopped by the user and a silent maintenance Turn never notify completion. A failed Turn notifies failure, not completion.
- An archived Session never notifies, and archiving removes its shown notification. A deleted Session's notification goes too.
- Repeated snapshots with the same attention key notify once. A new approval or question in the same Turn has a new key. A settled Turn's key is the Turn and its settle time, so a Turn resumed after a limit or a restart can notify again. The first observation counts every settlement its snapshot already contains as handled, judged by the snapshot's state rather than when it arrived, so a settlement committed after it still notifies; a Session that first appears afterwards is new or restored, and restoring changes no Turn. A completed Turn notifies once the Session is idle, not while a queued message starts the next Turn.
- An answered Request never notifies, also while the provider has not acknowledged the answer. A Session stopping when the observation starts never notifies completion for that Turn.
- With the master off, a category off, or permission not authorized, nothing is delivered.
- The rules read only Sessions, Turns and Requests, never the provider, so they hold for every provider, OpenCode included (GEN-302 slice 8). A provider that reports no usage limit, as OpenCode does not ([limit recovery](limit-recovery.md)), notifies that Turn's failure instead of Usage limit reached.
- A notification shows the Session title and a fixed kind title, never prompt text, tool input or file content.
- A delegated child Session ([session delegation](session-delegation.md)) does not notify the completion, failure or usage limit of its task's work: its result reaches the parent's agent as a delivery Turn, which notifies as any Turn. Its pending approval or question notifies, with the child's title, tagged with its parent, so a click opens the parent, where the user follows the child (the owner's answer of 2026-12-07, GEN-69). The parent's Turn that the message telling its agent of that Request starts, sent by the child, notifies its completion and failure as any Turn's (the owner's answer of 2026-12-08, superseding the earlier one that kept its completion silent). A child whose parent the observation does not hold (deleted or archived) is its own target.
- Two exceptions, where no parent hears of the result (the lead's decision of 2026-12-07 on an edge the owner left open, GEN-69): a child whose parent no longer exists (archived or deleted) notifies every settlement like any Session, and so does a Turn the user's own message started in a child, which can only follow its settled task. A task's Turn is started by its brief or by the parent's agent's later message, which name the parent as their sender; the user's own message names none. A later message from the parent's agent starts a new task, whose Turn is silent again. A Turn another Session's agent started in a child by its message reaches that agent, not the parent, and notifies like any Session's (sixth outside review). A provider's own continuation in a child after its task settled is still silent: nothing the window holds says whether the child's task still ran when that Turn started.

## Failure modes

- Permission denied: the page says that notifications are off for ByteBite Code in macOS and how to allow them in System Settings › Notifications. The master switch stays off.
- Permission denied or unavailable while the saved master is on: the page says why as above, the master can still be turned off, and the category switches show their saved values, disabled. Turning the master on reads the permission; the page says it is asking macOS only while macOS will ask.
- Permission unavailable, for example an unsigned development build: the page says notifications are unavailable in this build.
- A failed delivery changes nothing else: the Session event and its sidebar state stay as they are.
- No silent maintenance Turn exists yet, so that rule has nothing to filter today.
- A click for a deleted or archived Session opens the app on New session and says that the Session no longer exists.

## Windows delivery

A Windows installation needs a Start menu shortcut carrying the app identifier.
Without that identity the host reports delivery unavailable. If permission is
denied, point to Settings › System › Notifications › ByteBite Code. Clicking a
toast while the app runs opens the corresponding Session. Quit retires the
toasts because this build cannot route a notification click after exit.
The Windows taskbar overlay counts Sessions with a shown notification.
Show 1 through 99, use `99+` above that and clear the overlay at zero.
Installed delivery, activation, removal and taskbar appearance still need
a real Windows installation check.

## Differences from the reference

T3 Code offers a notification mode with sound, a separate in-app toast switch and a guest-request kind. R6 covers native notifications only, so sound, toasts and guest requests are out. T3 Code's single mode control is shown as the approved master and two category switches. T3 Code notifies only while its window exists; ByteBite Code also notifies while the window is closed under the continue policy, because work continues then. Nothing is delivered after Quit.

## Open questions

None.

## Acceptance

Exercise background completion and a blocked permission state. Verify the destination when the Session still exists and when it was removed before the click.
