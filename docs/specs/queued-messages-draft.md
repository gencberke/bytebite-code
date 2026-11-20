# Queued messages — draft

Status: draft. D-39 establishes FIFO advancement after normal completion and
retention with pause after Stop, failure, or application restart. D-51 settles
the desktop queue actions. Editing and reordering are outside M1. The queue
composite and its copy still need design acceptance.

Sources: [D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements),
[D-51](../decisions.md#d-51-queued-work-pauses-on-stop-and-recovery) and the
[J04 work-control research](../reference/journey-j04-work-control-findings.md).
T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` has a `queue.resume`
command and a Stop command with a hold-queue option. The desktop queue offers
Resume and has no separate Pause action. Sources read were
`packages/contracts/src/orchestrationV2.ts`,
`apps/web/src/components/chat/QueuedRunsControl.tsx` and
`apps/server/src/orchestration-v2/Orchestrator.ts`.

A Session owns an ordered durable queue independently of selection. Enqueue
captures text, provider/model/effort, and the next-message work modes (or the
provider's default modes), as described under captured work modes below.
Removing an entry succeeds only before dispatch. Direct sends cannot pass
older queued entries. Each accepted command is deduplicated by command ID.

The desktop offers explicit Resume for a paused queue with waiting entries and
has no separate Pause action. Enqueueing never clears a pause. The engine's
programmatic `PauseQueue` command holds waiting work without interrupting the
active Turn. A Stop accepted while a Turn is working, or after its terminal
event while that Turn is still the latest and entries remain queued, pauses the
queue even if completion wins the terminal race. The desktop enables Resume
once the current Turn has ended, and the engine refuses Resume during Stopping.
Dispatch after Resume and normal completion waits for the provider process to
return and be reaped. Selecting a different Session does not change this.

Queue dispatch atomically removes the head and creates its Turn and user message
before starting the provider. A crash after this transaction is represented as
an interrupted Turn, not replayed automatically; remaining entries are paused.
The queue is also paused, without removing its head, when dispatch cannot verify
the Session's original provider instance, continuation identity, workspace
availability, or the version gate. If another
Turn owns the workspace, retry requires Resume. An obstacle that refuses a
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

The current slice persists the queue in the Session summary payload, using a
default for older saved histories. This is an implementation choice to revisit
when paged history and multiple provider instances are integrated. The scripted
peer exercises the engine's ordering and recovery paths. Installed-provider queue
continuation and owner-approved presentation remain open.

## Provisional default Codex UI integration

R5 projects durable queue entries from the sequence-fenced Session summaries into
the shared queue dock. Enqueue, delete and Resume dispatch engine commands; their
receipts never optimistically add, remove or resume a visible entry. Navigation
keeps each unsent draft separate, and a refused or transport-uncertain enqueue
keeps its draft. The source closes with the Session connection and cannot issue
later work or detail reads.

The historical first real UI slice captured the latest actual Turn's model and effort. It shows
the exact runtime-mode string stored on each queued message. The summary carries
the next-message work modes (`nextWorkModes`); permission and Plan changes are
connected as described under captured work modes below. Future model changes,
steering and queue attachments remain outside this connected slice.
The existing mode and model controls remain available in the simulated source.
A current matching provider catalog is required by the queue source to enqueue;
a cached display catalog cannot supply a current selection. The engine remains
the final authority on version, workspace, provider identity and queue dispatch.

Historical native checks with the scripted provider covered FIFO, Stop, restart,
failure and explicit Resume. The [assembled mode integration](../journeys.md#assembled-mode-integration--2026-11-16)
records those results and the binary identity. The [earlier queue checks](../journeys.md#r5-j04-durable-queue-controls)
include the visual comparison.
This section is provisional and does not approve the pending queue composite.

## Captured work modes (2026-11-16)

GEN-19 extends the connected mode slice above. A provider supplies its native
permission catalog and Plan support. ConfigureWorkModes updates a draft or the
next-message selection of a saved Session; it does not mutate active Turns or
already accepted queue entries. The next selection is durable Session summary
state. Each Turn and queued message carries its own structured modes alongside
the human-readable permission label. Queue dispatch uses the captured selection,
including after restart. A legacy queue entry without structured modes uses the
original provider default, never a later composer selection. A missing original
provider pauses the queue without changing ownership; an unsupported captured
mode is refused rather than replaced. Draft commands are fenced by provider and
draft revision. Model/effort changing, steering and queue editing/reordering are
outside this mode extension. The
[mode journey](../journeys.md#gen-15-and-gen-19-provider-work-modes) records
assembled evidence. The later model, effort and steering paths are described
below.

## Captured model and reasoning effort

When a saved Session has an explicit [next-message selection](session-continuation.md#next-message-model-selection),
enqueue checks the request against that setting. A mismatch refuses the enqueue
so the draft can be submitted again with the current selection. Each accepted
queue entry retains its captured model and effort through later changes and
restart. Dispatch uses those choices on the original provider conversation.
