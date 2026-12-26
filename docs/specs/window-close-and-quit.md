# Window close and explicit Quit

Status: agreed

[GEN-76](https://linear.app/gencberke/issue/GEN-76) covers the window-close and confirmation scenarios.

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `docs/user/background-service.md` and `apps/desktop/src/app/DesktopLifecycle.ts`.

## Purpose

GEN-76 (CL7, X20) gives the owner control over work when the last window closes. The Sessions row "Keep sessions running when the window closes" in `components/settings/application-settings.tsx` shows and saves the close preference. The host (`apps/desktop/src-tauri/src/window_close.rs`) applies it at each close and routes every explicit Quit into the one awaited shutdown in `main.rs`.

## Entities

The application owns one saved close preference, the engine and its runtime attachments. Window visibility and application lifetime are independent. The host owns the transition to closing.

- The close preference is the setting `general.keepRunning` ([settings storage](settings-storage.md#defined-keys)). Only a saved `false` turns continuation off; no value, a value that is not a boolean, or an unreadable store keeps work running.
- Live work is a working or stopping Turn, a pending Request or question, a running background task, a queue that is not held and has entries, or a first message still being admitted. Completed history and idle runtimes are not live work. The engine answers this (`Engine::has_live_work`); the host asks it only when a close would shut down.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Visible, continuation enabled | Close last window | Hide the window. The same engine continues Turns, pending Requests, queues, background tasks and normal idle-runtime expiry. |
| Background | Dock activation or open application | Show the same window. Its page stayed connected while hidden, so it shows the current snapshot and sequence and the Session it had selected, if it still exists; a missed event takes the existing resync path. |
| Visible, continuation disabled, live work | Close last window | Keep the window and ask in the window. |
| Visible, continuation disabled, nothing live | Close last window | The window closes and the application enters the shutdown path without asking. |
| Confirmation pending | Quit | Hide the window and enter the shutdown path. |
| Confirmation pending | Cancel or Escape | Leave window and work as they were. |
| Visible or background | Explicit Quit (application menu, ⌘Q, Dock Quit) | Enter the same shutdown path regardless of preference. Reject new work and await cleanup. |
| Closing | Another Quit or a close | Join the shutdown in progress. Dock activation shows nothing. |
| Closing | Cleanup completes or its deadline expires | Exit. Startup recovery reaps remaining owned processes before new work. |

## Commands and events

- Saving the preference uses the ordinary `saveSetting` command. The switch shows the saved value; it acknowledges only a saved value. A refused or failed write shows the saved value again and reports the error with the other Sessions save failures; Retry sends the refused choice again. A change affects the next close, because the host reads the preference at each close.
- Close window, Reopen and Quit are host actions. The host asks for confirmation with the window event `window-close-confirmation`; the window answers Quit with the host command `confirm_window_close` and Cancel with nothing, because the host already kept the window.
- macOS sends Dock Quit and other quit requests through AppKit's terminate. The host answers it by starting the awaited shutdown and cancelling AppKit's immediate termination; the shutdown then ends the process.

## Invariants

Closing Settings never terminates a Session: Settings is a view inside the one window, and the decision applies only when the last window closes. Reopen creates zero new provider processes for already running work. Quit closes both quiet and active runtimes, preserves completed history, expires live Requests and holds queued messages. A deliberate shutdown must not offer automatic restart of work the user stopped. Nothing here depends on the provider: every provider's runtimes, OpenCode's included, close the same way (GEN-302 slice 8).

## Failure modes

A failed preference write shows the saved switch and reports the error. A failed window hide leaves the window visible and usable and records a host error in the local error log; so does a failed confirmation request, which leaves the window open. Honor the [existing shutdown deadline and installer exception](session-lifecycle.md). On forced loss use normal startup recovery.

## Confirmation

The confirmation is the one new visible state, built with the dialog primitive and its recipe: "Stop running work and quit?", an explanation of what will stop and how to keep it running, Cancel and a destructive Quit. Focus moves into it and stays there, and returns to where it was when it closes; Escape means Cancel. See the [confirmation reference](../design/ui-implementation-checkpoint.md).

## Differences from the reference

T3 supports a separately installed user service. D-11 only requires window-independent local work. The in-process host can stay resident until Quit, including when its last Turn finishes. D-64 already settles explicit Quit.

Adopted from T3 Code's desktop lifecycle: on macOS closing the window does not quit; activating the application shows the window; activation while a quit waits on shutdown opens nothing; Dock Quit takes the same awaited shutdown as the menu. T3 Code destroys its window and creates a new one on activation; ByteBite Code hides and shows the same window, so the page keeps its state. T3 Code has no close preference and no confirmation.

Hiding the last window applies only on macOS, where the Dock and menu bar can reopen or quit the application; on platforms without a background reopen and quit surface, closing the last window follows the confirmation-or-shutdown path regardless of the preference.

## Known gaps

- Answering AppKit's terminate with a cancel also cancels a macOS logout or restart once while the application shuts down; logging out again succeeds.
- Whether macOS App Nap slows a hidden window's engine work over long periods is not measured. The native cases `C7-window-close` and `C7-window-close-confirm` verify a Turn streaming and settling while hidden, Dock reopen, Dock Quit, and the close confirmation path.

## Open questions

None. The owner accepted the built default on 2026-12-05 ([GEN-76](https://linear.app/gencberke/issue/GEN-76)): continuation on, with a confirmation only before a disabled-policy close would interrupt live work. On 2026-12-06 the owner accepted that a macOS logout or restart is cancelled once while the app shuts down (D-71). AppKit's delayed-terminate reply might remove that; whether Tauri allows it is not examined.

On Windows and Linux, Sessions settings omit the background continuation
switch. The confirmation suggests minimizing the window to keep work running.
It stays interactive over an expanded file. Cancel or Escape leaves the
preview open and the provider running. Quit uses the same awaited shutdown
as an idle close.

## Acceptance

Close and reopen the last window during work under both preferences. Check cancellation of the quit dialog and explicit Quit separately.
