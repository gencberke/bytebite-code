# Provider runtime lifetime and background tasks

Status: agreed

D-64 governs runtime lifetime. See [Claude after Stop](#claude-after-stop)
for the background continuation decision.

Source: [D-62](../decisions.md#d-62-daily-one-session-work-is-consolidated-before-m2),
D-30, D-64 (replaces D-31), D-50, D-51; inventory O9 and
O15. T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
`apps/server/src/orchestration-v2/` (`ProviderSessionManager.ts`,
`ProviderSessionTransitionPolicy.ts`, `ProviderContinuationService.ts`,
`ProviderRuntimeRecoveryService.ts`, `Adapters/CodexAdapterV2.ts`,
`Adapters/ClaudeAdapterV2.ts`) and
`packages/shared/src/orchestrationV2PendingBackgroundWork.ts`. Installed
provider behavior and its limits are in the
[findings](../reference/runtime-lifetime-and-right-panel-findings.md)
(Claude Code 2.1.330, Codex CLI 0.171.0). Tracked in
[GEN-247](https://linear.app/gencberke/issue/GEN-247).

## Purpose

Say how long a provider runtime lives, how a Session uses one across Turns,
what happens to work a provider leaves running after a Turn, and how the
provider continues by itself when that work ends. It replaces the rule that a
runtime is started for a Turn and released when the Turn settles.

It does not change what a Turn, a Request or the queue is
([Session lifecycle](session-lifecycle.md), [queued messages](queued-messages-draft.md)),
how a Session continues after a restart
([Session continuation](session-continuation.md)), or what happens when the
window closes ([GEN-76](https://linear.app/gencberke/issue/GEN-76)). Here a
subagent that outlives its Turn is a background task with a label and a state;
[provider subagents](provider-subagents.md) shows its own work as a child entry
in the conversation, in place of the task's row.

## Entities

| Entity | Identity, owner and lifecycle |
| --- | --- |
| Owned process | One provider process and everything it launched, under one launch job, with one durable owned-runtime record. Identified by its launch target and a generation that is never reused. It belongs to no Session and no Turn. The record is written before the process may work and removed only when its cleanup is confirmed. |
| Provider runtime | An owned process together with the adapter's live connection to it. It has a launch identity: the provider instance, the executable version frozen at launch, the profile and its environment, and whatever else the provider fixes at launch. States: opening, ready, closing, gone. A runtime is **stale** when its launch identity no longer matches what a new launch would use. |
| Attachment | A Session's use of a runtime: the Session, its provider conversation reference and the runtime's generation. A Claude runtime has one attachment. A Codex runtime may have several, one per Session of the same provider instance. An attachment is **busy** while its Session has an active Turn, **pinned** while its Session has a live background task or a pending Request, and **quiet** otherwise. |
| Turn | As today, with an **origin**: `user` for a message the user sent, including a restart continuation, or `provider` for work the provider began by itself after a background task ended. A provider-origin Turn has no user message; its first Item is a notice naming the task that ended. Every Turn saved before this spec is user-origin. At most one Turn of a Session is active. |
| Background task | Work a provider keeps running after the tool call that started it has returned. Owned by its Session. It has our id, the provider's id for it (valid only for one runtime generation), the Turn and Item that started it when known, a kind (`command`, `agent` or `other`), a label, start and end times, a state and a bounded output tail. It is durable: it survives a relaunch as a record, never as running work. |

Background task states:

| State | Meaning |
| --- | --- |
| running | The provider reports it alive on a live runtime. |
| stopping | A Stop was sent and the provider has not confirmed the end. |
| ended | With a reason: `exited` (and the exit code when the provider reports one), `stopped` by the user, `closed` with the application on Quit, `lost` with its process, or `unknown` when the provider stopped reporting it without an end. |

The output tail keeps the most recent 256 KiB with a count of what was dropped,
and says whether the provider reports output while the task runs or only at its
end. Output added to a live task is saved beside its record, before it is shown,
and joins the record after 64 KiB or 512 additions or when the record changes.
An older build reads the tail without additions that have not joined it yet.

## States and transitions

### Runtime and attachment

| State | Trigger | Result |
| --- | --- | --- |
| Session without a runtime | A Turn is accepted | Open a runtime with the Turn's settings, or attach to the instance's Codex runtime, resume the stored conversation as today, then send the Turn. |
| Attachment quiet or pinned, runtime ready and not stale | A Turn is accepted | Apply the Turn's settings to the live runtime (see [Settings](#settings-on-a-live-runtime)), then send the Turn on it. No new process starts. |
| Attachment busy | The Turn settles | The runtime stays. The attachment becomes pinned if a task is running or a Request is pending, otherwise quiet. Requests of the settled Turn expire as today. |
| Attachment quiet | It has been quiet for 30 minutes, or more than 5 quiet capped single-process runtimes exist | Release it without a notice. The cap releases the least recently used first. The Session stays continuable and its next Turn resumes the conversation on a compatible runtime. |
| Attachment pinned | Time passes | Nothing. A runtime is never closed for idleness while one of its Sessions has a running task or a pending Request. |
| Runtime ready | It becomes stale: the provider was updated, or its profile or environment changed | It takes no new Turn. Quiet attachments are closed at once. A busy one finishes its Turn; a pinned one keeps its tasks. It is closed when it is quiet. |
| Attachment pinned, runtime stale or the Turn needs a setting only a new runtime can take | A message is sent | The message is accepted into the queue and held, with the reason that background tasks are running. It is released when the tasks have ended or were stopped; the runtime is then replaced and the conversation resumed. |
| Runtime closing | A message is sent for one of its Sessions | The Turn waits for the confirmed end of the old runtime, then starts on a new one. A closing runtime never receives a prompt. |
| Any | The runtime's process ends by itself with no Turn active | The runtime is gone. Its Sessions' running tasks end as `lost` and their pending Requests expire. No Turn is created. The Sessions stay continuable. |
| Any | The process ends during a Turn | The Turn fails as today; tasks end as `lost`. |
| Session with a runtime | The Session is deleted | Refused while a Turn is active, as today. Otherwise its tasks are stopped, its attachment is released and, for a runtime with no other attachment, the runtime is closed before the Session is removed. |
| Application | Quit | Admission closes first. Every running task is recorded as ending with the application, every runtime is closed within the Quit time limit, and what is left is ended at the next launch. |
| Application | Launch with owned-runtime records | End every recorded process before any work can start, as today. Then every task still recorded as running or stopping ends as `lost`, or as `closed` when a Quit had recorded it. Nothing is started on their behalf. |

A Codex runtime is shared by the Sessions of one provider instance. It closes
when it has no attachment left and has been quiet for 30 minutes. The cap of 5
counts quiet runtimes of providers that opt in to capping single-process
runtimes (Claude Code, Antigravity and OpenCode); Codex's shared runtime is
excluded. Releasing one attachment unloads that conversation and never ends the
process while another attachment is busy or pinned.

### Settings on a live runtime

| Provider | Applied to the live runtime | Needs a new runtime |
| --- | --- | --- |
| Codex | Model, effort, sandbox, approval policy, working folder and collaboration mode, acknowledged for the thread before prompting and sent with each Turn. | A changed executable, profile or environment. |
| Claude Code | Model, effort and permission mode, each by its control request before the prompt is written. | A changed executable, profile, environment or workspace, and a change of the tool restrictions that are launch arguments (entering or leaving Plan). |

A live setting counts as applied only when the provider acknowledges it. Claude
sends only settings whose applied value differs or is unknown and waits up to
15 seconds per control request for its matching acknowledgement. The prompt is
written after every acknowledgement. On refusal or timeout the prompt stays
unsent on that runtime. An unpinned attachment is replaced after confirmed
cleanup, and the same Turn starts on the new runtime with the settings as launch
arguments. A pinned attachment stays alive and the Turn fails with the
enforcement-conflict message. The user's message stays in history. The effective
settings the provider reports for the Turn are still verified as today.

### Background tasks

| State | Trigger | Result |
| --- | --- | --- |
| Turn active | The provider reports work that continues in the background | A background task is recorded as running, linked to the Item that started it. |
| Task running | The provider reports output, or a client asks for it | The tail is updated. Where the provider gives output only on request, the engine asks at most once a second while a client is reading it and once when the task ends. |
| Task running | Its Turn settles | Nothing changes for the task. The Session reports that it has background work. |
| Task running | The user stops it | State stopping; the provider's own stop for that one task is sent. On confirmation it ends as `stopped`. Without confirmation within 5 seconds it stays stopping and says the stop was not confirmed. |
| Session has running tasks | The user stops all of them | Each is stopped as above. Where that cannot be confirmed and no Turn is active, the attachment is released, which ends them. |
| Task running | The provider reports its end | It ends as `exited` with the reported code, and the row of the Item that started it shows the end, whether or not that Turn is loaded in a client. |
| Task running | The provider no longer lists it and reported no end | It ends as `unknown`. |
| Turn active | The user stops the Turn | The Turn is interrupted. Running tasks are not stopped. |

The conversation shows a running task at its original work item while its Turn
is active. A task that ends at or before the Turn settles folds with the work.
Expanding the Turn shows its outcome and output there, including a failed exit.
A task still running when the Turn settles stays visible below the Turn line.
When it ends, its work row folds and its end line opens the provider-origin
continuation, when present in the timeline, or sits below the owning Turn's
answer and changes. The engine records whether the owning Turn was already
settled at the first terminal task event. Only older records use wall times
for this comparison and keep the end line if the settlement time is missing.
Expanded task output can be retried after a read error.

### Continuation

| State | Trigger | Result |
| --- | --- | --- |
| No Turn active, a task ended | Claude begins work by itself | Before any of that work is shown or any Request is made actionable, a provider-origin Turn is created. Its first Item names the ended task. Updates, Requests, Stop, usage and settlement then follow the rules of any Turn. |
| No Turn active, a task ended | Codex, which does not begin by itself | The engine starts a provider-origin Turn by sending the task's label, exit code and output tail as the prompt, once per task. A task the user stopped starts none. |
| The task's own Turn is still active, a Codex task ended | — | No continuation. The model awaited it in that Turn: it polls the process or stopped it itself. As in T3 Code, only a task that outlives its Turn asks Codex to continue. |
| A Turn is active, a task ended | Claude folds the end into the running Turn | No second Turn. Frames the provider attributes to the running prompt belong to it; a result that belongs to the task's notification does not settle the user's Turn. |
| A Turn is active or the queue is not empty, a Codex task from an earlier Turn ended | — | The continuation waits behind the active Turn and the queue as an entry the engine created. It is held and released by the same rules as any queued entry, including the hold after Stop. The composer's queue does not list it unless the queue is paused, when Resume or Delete is the user's choice. |
| Provider-origin Turn active | The user sends a message | As for any active Turn: queued, or steered where the provider can steer. |
| Claude has already begun a continuation in a workspace where another Session has an active Turn | Its first frame arrives | Let Claude continue. Record its Turn, show the Session as working, and preserve each Session’s independent queue, Stop and Requests. User-started Turns in separate Sessions may also share the folder under D-30. |

## Commands and events

Named by what they do; the wire shapes are generated from the engine contracts
when each slice lands.

- **Stop a background task** (Session, task) and **stop all background tasks**
  (Session). Accepted when the task is running; the outcome arrives as a task
  change.
- **Read a task's output** (Session, task): the bounded tail with its revision
  and dropped count. A client that is reading it receives changes.
- **Background tasks of a Session**: the running tasks and the 20 most recently
  ended, as a snapshot and as sequenced changes, independent of which history
  page is loaded.
- **Session control state** gains whether the Session has running background
  tasks and whether a held message waits for them. It no longer reports a
  settled Session as finishing while a healthy runtime stays; only a runtime
  that is closing blocks that Session's next Turn.
- **Turn overview** gains the origin, and its user message is absent exactly
  when the origin is `provider`.

## Invariants

1. A prompt is written only to a runtime that is ready, not stale, and whose
   generation is the one the Turn was admitted on.
2. At most one runtime works on a conversation, and at most one Turn of a
   Session is active.
3. Every frame a live runtime writes is read, whether or not a Turn is active;
   the frame and output bounds apply at all times.
4. An event is applied only when its runtime generation, Session and Turn or
   task match a live owner. An event of a closed generation changes nothing,
   and the end of an old runtime never removes its replacement.
5. An owned-runtime record exists for as long as its process may be alive. No
   provider process, and nothing it launched, survives Quit followed by the
   next launch.
6. A task recorded as running always has a live runtime of the generation that
   reported it. After a launch no task is running or stopping.
7. A runtime with a busy or pinned attachment is never closed for being quiet
   or to keep the cap.
8. The number of quiet Claude runtimes never exceeds the cap for longer than one
   closing takes.
9. Stopping a Turn never ends a background task, and stopping a task never ends
   its runtime or another task.
10. A Request is actionable only while its Turn is active, and a provider's
    request during a continuation becomes actionable only after its
    provider-origin Turn exists.
11. A Turn has no user message exactly when its origin is `provider`; a
    user-origin Turn without one is a corrupt record, as today.
12. A Codex continuation is started at most once for a task, also across a
    relaunch.
13. Sessions can run concurrently in a shared Project folder (D-30). A busy,
    pinned or quiet attachment of one Session does not block another Session
    in that folder. Each Session admits at most one active Turn.
14. The Turn's settings were acknowledged before its prompt was written, or the
    Turn did not start.

## Failure modes

| Failure | Required behavior |
| --- | --- |
| The 30 minutes pass at the moment a message is accepted | The close and the send decide on one runtime generation. Either the Turn starts on the live runtime and the close is abandoned, or the runtime closes and the Turn starts on a new one. The prompt is never written to a closing runtime. |
| A live setting is refused or times out | As in [Settings](#settings-on-a-live-runtime): replace, or fail before the prompt. |
| The provider does not confirm a task's stop | The task stays stopping and says so. Stop all remains available. |
| The process dies while a task runs | The task ends as `lost`; no continuation is started; the next message resumes the conversation. |
| The shared Codex process dies | Every attached Session is treated as above, each on its own: active Turns fail, tasks end as `lost`. |
| A runtime does not close within its time | Its record stays, and work that needs a new runtime for that Session is refused until cleanup is confirmed, as today. |
| Quit does not finish within its limit | The application exits; the next launch ends what is left before any work starts. |
| A provider reports a task the engine did not see start | It is recorded as running with what is known, without an origin Item. |
| A continuation's first frame and a user's message arrive together | One Turn becomes active. Either the message's Turn starts and absorbs or precedes the wake, or the provider-origin Turn starts and the message is queued. No frame is applied to both. |
| Output arrives for a task whose Turn is folded, off-window or not loaded | The task changes; clients that show it update, and nothing is read from history to apply it. |

## Differences from the reference

- **At most 5 quiet capped runtimes are kept.** T3 Code keeps a quiet session
  30 minutes, as here, but has no cap. The owner chose 30 minutes and 5 on
  2026-11-24 because each quiet single-process runtime (Claude Code,
  Antigravity, OpenCode) holds its own process memory (~275 MiB for Claude).
- **A pinned runtime has no time limit.** T3 Code releases a session with
  pending work after four hours without provider activity. Here it stays until
  the task ends, the user stops it, the Session is deleted or the application
  quits (D-62).
- **Permission mode is applied to the live Claude runtime.** T3 Code replaces
  the runtime for a permission change. The installed CLI accepted the change on
  a live process, so only launch-time tool restrictions need a new runtime
  (D-62).
- **One task can be stopped from the interface.** T3 Code's adapters can stop
  one task but its interface offers only a thread-wide Stop (D-62).
- **No strip above the composer and no tab.** T3 Code lists running background
  work in a strip above the composer. The owner decided on 2026-11-24 that the
  Session popover lists the tasks with their Stop, the sidebar marks the
  Session, and the conversation carries the task's row, where its output is
  read, and a line when it ends (D-62, as amended).
- **Tasks are durable records.** A relaunch shows which tasks ended with the
  application; T3 Code clears its rosters at recovery.
- **No continuation is queued for lost work.** T3 Code may queue one after a
  server restart, by a setting. Restart continuation of an interrupted Turn is
  unchanged.
- Left out: provider-native subagents as child Sessions (M2), goals, idle
  compaction, and moving a foreground command into the background from the
  interface.

## Implementation slices

Each leaves `main` working; behavior specs are amended with the slice that
changes them ([Session continuation](session-continuation.md),
[Session lifecycle](session-lifecycle.md), [Codex](codex.md),
[Claude Code](claude-code.md), [queued messages](queued-messages-draft.md)).

1. **Process, attachment and Turn are separate in the provider interface**,
   with today's lifetime: open, send, close for each Turn.
2. **A runtime is read for its whole life**, with generation fences, process
   loss outside a Turn, and Quit closing every runtime.
3. **A follow-up uses the live runtime**, with the 30 minutes and the cap; one
   runtime per Session for both providers. Until slice 7, every Codex runtime
   is also its own process, so the cap counts every quiet runtime of either
   provider. A Claude Turn that changes a launch setting closes the attachment
   and resumes on a new runtime. Codex also closes an attachment after a
   native session grant that the approval UI promises will end with the Turn.
4. **Claude applies model, effort and permission changes live** before the
   prompt. Each change requires a matching acknowledgement within 15 seconds.
   If that fails, the engine resumes the same Turn on a replacement when the
   attachment is unpinned, or fails the Turn and keeps the pinned attachment.
   Entering and leaving Plan still change the launch-time tool restrictions.
5. **Background tasks**: detection, the durable record, output, Stop, and the
   truth after Quit and loss.
6. **Provider-origin Turns**: Claude's own continuation and the engine's for
   Codex.
7. **One Codex runtime per provider instance.**

When Stop wins before a provider takes the prompt for writing, the accepted
message stays in history and the Turn settles as interrupted without sending
a model prompt. Once the provider has taken the prompt, Stop uses its native
interruption path.

### Slice 5 engine and host

The engine and host expose task headers through `read_background_tasks` and
sequenced `backgroundTaskChanged` updates. A Session roster contains the live
tasks and the 20 most recently ended. An optional Item filter finds the tasks
for a historical row. Claude and Codex continuation Turns and their history
overviews carry the ending task's ID when known. A task ID filter takes
precedence over the Item filter and finds a task in its Session even after it
leaves the roster. Older Turns can omit the ID. The output read is scoped by
Session and task, and its revision matches the header. Re-reading live Claude
output requests a refresh at most once per second per task. A separate final
read is attempted when a Claude task ends.

Folded shell tasks use the same compact command names as tool rows across the
timeline, Session details and held queue. Keep the original label for delivery
and the literal command in expanded details when available. Shortening a
label never changes task identity, Stop targeting or the approval prompt.

Codex uses its thread-scoped terminal roster and termination RPCs and command
Item notifications. The adapter distinguishes foreground calls from commands
that survived model progress or Turn completion as described in the
[Codex spec](codex.md). It can deliver output deltas and a final aggregate, but
the inspected protocol has no direct live-output read for these terminals.
Claude tracks the background roster and task lifecycle, and uses its task
control requests for Stop and output.

A Codex native Turn-scoped grant can persist on the attachment. The inspected
protocol has no grant-revocation RPC. When a Turn has used such a grant, the
attachment is retired for prompting. Its existing tasks can finish, be read,
or be stopped. Queued user work starts after cleanup on a fresh attachment.
This uses the scopes already approved by the user and does not add a grant.

### Slice 6 engine and history

A Claude task notification identifies the ended task. The attachment waits for
evidence that a root run began, such as initialization, root model output, a
blocking Request or a task-origin result reporting model work. It carries the
first frame into the new Turn only after the engine commits the Turn and its
notice on that Session and generation. If a user Turn has already been admitted,
Claude's leading work can be handled on that Turn while the adapter keeps its
own settlement separate from the user's prompt result.

Explicit Codex command completion or failure can create a queue entry. The
same transaction records the first confirmed exit and appends its continuation
behind the existing queue. A task Stop prevents this entry even if completion
races the stop acknowledgement. A roster disappearance alone cannot queue work.
Dispatch reads the saved task's label, exit code if available, and bounded output
tail, then commits queue removal, the provider-origin Turn and its notice before
sending. A retired attachment closes before dispatch. An already queued entry
survives restart under the ordinary queue hold.

History without an origin field decodes as user-origin. The overview of a
provider-origin Turn carries its opening notice in place of a user message.
Startup interrupts an unfinished provider-origin Turn without offering to
repeat it; automatic restart continuation applies to eligible user-origin Turns.

### Slice 7 shared Codex process

The engine owns one conversation-serving Codex app-server per provider
instance. An owned process has one job and one durable record, even when
several Sessions use it. Each attachment has its own generation and native
thread route. Workspace and Turn settings belong to that route. The server
can run several native Turns concurrently, including in the same folder.
Entering or leaving Read only replaces that Session's attachment so Codex
applies the right tool restrictions. Other Sessions keep using the same
process without waiting for active Turns to finish.
Inspection, title and usage probes still have separate bounded ownership.

The shared host can stop accepting work before a Session observes the process
exit. A follow-up still waiting on that attachment keeps its Turn and controls
through cleanup. It resumes the saved conversation once on a fresh host unless
stopped. This handoff never replays a prompt that might have reached Codex.

The connection assigns a unique wire id to each client RPC and addresses
incoming requests by thread, Turn and server id. Response permits are claimed
at the shared writer. A completely addressed late command frame can update a
task from an earlier Turn on the same attachment. Closing one attachment
retires its RPC and request routes without closing a sibling.

Codex's default unsubscribe delay retains native thread state and grants
after the reply. ByteBite Code sets `thread_unload_delay_secs` to zero at start and
resume and waits for `thread/closed` or a `notLoaded` reply before it can
reattach. A release with known live terminals also sends the thread-scoped
cleanup request. If the thread unloads before cleanup is confirmed, the
attachment loses track of those tasks and records them as `lost`. Other
attachments can keep using the host. Job-wide cleanup still owns any descendant that can only
be identified by its process coalition. The protocol exposes no Session
ownership for a detached OS child. This distinction applies even when the
process stays alive for a sibling.
If a native unload stalls, the attachment stays closing. The engine can
finish cleanup by ending the process once all of its routes are closing.

After the last ordinary attachment releases, the host may remain ready for
30 more idle minutes. Deleting its last attached Session and replacing a
stale host close it after release. A stale host takes no new attachment or
prompt and waits for existing Turns and tasks before closing. A process
failure ends all current attachments independently. The same ownership
record covers a host while it is unattached and during Quit or startup
recovery.

## Claude after Stop

Owner, 2026-12-12 ([GEN-285](https://linear.app/gencberke/issue/GEN-285)).
Stop interrupts the working Turn. A background task can outlive it. When
Claude starts work on its own after that task ends, record the provider-origin
Turn in the owning Session. Do not terminate the shared runtime or its other
tasks to suppress that wake. User input held by Stop still waits for Resume.
A Codex follow-up initiated by the app waits in the paused queue.

## Acceptance

Follow two compatible Turns and a background task through settlement. Verify the adapter-specific reuse boundary and cleanup after Quit or process loss.
