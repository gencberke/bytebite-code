> Historical record, archived 2026-11-13. Original location: `docs/specs/walking-skeleton.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](../README.md), [current status](../../status.md), [open work](../../backlog.md).

# Walking skeleton

Status: implemented (acceptance verified; coordination re-review accepted on 2026-11-11)

The original in-memory lifetime/relaunch expectations below are historical. D-24/D-25 and `durable-history.md` supersede that boundary; current A6/C6 restore truthful interrupted history while retaining the original runtime-cleanup guarantees.

Source: owner approval on 2026-11-11 of the coordinator's skeleton proposal and acceptance-first testing requirement (D-17 to D-20); existing `architecture.md` and inventory O1, O2, O3, O6, O18, P1 and CL2. Behavioral reference: T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `docs/orchestration-v2/feature-lifecycles.md` (turn completion and interruption) and `testing-strategy.md`. The checkout matched the pin when read. This spec records the approved limited slice, not the full scope of those inventory rows.

## Purpose

Prove one complete path from a first user message through the engine and a separate scripted provider process back to pixels in the native desktop app. Establish meaningful app acceptance infrastructure along that path.

State is held only while the engine process lives. This is a development milestone, with durable sessions still required in the first release. The skeleton does not claim database transactions or crash recovery.

## Scope

- A local development/test workspace and one fake provider selection are sufficient. Use a temporary folder for acceptance. No project-management or real-provider setup flow is required.
- The first message creates a Session and its first Turn. Stream an assistant message and settle the Turn on success, Stop or failure. One active Turn per Session is the limit; queueing and steering are not implemented.
- Reuse existing shell, sidebar, session, composer and timeline composites. Map generated contracts at the screen boundary. All displayed lifecycle state comes from the engine.
- Reloading the renderer reads a snapshot and resumes live updates from the same engine. Quitting and relaunching the entire app starts with no prior Session history.
- A second-message workflow, multiple concurrent Sessions, Requests, tools/file changes, checkpoints/revert, attachments, model/permission switching, settings wiring and native appearance polish are outside this package. Existing fixture coverage stays available.
- The development app makes its fake-provider/in-memory nature clear. Controls for unsupported features are omitted or disabled; they do not perform sample-data actions on the real screen.

## Entities

| Entity | Identity and ownership | Relevant data and lifecycle |
| --- | --- | --- |
| Session | Engine-allocated id | Workspace, provider selection and ordered Turns/Items; exists in memory until engine exit. |
| Turn | Engine-allocated id, belongs to one Session | User input, model selection, lifecycle and error when applicable. Active until provider terminal evidence or a process/protocol failure settles it. |
| Item | Engine-allocated id, belongs to the Session/Turn | User message and streamed assistant message; stable display order and identity across updates. |
| Provider runtime | Adapter-owned child process | Scripted external peer; launch, stream, interrupt and exit. Its handles are references, not app identities. |
| Snapshot and event sequence | Engine-owned | Current entities at a sequence and subsequent ordered changes. Both live only in this engine process. |
| Command receipt | Engine-owned, keyed by command id | Remembers acceptance or rejection during this process lifetime, so retrying delivery does not execute the same request twice. No durability claim. |

The Turn's terminal outcomes are completed, interrupted and failed. An outstanding Stop is an interrupt request on an active Turn; the UI can display Stopping without claiming a terminal outcome.

## States and transitions

| Current state | Trigger | Result and side effects |
| --- | --- | --- |
| No Session | Valid first-message command | Allocate Session, Turn and user Item; accept once; launch the scripted provider through the adapter. |
| Active Turn | Assistant output | Update the same assistant Item in order and publish the new engine state; render partial text before completion. |
| Active Turn | Stop command | Record the interrupt request and forward it to the provider; show Stopping while waiting. |
| Active Turn, including Stop requested | Provider terminal event | Flush accepted text and settle exactly once with the provider's reported outcome. A completion racing with Stop is not relabelled as interrupted. |
| Active Turn | Launch failure, malformed protocol or process exit without terminal evidence | Settle failed, retain any accepted text and expose a useful error; stop waiting on the provider. |
| Terminal Turn | Duplicate/late output or repeated Stop | Do not reopen the Turn or overwrite its terminal outcome. |
| Any live engine state | Renderer reload/reconnect | Supply a consistent snapshot and changes after its sequence without duplicate Items or a gap. |
| Any state | Explicit application quit | Shut down owned provider processes. All in-memory state is discarded. |

Window-close background behavior (D-11) remains outside this slice. Test application lifetime using explicit quit/relaunch, not by assuming that closing a macOS window quits its process.

## Commands and events

The contracts expose first-message submission, interruption and snapshot/subscription operations. Command payloads carry the relevant app ids and a command id for state-changing operations. An accepted command means the engine has accepted the operation, not that the provider has completed it.

Events identify their sequence and changed entities. Assistant updates retain the same Item identity. Adapter terminal output determines ordinary Turn settlement; detected provider-process/protocol failure is normalized into engine failure handling. The UI never invents a completion, interruption or error to make a fixture advance.

The fake provider has a small documented test protocol and scripts for success, delayed interrupt acknowledgement, a reported error and unexpected exit. This protocol is not a prediction of the future Codex or Claude adapter contract. Test controls may gate the fake peer; they must not bypass the real engine or mutate its state.

## Invariants

1. The same first-message command delivered twice does not start two Turns or processes.
2. Provider effects start after their intent has been accepted into engine state; provider I/O does not block the per-Session command path needed to process Stop.
3. Item identity and display order remain stable while text grows. The final text contains all accepted output exactly once.
4. A Turn settles once. Sending Stop, or receiving an acknowledgement of it, is not terminal evidence by itself.
5. Failure and interruption remove working/stopping indicators and retain accepted text. Transport failures cannot leave an indefinitely active Turn.
6. A renderer snapshot/subscription handoff neither loses updates nor duplicates entities. Renderer reload does not start a new provider process.
7. App quit and test teardown leave no owned provider process behind. Relaunch has no prior state at this milestone.
8. The native screen and headless tests use the same contracts, engine and adapter behavior. A fake frontend store cannot satisfy this spec.

Cover these with a few meaningful scenarios under `../testing.md`; no test-per-invariant or unit-test quota is required.

## Acceptance matrix

All A scenarios run against the actual Tauri app, real IPC and engine, with the fake provider as a child process. Enter input and operate controls through the UI.

| Id | Scenario | Observable evidence |
| --- | --- | --- |
| A1 | Submit the first message; provider streams then completes | One Session and Turn appear, partial assistant text is visible before terminal output, final text is complete, and the working state ends. |
| A2 | Stop during streaming with a gated terminal response | UI shows Stopping until provider terminal evidence, then Interrupted; accepted text remains and no further text is appended after settlement. |
| A3 | Provider reports a failure | The app displays the failure, retains prior text and leaves working/stopping state. |
| A4 | Provider exits unexpectedly before terminal output | The app displays failure and settles instead of hanging; the process is gone. |
| A5 | Reload only the renderer during a gated stream, then release the provider | The same Session/Turn/Items reappear, streaming continues to the correct final text without duplication, and the provider was not relaunched. |
| A6 | Explicitly quit during a live Turn, then relaunch | The child is cleaned up, and the relaunch has no prior Session or messages, matching D-17. |

Headless integration adds only the useful controls unavailable in normal UI: duplicate command delivery, Stop/completion ordering and a deliberately raced snapshot/subscription handoff. Contract JSON checks are justified where serialization and generated TypeScript can diverge. Reuse scenario scripts rather than constructing a second fake engine for these checks.

Inspect the connected screen in light/dark and full/reduced motion, including composer focus and Stop, in the native webview. Keep the fixture gallery functioning. Broad U1 hover/focus debt and unrelated U2 polish are not silently closed by this limited inspection.

## Failure modes and limits

Malformed output, spawn failure and unexpected child exit must reach the same failure handling as the visible error flow. Bound process waits and test timeouts; surface an error when the process cannot complete its protocol. The implementation may choose framing and timeout constants, documenting the choice without building a general provider framework.

There is no provider resume, disk recovery, event retention policy, automatic continuation or persistent outbox in this package. Full application restart intentionally discards partial and completed text. Renderer reload is a different case and must preserve the live engine state.

## Differences from the reference

The skeleton is in memory, has one fake provider, and does not include T3 Code's checkpoint, permission, queue, steering, delegation, replay-transcript or remote-client machinery. The command/event separation, app-owned ids, terminal-event semantics and real-boundary testing are retained.

## Open questions

No owner decision currently blocks this bounded package. Real-provider order/protocol, SQLite library/recovery, shared permission modes and checkpoint behavior remain decisions for their later slices. If implementation uncovers a choice that changes this scope or a user-visible behavior, report it to coordination instead of extending the package.
