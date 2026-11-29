# Native Session notifications

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/web/src/components/ThreadNotificationCoordinator.logic.ts`, `apps/web/src/components/ThreadNotificationCoordinator.tsx`, `apps/web/src/components/settings/NotificationSettings.tsx`, `packages/contracts/src/settings.ts`.

## Purpose

GEN-77 / GEN-41 (R6) alerts the user when background work finishes or needs a reply. Existing Session settlement and Request events supply the triggers. The Notifications Settings fixture has master, Work completes and Input is needed switches. Native authorization, presentation and activation require host wiring.

## Entities

Preferences are master (initially off) and two category switches (initially enabled). OS permission is independently undetermined, authorized, denied or unavailable. A delivery key identifies a Session and completed Turn or blocking Request.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Master off | Enable | Check system permission. Ask once if undetermined. Enable delivery only when authorized. |
| Enabled and app inactive, minimized or hidden | Turn settles successfully and Session becomes idle, or new pending approval/question appears | If its category is on, deliver once with Session title and reason. |
| Enabled and app foreground | Same event | Consume the transition silently. Moving to background later never replays it. |
| Delivered | Activate notification | Reopen or focus the app and navigate by Session ID. Show current Request state even if already resolved. |
| Any | Master off, permission withdrawn, or authorization dismissed | Stop delivery. Keep category preferences and disable their controls while master is off. |

## Commands and events

Set notification preferences(master, completion, input), read/request permission, deliver(event key, category, Session ID), activate(Session ID). The host observes committed events while the window is closed under the continue policy. A repeated delivery key replaces or suppresses the earlier notification.

## Invariants

A startup baseline, archive, failed or stopped Turn, and silent maintenance completion cannot generate a completion notification. Repeated Request snapshots cannot notify twice. Notification activation never answers a Request. No prompt or tool payload is needed on the lock screen.

## Failure modes

Permission refusal explains how to enable notifications in macOS settings. Refresh status on return. Native delivery failure leaves the Session event and its unread state intact. Activation for a deleted Session opens a valid app view with an explanation.

## Differences from the reference

T3 includes additional attention kinds, sounds and in-app toasts. R6 and GEN-41 cover native background completion and input, including a blocking question. Delivery while the host has quit is outside the process lifetime.

## Open questions

None.
