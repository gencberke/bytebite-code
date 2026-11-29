# Window close and explicit Quit

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `docs/user/background-service.md`.

## Purpose

GEN-76 (CL7, X20) gives the owner control over work when the last window closes. The General row already exists in `components/settings/application-settings.tsx`. The real settings source omits its value. The host already handles explicit Quit in `apps/desktop/src-tauri/src/main.rs`.

## Entities

The application owns one saved close preference, the engine and its runtime attachments. Window visibility and application lifetime are independent. The host owns the transition to closing.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Visible, continuation enabled | Close last window | Dismiss the window. The same engine continues Turns, pending Requests, queues, background tasks and normal idle-runtime expiry. |
| Background | Dock activation or open application | Show the window and reconcile from the current snapshot and sequence. Restore the selected Session if it still exists. |
| Visible, continuation disabled | Close last window | Enter the shutdown path, subject to the confirmation choice below. |
| Visible or background | Explicit Quit | Enter the same shutdown path regardless of preference. Reject new work and await cleanup. |
| Closing | Cleanup completes or its deadline expires | Exit. Startup recovery reaps remaining owned processes before new work. |
| Confirmation pending, if enabled | Cancel | Leave window and work as they were. |

## Commands and events

Set close preference(enabled) acknowledges only a saved value. Close window, Reopen and Quit are host actions. Repeated Quit joins the same shutdown. Changing the preference affects the next close.

## Invariants

Closing Settings never terminates a Session. Reopen creates zero new provider processes for already running work. Quit closes both quiet and active runtimes, preserves completed history, expires live Requests and holds queued messages. A deliberate shutdown must not offer automatic restart of work the user stopped.

## Failure modes

A failed preference write restores the saved switch and reports the error. A failed window hide leaves an accessible window. Honor the [existing shutdown deadline and installer exception](session-lifecycle.md). On forced loss use normal startup recovery.

## Differences from the reference

T3 supports a separately installed user service. D-11 only requires window-independent local work. The in-process host can stay resident until Quit, including when its last Turn finishes. D-64 already settles explicit Quit.

## Open questions

Which default and interruption prompt should ship? Recommend continuation on, with confirmation before a disabled-policy close interrupts live work. This protects long Turns and leaves explicit Quit as the existing direct exit.
