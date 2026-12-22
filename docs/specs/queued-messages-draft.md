# Queued messages

Status: agreed

## Purpose

D-39 establishes FIFO advancement after normal completion and
retention with pause after Stop, failure, or application restart. D-51 settles
the desktop queue actions. GEN-293 adds editing a waiting message; reordering
stays out of scope.
[GEN-19](https://linear.app/gencberke/issue/GEN-19) records the assembled
queue, next-message selection and steering checks.

Sources: [D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements),
[D-51](../decisions.md#d-51-queued-work-pauses-on-stop-and-recovery) and the
[J04 work-control research](../reference/journey-j04-work-control-findings.md).
Upstream T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` has a
`queue.resume` command and a Stop command with a hold-queue option. The desktop
queue offers Resume and has no separate Pause action. Sources read were
`packages/contracts/src/orchestrationV2.ts`,
`apps/web/src/components/chat/QueuedRunsControl.tsx` and
`apps/server/src/orchestration-v2/Orchestrator.ts`.

A Session owns an ordered durable queue independently of selection. Enqueue
captures text, provider/model/effort, and the next-message work modes (or the
provider's default modes), as described under captured work modes below.
Removing an entry succeeds only before dispatch. Direct sends cannot pass
older queued entries. Each accepted command is deduplicated by command ID.

## Editing a queued message

`EditQueuedMessage` replaces a waiting entry's text and attachments in place
(GEN-293, T3 Code's queued edit). The entry keeps its position and its captured
provider, model, effort and work modes; only the words and files change. Its
`attachmentIds` list the message's attachments after the edit, in order: ones it
already holds and ones prepared for the Session's draft, which the edit claims.
Attachments the edit drops are deleted with their files when it commits. An
edit works on a paused queue, needs text or an attachment, is saved with the
queue and survives restart, and is deduplicated by command ID.

An entry stays editable until dispatch removes it, which is atomic. An edit
accepted while the head's start is still being checked cancels that check, as
Remove does, and the queue checks the edited head again. Once the entry started
a Turn or was removed, the edit is refused with "Queued message is no longer
queued". While a Steer of the entry is pending, the edit is refused until it
settles. A background-task follow-up, a delegated task result and a child's
Request notice offer neither Edit nor user-initiated Steer. They can be removed.

The desktop offers explicit Resume for a paused queue with waiting entries and
has no separate Pause action. Enqueueing never clears a pause that holds
entries or that `PauseQueue` set. The engine's
programmatic `PauseQueue` command holds waiting work without interrupting the
active Turn. A Stop accepted while a Turn is working, or after its terminal
event while that Turn is still the latest and entries remain queued, pauses the
queue even if completion wins the terminal race. A message queued while the
Turn is Stopping enters the same hold immediately, even when the queue was
empty at Stop. A late Codex background completion or delegated result on
that runtime also waits for Resume when completion wins an accepted Stop.
The composer stamps Queue from the Stopping view with the
Turn ID, including while the Stop receipt is pending and before preparing
attachments. The same Turn may already have completed when the command
arrives. The message still waits for Resume. A newer Turn refuses the old
command without consuming the draft or pausing the new Turn's queue.
An unconfirmed earlier Queue cannot be rewritten with a new Stop target.
Keep that draft and wait for Stop to settle before retrying the original
command. A fresh draft can still enter the paused queue.
Stop, failure and restart
recovery pause only waiting entries: with none waiting they pause nothing, and a
pause already in place keeps its reason. A pause that follows the user's Stop
reads "Stopped by the user" however the Stop settles, also when a background
task's continuation is queued after it; a failure, or an interruption the
engine records itself, reads "The previous turn did not complete normally"
(GEN-285). An automatic pause left on an empty
queue (by older saved Sessions, or after its entries were removed) holds
nothing, so the next accepted direct send or enqueue clears it (GEN-243). The desktop enables Resume
once the current Turn has ended, and the engine refuses Resume during Stopping.
After Resume or normal completion, dispatch uses the ready runtime if it can
apply the head’s captured settings. When replacement is needed, the new prompt
waits for confirmed cleanup in its Session. Selecting a different Session does
not change this. The queue can advance while another Session in the same
workspace is working or cleaning up.

Queue dispatch atomically removes the head and creates its Turn and opening
Item before starting the provider. A user entry opens with its message. A
Codex task continuation opens with a task notice. The engine appends that
entry with the confirmed task exit, captures the latest Turn's model, effort
and work modes (a mode the provider no longer offers becomes its default, as
in a stored queue), and reads the bounded task output when it dispatches. The entry
honors queue holds and can be removed before dispatch. It starts as a whole
Turn and is unavailable for steering. A crash after dispatch leaves an
interrupted Turn and pauses any remaining entries. The dispatched entry is
never replayed automatically.
The queue is also paused, without removing its head, when dispatch cannot verify
the Session's original provider instance, continuation identity, workspace
availability, or the version gate. An obstacle that refuses a
direct send keeps the queue head in place with the same sentence as its pause
reason; the direct refusal may add its next step, such as "Send the message
again.", where the queue offers Resume instead. While the provider updates,
the head waits unpaused instead and starts once the update ends. No silent cross-provider
conversation fallback is permitted. Queue deletion versus dispatch has one
winner; deleting an already dispatched entry is rejected.

Shutdown fences new queue kicks and waits for scheduled kicks to release their
engine and store ownership, including kicks that find no queued entry. Concurrent
shutdown callers each wait for this boundary. A cancelled legacy version callback
that owns no store or process resources may finish independently.

The engine persists the queue in the Session summary payload, using a default
for older saved histories. The scripted peer exercises ordering and recovery.
Queue continuation with an installed provider remains outside the recorded
queue verification.


If a follow-up requires a fresh attachment while existing tasks pin the old
one, it waits in the queue. It can dispatch when the tasks end and cleanup is
confirmed. The [runtime lifetime spec](provider-runtime-lifetime.md#runtime-and-attachment)
owns this hold.
## Desktop queue

The desktop projects durable queue entries from the sequence-fenced Session
summaries into the shared queue dock. Enqueue, delete and Resume dispatch engine commands; their
receipts never optimistically add, remove or resume a visible entry. Navigation
keeps each unsent draft separate, and a refused or transport-uncertain enqueue
keeps its draft. The source closes with the Session connection and cannot issue
later work or detail reads.

The queue shares the tray above the composer with questions and approvals (GEN-310): a header with
the count that folds it to the count and next message (one choice for the app
run), then one row per entry with up to two lines of its text, its images as
thumbnails, its captured settings, Steer, Edit and Delete (GEN-294); a paused
queue adds a row with its reason and Resume. Resume shows progress until the
queue moves; when the head meets an obstacle and the queue pauses again, the
row says Resume was tried just now and gives the new reason. A message held
for background tasks says which task is still running. The dock summarizes each entry's captured settings. Enqueue captures the
next-message model and effort, work modes and any
[prepared attachments](message-attachments.md). The dock offers
[Steer](session-continuation.md#steer-an-active-turn) for text and supported images when
the working Turn accepts guidance, on every provider (D-83). While a Turn works, a row that
cannot steer keeps a disabled Steer whose tooltip says why (unsupported attachments,
another message still steering the Turn, or a Turn not yet ready); the row
being steered waits with Steer and Delete disabled until its Steer settles,
and has no Edit; a provider whose `steering` capability is off (none of the
four today) and a Turn in Plan, which never opens steering (D-60), offer no
Steer. With Steer chosen as the follow-up behavior, a row Enter queued
instead says why under its text, for example "Sends after this turn. A turn
in Plan can't be steered." (GEN-292). The queue source requires a
current matching provider catalog to enqueue. A cached display catalog cannot
supply a current selection. The engine remains the final authority on version,
workspace, provider identity and queue dispatch.

Edit loads the message into its Session's composer, as in T3 Code. The
composer names the edit ("Editing a queued message") with Cancel, the row
says "Editing in the composer" with Cancel, Enter saves and Escape cancels,
while a working Turn keeps Stop. The Session's own draft waits untouched and
returns when the edit ends. The edit lasts for the app run, per Session, and
keeps the message's attachments, which the user can remove; adding new files
while editing is refused with a reason (an owner choice; the engine command
accepts them). When the message starts, is steered or is removed meanwhile,
also while a save of it awaits its receipt whatever that receipt says, the edit ends; changed text joins the Session's draft
(after a blank line when the draft has text) and the composer says
"Queued message is no longer queued. The edited text is in the draft." T3 Code
discards the edit when the thread draft is not empty; ByteBite Code keeps it.

Historical native checks with the scripted provider covered FIFO, Stop, restart,
failure and explicit Resume. The [assembled mode integration](../journeys.md#assembled-mode-integration--2026-11-16)
records those results and the binary identity. The [earlier queue checks](../journeys.md#r5-j04-durable-queue-controls)
include the visual comparison.

## Captured work modes

A provider supplies its native permission catalog and Plan support.
`ConfigureWorkModes` updates a draft or the next-message selection of a saved
Session. Active Turns and accepted queue entries keep their captured modes.
The next selection is durable Session summary
state. Each Turn and queued message carries its own structured modes alongside
the human-readable permission label. Queue dispatch uses the captured selection,
including after restart. A legacy queue entry without structured modes uses the
original provider default, never a later composer selection. A missing original
provider pauses the queue without changing ownership; an unsupported captured
mode is refused rather than replaced. Draft commands are fenced by provider and
draft revision. The [mode journey](../journeys.md#gen-15-and-gen-19-provider-work-modes) records
assembled evidence.

## Captured model and reasoning effort

When a saved Session has an explicit [next-message selection](session-continuation.md#next-message-model-selection),
enqueue checks the request against that setting. A mismatch refuses the enqueue
so the draft can be submitted again with the current selection. Each accepted
queue entry retains its captured model and effort through later changes and
restart. Dispatch uses those choices on the original provider conversation.

## Acceptance

Queue two distinct messages and verify FIFO after normal completion. Stop or restart with one waiting and check that it stays held until Resume.
