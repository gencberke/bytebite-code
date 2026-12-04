# Queued messages

Status: implemented. D-39 establishes FIFO advancement after normal completion and
retention with pause after Stop, failure, or application restart. D-51 settles
the desktop queue actions. Editing and reordering are outside M1.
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

The desktop offers explicit Resume for a paused queue with waiting entries and
has no separate Pause action. Enqueueing never clears a pause that holds
entries or that `PauseQueue` set. The engine's
programmatic `PauseQueue` command holds waiting work without interrupting the
active Turn. A Stop accepted while a Turn is working, or after its terminal
event while that Turn is still the latest and entries remain queued, pauses the
queue even if completion wins the terminal race. Stop, failure and restart
recovery pause only waiting entries: with none waiting they pause nothing, and a
pause already in place keeps its reason. A pause that follows the user's Stop
reads "Stopped by the user" however the Stop settles, also when a background
task's continuation is queued after it; a failure, or an interruption the
engine records itself, reads "The previous Turn did not complete normally"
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
and work modes, and reads the bounded task output when it dispatches. The entry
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

The queue is a thin tray on top of the composer, like the task tray: one row
per entry with its text and captured settings, Steer and Delete; a paused queue
adds a row with its reason and Resume. Under the task tray it continues that
tray. The dock summarizes each entry's captured settings. Enqueue captures the
next-message model and effort, work modes and any
[prepared attachments](message-attachments.md). The dock offers
[Steer](session-continuation.md#steer-an-active-turn) for text-only entries when
the active Codex Default Turn accepts guidance. The queue source requires a
current matching provider catalog to enqueue. A cached display catalog cannot
supply a current selection. The engine remains the final authority on version,
workspace, provider identity and queue dispatch.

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
