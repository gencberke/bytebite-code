# Queued messages — draft

Status: draft implementation seam for M1 mock coverage. D-39 establishes FIFO
advancement after normal completion and retention with pause after Stop, failure,
or application restart. Queued model selections are retained; editing and
reordering are outside M1. The precise controls, copy, and other choices below
are provisional and still need owner and design acceptance.

Sources: [D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements)
and the J04 work-control research. The comparison read T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`; it did not run the reference app.

A Session owns an ordered durable queue independently of selection. Enqueue
captures text, provider/model/effort, and the next-message work modes (or the
provider's default modes), as described under captured work modes below.
Removing an entry succeeds only before dispatch. Direct sends cannot pass
older queued entries. Each accepted command is deduplicated by command ID.

The provisional queue offers explicit Pause and Resume. Enqueueing never clears
a pause. A Stop accepted while a Turn is working, or after its terminal event
while that Turn is still the latest and entries remain queued, pauses the queue
even if completion wins the terminal race. Resume during Stopping is refused; after cleanup, Resume may
start the first entry. Normal completion advances only after the provider process
has returned and been reaped. A selected different Session does not change this.

Queue dispatch atomically removes the head and creates its Turn and user message
before starting the provider. A crash after this transaction is represented as
an interrupted Turn, not replayed automatically; remaining entries are paused.
The queue is also paused, without removing its head, when dispatch cannot verify
the Session's original provider instance, continuation identity, workspace
availability, or the version gate. If another
Turn owns the workspace, retry requires Resume. No silent cross-provider
conversation fallback is permitted. Queue deletion versus dispatch has one
winner; deleting an already dispatched entry is rejected.

Shutdown fences new queue kicks and waits for scheduled kicks to release their
engine and store ownership, including kicks that find no queued entry. Concurrent
shutdown callers each wait for this boundary. A cancelled legacy version callback
that owns no store or process resources may finish independently.

The current slice persists the queue in the Session summary payload, using a
default for older saved histories. This is an implementation choice to revisit
when paged history and multiple provider instances are integrated. The scripted
peer proves the engine's ordering and recovery paths; real-provider continuation,
the assembled desktop controls, and owner-approved presentation are unverified.

## Provisional default Codex UI integration

R5 projects durable queue entries from the sequence-fenced Session summaries into
the shared queue dock. Enqueue, delete and Resume dispatch engine commands; their
receipts never optimistically add, remove or resume a visible entry. Navigation
keeps each unsent draft separate, and a refused or transport-uncertain enqueue
keeps its draft. The source closes with the Session connection and cannot issue
later work or detail reads.

This first real UI slice captures the latest actual Turn's model/effort. It shows
the exact runtime-mode string stored on each queued message. The summary carries
the next-message work modes (`nextWorkModes`); permission and Plan changes are
connected as described under captured work modes below. Future model changes,
steering, queue attachments and an explicit Pause control remain outside this
connected slice; their M1 obligations stay open.
The existing mode and model controls remain available in the simulated source.
A current matching provider catalog is required by the queue source to enqueue;
a cached display catalog cannot supply a current selection. The engine remains
the final authority on version, workspace, provider identity and queue dispatch.

Affected native FIFO, Stop/restart/failure and adjacent continuation checks pass
on the assembled tree; the [journey record](../journeys.md#r5-j04-durable-queue-controls)
owns identities, retained failures and partial visual comparison.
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
not added by this extension. Assembled evidence is in the
[mode extension plan](../plans/claude-engine.md#provider-mode-extension-2026-11-16).
