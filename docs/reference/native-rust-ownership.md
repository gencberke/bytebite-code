# Native desktop ownership

The [native plan](../plans/native-rust-desktop.md) compares this candidate
with the shipped beta.1 client. Both the native window and the engine run
in one process. Adding a second surface for an action should require no
schema, storage or admission change.

| Owner | State and decisions | Boundary |
| --- | --- | --- |
| `apps/native` binary | Process startup, GPUI window and shutdown order | Opens the client host, attaches event and result receivers and passes scoped actions to the window. |
| `apps/native` presentation | Visible text and selection, composing input, layout, focus, tabs, scroll anchors, local display preferences and which bounded pages are visible | Maps gestures into actions. A tab holds an editor issued by the client. A pending indicator is a view of an action in flight. It cannot attest that a message was accepted. |
| `bytebite-code-native-client` | Host lifetime, durable local edits and attempts, fresh message proposals, delivery identity, reconciliation, connections, dispatch lanes and projections | Exposes scoped actions, bounded reads and typed outcomes. Keeps the engine handle, draft database and delivery journal private. Does not depend on GPUI or Tauri. |
| `bytebite-code-engine` | Session, Turn, queue, provider admission, authoritative command receipts and history | Verifies the destination, storage and identity before accepting work. Restores durable state and publishes events. Publishes compact Session facts for local editor type and lifetime checks. A message delivery check only reads the recorded receipt. |
| `bytebite-code-contracts` | Command and projection vocabulary | Message targets include nested attachment destinations. `MessageAttachment::sends_as_image` classifies provider image blocks without a wire change. |
| Provider adapters and platform implementations, including `bytebite-code-runtime` | Provider protocol, child processes, OS services and preview lifetime | Keep provider work and OS calls outside rendering. Platform projections do not grant storage or engine access. |

## Inside the window

The desktop window is one GPUI entity that creates the others. Put new state
with the owner of the fact, not with the code that draws it.

| Owner | Holds | Learns from others by |
| --- | --- | --- |
| `Desktop` | Tabs, panes, focus, which computer is shown, Side chat and fork placement, the frame | Typed events from its children |
| `Conversation` | One tab: draft, attachments, history and its reads, queue, requests, delivery, failed-Turn retry, attachment viewer | Shared handles and the window's direct calls |
| `Sidebar` | Rows, folds, selection reveal, Session menu, Activity | Shared handles, `SidebarEvent` |
| `Submissions` | Commands in flight, Stop holds, settings and task-stop locks, the closing gate | Results that the window forwards |
| `WindowState`, `Model`, `Notices` | The open surface and visible tabs, the engine projection, notices | Nothing. They call no other entity |
| `Responses`, `LocalArchive`, `Cards` | Typed answers, archive lists, page cards that several tabs show | Direct calls from the views that share them |

Six rules keep updates from panicking or going stale:

1. Updates go down and events go up. A child never holds `Desktop`.
2. `Model`, `WindowState` and `Notices` update no other entity, so reading
   them is always safe.
3. `Submissions` calls only those three.
4. The window delivers engine changes in a fixed order through direct calls.
   Children do not subscribe to `Model`.
5. Answers are read where they are needed. `Desktop::sync_selection` is the
   one place that writes what tabs and panels show into `WindowState`.
6. Whoever changes what a cached view draws notifies it. A notify of a
   `Conversation` draws that tab and everything around it. A notify of
   `Desktop` refreshes the whole window. A change that neither a transcript
   nor the Session list shows calls `Desktop::redraw`.

`desktop/repaint.rs` decides what a batch of engine events draws again.
`connection/changes.rs` places every event kind and every `SessionSummary`
field. History and control reach the panes of their Session. The preview and
activity time of a Session at work reach only the Activity list and an open
menu or card. A kind that is not told apart reaches the whole window. A
Session that nothing shows draws no frame.

`Desktop` and `Sidebar` build their trees inside a `Frame` view, which holds
its owner weakly. The parts of these trees stand beside each other as cached
regions (`desktop/region.rs`) and replay their last frame. GPUI sends hover,
focus, clocks and motion to the view that an element was drawn in, so these
draw one region. Streamed text draws one message or one transcript. Ages in
the Session list change together, on the next whole minute.

The seconds of a Turn at work are a live layer (`conversation/line.rs`), which
changes in the last frame without drawing a view. Assistive technology gets
ordinary text instead. A step of a reply that arrives at most 50 ms before the
next phase of the composer's caret waits for it, so one frame shows both
(`conversation/caret.rs`).

| Region | Draws | Notified by |
| --- | --- | --- |
| Navigation bar | Sidebar button, Back and Forward | `redraw`. Back and Forward are also its arguments |
| Tab strip, one for each pane slot | Tabs, their marks and the pane controls | `redraw`, the Sidebar and its clock |
| Status controls | Settings, updates, usage, Keep awake | `redraw`. The states of its timers are also arguments |
| Sidebar head and archive tray | Everything above and below the rows | `redraw`, the Sidebar |
| Transcript or new Session | The scrolling part of a tab | Its `Conversation`, its messages, streamed text |
| Foot, one for each tab | Queue, request, composer and notices | `redraw`, its `Conversation`, a field that grows |
| Right panel | `Inspector` | Its own notifies, `redraw`, the state of the page in it |
| Terminal in a remote tab | `Terminal` | Its own notifies |

Rules for a region:

- Never put one cached view inside another. A cached view that is drawn again
  also draws every cached view in it.
- Pass what can change without a notify as an argument. Another value draws
  the region in the same frame.
- A region whose content decides its size is `fitted`. GPUI cannot measure a
  cached view. A notify therefore lays it out with the window once and keeps
  the size. A change of size without a notify shows one frame late.
- A frame that is replayed has no accessibility nodes. While the platform asks
  for them, `region::show` draws everything in each frame. That is not only a
  screen reader: on macOS, any program that reads the focused element turns it
  on until the window closes. The driver reports it as `accessibility_active`.
- A frame that is replayed has no window controls. A part of a region that
  moves the window is a `region::DragArea`, mounted beside the region.
- A deadline that drawing a region sets counts only while it is mounted.
- The window itself runs in every frame. Update an entity from there only if
  something changed. `Sidebar::settle_frame` is the pattern.

The tests in `desktop/region/tests.rs` draw the real window without a screen
on macOS. They compare a replayed frame with a full one, pixel by pixel. Add
a step there for a new kind of change.

An event is lost when its sender is removed in the same update. Settle such
work before removing the tab. `settle_frame` runs before each frame because
window width, visibility, a drag and a dialog change without an event. If it
finds another selection or cover than the cached views were told of, it
refreshes them in the next frame.

## Follow a send

1. `Host` opens the engine and the local composer store. `Connection`
   supplies an initial `Model` and bounded deliveries. After an event gap a
   replacement subscription supplies a consistent projection.
2. `Composers` opens an `Editor` and its draft. A tab renders the draft and
   reports edits through that editor. A failed save preserves the in-memory
   text and the last committed row. A send that cannot record its attempt
   must fail before dispatch. If an active Session's draft cannot be
   read, Stop stays available through a read-only editor. Retry must
   load the saved edit before enabling typing. Session identity and role
   come from the engine even if the visible model has fallen behind.
3. The client assigns the delivery ID. A generic action cannot submit a
   message, open a branch or claim a reserved delivery ID. Each explicit check scans up to 16
   attempts and can continue with [earlier deliveries](native-rust-workflows.md#draft-send-stop-and-recovery). Admission and control each
   have 32 queued slots. The shared result queue holds 96 results, with at
   most 64 ordinary results. Stop can pass an ordinary backlog. Full lanes
   refuse new work before admission.
4. The engine distinguishes a definite refusal from an uncertain outcome.
   A message with a lost result uses the original command for a read-only
   lookup. Absence, unreadable history and mismatched identity leave the
   attempt unresolved. They grant no permission to repeat paid work.
5. The client accepts a matching result only against the recorded attempt
   and editor. Settlement retains later input. The window updates the
   visible tab, caret and pending state. Fork binding waits for the
   accepted destination before moving the draft. A later file and its
   accompanying text remain together under their original owner.

The [boundary check](../../scripts/rust-boundaries.mjs) visits local Cargo
dependencies, including optional, build and target-specific declarations.
Presentation reaches engine and SQLite implementations through the client
only. The reverse traversal rejects UI dependencies in the client. Neither
test-only edges nor external packages' private graphs are covered. Check
public API changes separately for indirect handles, unbounded reads and
ways to submit or settle another editor's work.

## Second review before platform qualification

Starting from `c2a1bfb6`, the design question was which parts would need to
change if both the Settings layout and the place where a message is sent
changed tomorrow. From scratch, keep one ordered projection per window,
short-lived presentation state per surface, a typed local client for
proposals and durable attempts, and an engine that alone decides admission.
Adapters translate provider protocols. SQLite commits precede publication.
A view may request a change or check a receipt. It cannot infer success from
an absent row, a timer or a closed tab.

### Decisions in risk order

| Exposure and cost of change | Keep or patch locally | Chosen boundary and what would change it |
| --- | --- | --- |
| A second paid Turn or a lost edit. Every follow-up, higher risk with restored files and uncertain receipts | Correcting the composer alone leaves a second Steer rule in the tray. A unified command reducer would entangle lookup, fresh admission and the Side chat protocol. | The client projects eligible actions and constructs fresh commands from the captured Turn. Receipt hints and the journal still take precedence. Missing file metadata blocks a fresh active-turn proposal. Move more into the client only if another caller needs the same interaction. |
| Lost appearance fields. Rapid edits across Settings, first run and the command palette | Disabling controls until receipt leaves a receipt-before-event race. A revisioned patch protocol would also handle independent writers, at a wire and migration cost. | Track setting commands by key and token across page transitions. Keep the edited object until both acceptance and projection, including a newer settings snapshot after reconnect. Clear on rejection or epoch replacement. An independent writer changing the same object or a reproducible partial refusal warrants field intents and revision checks. |
| Interrupted deletion. Rare, high consequence and high migration cost | A merged history and draft database could eliminate pairing for new profiles. It would migrate unsent work and change rollback and retry semantics. | Retain separate stores and the [paired cleanup](#follow-a-deletion-through-restart). Add two child indexes to history. A deletion protocol for unresolved branch launches needs separate proof and authority. |
| Restore from four entry points. Changes to one list used to reach Settings, the tray, transcript and Undo | A data-only extraction leaves command identity and expiry tied to the Settings form. A per-view reader doubles reconciliation and gap handling. | One window-owned `LocalArchive` shares reads and row outcomes. Lists own scroll and focus. Move paging into the client if a real headless consumer needs it. |
| A queue copy per Session update and extra copies when checking a pause. Common while streaming or enqueueing, expensive with long messages | Continuing to mirror fields risks drift. Sharing entire mutable Sessions across threads would couple read lifetimes to the admission lock. | `SessionState.summary` owns current metadata. Private `LiveHistory` holds Turns, Items and Requests. Read a pause by reference and normalize only an owned proposal, before append. Keep the full diagnostic reconstruction and persisted reason strings. |
| Off-screen fragments. High frequency and low individual impact | A Settings-only check leaves inactive tabs repainting. A per-pane subscription would add independent cursors, gaps and recovery. | Reduce all events. Text, history and activity draw only where they are shown. Revisit when another surface starts reading live text. |

### Two representative changes

**Redesign Settings.** Replacing the Archive list changes
`preferences/general/archive.rs` and its controls. Deleting this view
would leave the tray, transcript and Undo able to read and restore.
Before extraction they called into `Preferences` and shared its general
save list. `archive.rs` now owns the page cursor, generation, coalesced
refresh and pending restores. The last viewer releases rows and invalidates
late reads. A blocking read already running can finish. Commands survive
both viewers and match the command ID plus the observed archive occurrence
(Session, epoch and sequence). The engine still rechecks that occurrence.
A render observer and an explicit viewer transition cost more wiring, but
closing Settings cannot end a tray operation. `Desktop` keeps Escape,
input composition, focus transfer and Stop ordering because the active
editor, overlays and the other pane must agree.

**Move a follow-up.** Previously a surface needed the command branches in
`desktop/delivery.rs`, the shortcut policy and the tray's own Turn and MIME
checks. A surface now supplies an editor, visible destination and gestures.
`delivery/follow_up.rs` selects modes and builds a fresh proposal. The
existing delivery journal checks an earlier attempt with its original
identity before any proposal. The tray adds its own waiting-row rule.
The contract classifies a prepared file once for the draft. Only its
display name and delivery class stay in the tab. The engine checks the
current provider, queue, permissions, file ownership and target again.
That independent check protects against a stale click. The Side chat
opening reservation and IME deferral have different lifetimes and remain
separate. A simple copy action still needs the mounted history revision
and the receiving surface's focus and feedback.

### Retained costs and failure paths

- The connection buffers eight batches of at most 24 events. Streamed text
  waits up to 8 ms for more of itself, and the events of one commit travel
  together unless the 24-event limit falls inside it. While the window takes no batch, the forwarder holds up to 4,096
  events or 8 MiB in order; past either, the window reads one snapshot.
  There is one ordered consumer, with the [dispatch limits](#follow-a-send)
  and explicit gap recovery. Provider runtime channels include unbounded
  senders. A 32-event drain limits a burst, not total backlog. A stalled
  reader or growing backlog under a real adapter would justify a bounded
  transport with a separate cancellation path. A general actor rewrite
  would also have to preserve terminal events and Stop under backpressure.
- A prepared attachment becomes draft-owned, then queue- or Item-owned.
  The engine records reference changes with the admitting transaction.
  A lookup never recreates a missing delivery. History schema 17 and the
  version-one composer remain readable. The history writer uses WAL for
  persistent history and waits up to two seconds for the write lock,
  restoring the 250 ms read timeout. The host lock, staged composer
  publication, immediate transaction, FULL synchronization, zero busy
  wait on the live editor and fail-closed recovery have different jobs.
  Replacing older migration paths for less repetition would broaden the
  set of historical profiles needing a recovery proof.
- A crash after a Side chat or fork reservation followed by deletion of its
  source can leave question text in `branches.sqlite3` (`launches.command`).
  The source needed for Check is gone. The composer epoch does not cover
  this journal. History rollback and an accepted but unbound launch are
  counterexamples to clearing or replaying on absence. Keep this privacy
  risk open pending durable deletion evidence and an approved policy for
  existing payloads. This path was traced in source, without user data.
- A page reserves one of two live slots before launch. Covering or dropping
  the card stops reads and releases the host. Dedicated render helpers
  retain their timeout and termination paths. Ordinary native views need
  no resident JavaScript runtime. No new Cargo edge, wire variant, TS
  dependency or always-on WebKit surface was added.

### Verification through `b17b3294`

The final driver at `b17b3294` includes one additional change since
`14520386`, confined to receipt shortcut selection and its journal tests.
Two unresolved commands can both have been submitted using modified Enter
under different preferences. The journal check recovered both original IDs
under either preference. A separate regression caught a new Queue on the
original binding when only Steer was unresolved. The final rule offers a
Queue there only to check an existing attempt. The three affected client
checks passed. The final `lost-send-modifier` and `lost-send-steer` runs
passed 69 steps with four expected scripted dispatches. The runnable driver
is in `artifacts/gen-410/second-20261230/candidates/b17b3294`.

### Integrated run at `14520386`

The Mac diagnostic driver used scripted peers and isolated profiles.
The three executable hashes match the 17 runs in
`artifacts/gen-410/second-20261230/summary.json`. They covered 604 steps,
19 expected provider dispatches and zero observed page starts, hosts or
children. The saved candidate also exercised attachment recall, including
cancellation on navigation. Read-only inspection of five disposable
history databases found both indexes and no integrity or foreign key errors.
Focused checks covered 18 engine, eight client and 23 native
cases across the changes. The combined build took 69 s with cached
dependencies. The selected native test build had to compile GPUI and
took 277 s for two test binaries reporting under 0.01 s each. Retain
separate tests for event-before-receipt, receipt-before-event and restart.
The two stream journeys share one workload and vary the covering surface.
The assertions use the delivered text and observed window paints.
Replaying every screen would add little evidence about those orderings.

| Probe | Before | After and cost |
| --- | --- | --- |
| Background tab, 64 text fragments in a focused window | 81 root renders | 21 renders including unrelated activity. Settings coverage measured one. Both recovered and copied all 16,406 bytes. |
| Modified Enter with a document and an image | Refusal, no queued message | Both files belonged to one queue entry in SQLite. No Steer or extra provider start. Restored chips now need a delivery class. |
| Change the conversation font from 14 to 15, then choose dark mode in the palette before delivery | The theme write restored 14 | The stored settings retained 15 and dark mode. One accepted edit per key can remain while the stream lags. |
| Change shortcut preference with unresolved Queue and Steer | Both keys checked Steer | Each key checked its original action. The earlier Queue still waits for Stop to settle as specified in [queued messages](../specs/queued-messages-draft.md). |
| Queue payload retained by the engine at 100 messages of 64 KiB | 13,189,180 bytes for two copies | 6,594,590 bytes for one. Isolated copy median fell from 376 to 166 microseconds. This excludes allocator overhead and other process memory. |
| Delete 64 Turns and 256 Items among 10,000 unrelated request and attachment pairs | 164.59 ms | 2.42 ms with indexes on `requests(turn_id)` and `message_attachments(item_id,queued_message_id)`. The database grew by 920 KiB. A 1,000-pair insert went from 6.19 to 6.89 ms. |

The SQL comparison used three runs per case with foreign keys, WAL and
FULL synchronization on a reduced schema. It excludes engine processing
and file removal. Index creation on 9,000 existing pairs took 5.44 ms.
The Rust copy probe isolates ownership cost. Neither measurement establishes
an application resource target. The following section records the first
audit at its original revision. Platform and visual qualification remain open.

## Architecture across local workflows

The [audit](../plans/native-rust-desktop.md#architecture-audit-before-step-5)
covers `3b86d6e8..e8b436a5`. The native window has three jobs that need a common
order. It applies contiguous events to one model, coordinates navigation and
focus across panes, and routes outcomes to their owners. The individual
screens, command guards and stores can change independently of that order.

### What a screen change reaches

| Change | Production code involved | Where the change stops |
| --- | --- | --- |
| Copy a complete spreadsheet cell (`49aaf656`) | Two Inspector modules, Office data and rendering | The window, client and engine do not interpret a cell. |
| Keep marked input when a first receipt arrives (`1814d714`) | Six presentation files across event handling, navigation, delivery, conversation, queue and recovery | The original tab keeps the outstanding result while either editor composes. The durable attempt stays in the client until settlement. A covered tab need not paint to recover a queue edit. |
| Remove a provider after restoring a Session | Three presentation modules and two engine modules | Preferences asks for one current review. The window supplies the model. The engine checks the observed target on admission. No new public command, database field or dispatch lane is required. |
| Report a rejected notification edit | Seven presentation files across Notifications, Preferences and the window | The notification host owns restrictions and one dismissible outcome. Settings consumes a matching token even with another edit pending. The frame shows a fallback only off the page and behind storage and other notices. Dismissal cannot enable alerts. |

File counts exclude probes and tests. A change crossing several modules is
justified when each has a distinct reason to participate. For example,
the input widget owns composition, the tab owns the unfinished interaction
and the client owns receipt identity. Moving all three to a general window
reducer would couple widget focus and journal recovery. The failure in
queue editing was allowing rendering to decide when to settle. Event,
input and receipt handling now own that transition.

**Follow a restore.** Settings and the sidebar issue the same restore.
The engine publishes a Session change even if no transcript is open.
Previously a second Settings cache could still report zero users when the
sidebar showed one. The removal form now holds only the reviewed identities
for that provider. Changes to membership invalidate an unsent review.
A command already waiting behind a first send cannot be withdrawn by closing
the form. The engine checks the binding and refuses a newly listed main
Session under the admission lock. A Session leaving the list does not
expand the review. The existing warning about archived conversations
and the profile revision check still apply. Onboarding also counts visible
side chats. Starting one requires an unarchived main Session on the same
provider, so it cannot introduce a provider that had no listed parent.
The setup storage restriction is recomputed on entry to Settings.

### Follow a deletion through restart

1. The engine commits the Session removal and, for a paired native writer,
   its launch epoch together. The local index keeps unacknowledged removals
   across subscription gaps. Only a successful local draft discard releases
   the in-memory obligation. Panel recovery probes the missing owners of
   saved panels instead of guessing from a partial archive.
2. The next host takes the profile lock and reads retained attachment IDs
   before opening the engine. Before admitting external commands it pairs
   the composer with history on the opening worker. Only removals from the
   preceding matching epoch whose Session is absent from **all** history
   qualify. An unavailable history or a busy journal cannot advance the pair.
3. Local draft deletion and epoch rotation share one composer transaction.
   A crash before commit can retry. A crash after commit cannot apply the
   same intent to a later edit. The next successful pairing forgets expired
   history records. A version-one writer editing without a pairing vetoes
   cleanup only for that target. The additive column and triggers keep the
   earlier named-column SQL usable. Unrelated drafts and other scopes survive.
4. The engine records removal of an owned attachment in the same transaction
   as its final reference. It retries in batches of 64, rotating blocked
   entries. Unix syncs the held directory before retiring unlinks. Windows
   marks a checked handle for deletion. Publication uses a complete staged
   copy and an exclusive move. The retry path never discovers new work by
   scanning arbitrary files. A private UUID name and recorded size identify
   the copy. An outside replacement of identical name and size is indistinguishable.

### Cost and verification boundaries

- After two immediate stream retries, the window owns one timer or one
  connection attempt. Backoff grows from two to 30 seconds. Quit cancels
  the wait. A replacement snapshot reconciles local state without
  resubmitting provider commands.
- A full Settings sync used to count every Session for every provider.
  Opening a removal review now scans the current snapshot and retains only
  matching IDs until the form closes. Ordinary status and text events do
  not reconstruct the set. The engine checks current membership at removal.
- With Settings covering the conversation, 64 text fragments triggered 64
  root renders before the change and one afterwards. The foreground journey
  checked all 16,406 bytes on return. It measures that window state only.
  Inactive tabs, occluded windows and platform compositors need separate
  measurement.
- A tab replaces its 110 ms save timer, saves at least once a second while
  typing goes on, and flushes before delivery and exit.
  The SQLite writer has zero busy timeout. In the local diagnostic build,
  with 32 unresolved corrections, paired single-key writes took 0.53 ms
  p95 at 1 KiB and 10.23 ms at 64 KiB (21 samples each). The large attempts
  column was about 4.29 MB. Moving writes to a worker would also require
  sequencing close, barriers, failure and admission. Keep those guarantees
  until slow-storage measurements justify changing the journal.
- Keep one command-level test for identity, refusal and retry, then use
  an assembled journey for actual focus, routing, persistence and provider
  dispatch counts. A second snapshot of the same dialog adds little. The
  delayed receipt and missed event cases have distinct failure modes.
  The driver records the observed state, checks the actual interrupted Turn
  and reaps the failed child before cleanup. Unit execution can be much
  shorter than linking. Reuse a binary only for identical relevant inputs.

The narrow changes preserve package direction, public commands and old
profiles. A single store would remove the pairing protocol at the cost of
migrating editable notes and uncertain attempts into engine history. Doing
nothing leaves private residue on interruption. Giving every surface
its own subscription would multiply gap recovery and make delivery
ordering harder to verify. Prefer a separate owner when a change introduces
a genuinely independent lifetime, as with status requests and notification
edits. The window still classifies membership changes. Move that responsibility
to the model if another consumer needs the same invalidation rule.

A task marked Unknown without a terminal event can keep a stop ID until
the attachment closes. Dropping it on timeout could let a late completion
resume stopped work. This is a retention risk on a long-lived attachment.
A durable stop marker would need a late-event test for both stopped and
unstopped tasks before replacing that guard.

### Integrated evidence

At `e8b436a5`, the Mac diagnostic build took 24.82 s with warm dependencies.
The 11 assembled journeys took 51.01 s for 382 steps. Every observed
ordinary frame had zero web starts, hosts and children. Building the
provider registry tests took 11.63 s. The four selected cases ran in
0.33 s. Building the native library tests took 17.93 s. The 11 selected
cases ran in 0.01 s. These measure development costs on one machine.
Production performance requires separate measurements.

See `audit-integrated/`, `audit-removed/`, `audit-preferences/`,
`audit-unpaired-green/` and `audit-directory/` in the local
`artifacts/gen-410/night-20261230/` evidence. The saved driver is
`candidates/e8b436a5` there. The [workflow record](native-rust-workflows.md)
identifies earlier host-specific evidence. The combined build still needs
platform checks, visual comparison and owner acceptance.

## Independent review of the split at `b0b5e0e3`

Both reviews retained the package names and the client boundary. The
following assignments track the risks separately from that decision.

| Finding | Owner and verification |
| --- | --- |
| Missing restrictions on reverse dependencies and cross-host editor source inclusion | Package boundaries. The [Cargo check](../../scripts/rust-boundaries.mjs) gained negative examples in `c85d8ab0`. Both shells use the runtime launcher since `36b6c974`. |
| Late first receipt separates a new file from its text, a corrected or alternate send can displace an identity, and the alternate key can repeat paid work | Draft and delivery. `f4fcc479` keeps the later file and text together. `35ea4dae` protects sibling attempts. `3b9ad448` preserves distinct Steer and ordinary Send behavior. `83d45541` checks past a missing receipt. |
| Ordinary result pressure delays a second Stop, draft failure hides controls, and window callbacks read engine state synchronously | Draft and delivery. `e61b4383` reserves control capacity. `2f1d72f4` and `6317c0f2` retain Stop under a store lock in main and Side. `8708cf1f` avoids the engine state lock during editor checks. |
| A caller can confuse a receipt lookup with a new send or choose the wrong Side chat policy | Client API and draft recovery. `6d45419c` separates checking from sending. `8708cf1f` tests forged roles and removed Sessions. The two databases still have separate transactions. A status check cannot make a concurrent draft commit atomic with Session deletion. |
| Deleted or archived destinations and Side chat or fork launch retries | Conversation and forks. `f02394f0` verifies the source and lineage. `8b0f88e4` closes a stranded reservation on explicit check. `c8fd482e` separates an earlier failed opening from a later [binding on another computer](native-rust-workflows.md#cross-computer-delivery-and-independent-review). |
| Result routing across unrelated screens and notification fall-through | Host notifications. Trace a background result to its owning surface. |
| Background streaming redraws the desktop | Resource measurement. Compare hidden and visible frames with Full Motion enabled. |

### Cross-host verification

The split and its initial corrections span `5009e60a..9cfe36fc`. Later
workflow changes retain the same package edges. Under
`artifacts/gen-410/night-20261230/` the following checks distinguish
linkage, delivery behavior and operating system coverage.

- The staged Mac patch in `client-v1-core/source` matches the full diff
  from `1e562a53` to `b0b5e0e3`. Twelve focused client checks in
  `split-v3` exercised late and missing receipts, later edits, recovery,
  locked storage and Stop without GPUI. The assembled Mac application ran
  32 cases across `client-v1-core`, `client-v1-archive` and `client-v1-other`.
  The negative dependency cases and their corrections are recorded in
  `boundary-review-red.log` and `boundary-review-final.log` (8 passed).
- The same source tree at `c8fd482e` built on Apple silicon, Windows and
  Debian x64. The Windows client ran 57 selected tests in 6.72 seconds
  (`binding-win-tests.log`). Its noninteractive session cannot establish
  window behavior. A runnable Mac driver build is in `candidates/c8fd482e`.
- The Debian release driver ran five isolated X11 journeys in 126 steps
  (`linux-stage3/split-3`). Reconnection preserved the second send,
  interrupted work remained interrupted, Archive restored its target,
  and the tray and tab journeys retained both unsent edits. Each run
  matched its pinned input, provider trace and final database state.
  These runs predate later changes to the archive controls. They establish
  the package split on Linux, leaving those newer flows to their own checks.

## Step 6 review

The starting point is `b4b8f01e`. Reopen a workflow where a failure was
reproduced or a measured cost warrants a change. Keep Full Motion, the
provider lifetime rules and synchronous draft durability.

### Where decisions live

| Concern | Owner and reason |
| --- | --- |
| Delivery after Stop | Engine queue. Only evidence for this delivery window and Turn can consume its head. Stop may be in flight when that evidence arrives. |
| Reciprocal agent starts | Session. Two starts outlive idle provider eviction without keeping a process alive. A new user input still breaks the chain. No transcript scan at startup. |
| Claude tool output | Adapter. The active Turn and idle reader share a bounded map keyed by child and tool. A result can arrive on either reader. |
| Missing Side chat receipt | Engine. An explicit check can retire a missing ID for the same open Side chat under the admission lock. Verify the saved refusal before freeing the editor. It prevents late admission in this history. It cannot prove what ran before a backup was restored. Keep the text and warn before a manual resend. |
| Attachment cleanup | Client journal. A removed chip may still belong to a pending edit. Return unclaimed local handles only after commit. The engine still checks file ownership. |
| Archive retention | Engine. Once an expiring Side chat is removed, recheck the archived parent under the current policy. Undo, work and storage failure still block deletion. |
| First usable window | Host. Prepare and sync the version marker during startup. Publish it at window readiness so a failed launch does not consume the upgrade notice. |
| Desktop operations | `bytebite-code-desktop-platform` owns catalog reads and OS browser and folder opening. Both shells call it. Tauri keeps IPC, GPUI keeps interaction, and only the engine writes the Skill library. The provider crate owns the file value shared by the downloader and library. |

An explicit check takes a consistent snapshot of the local v1 row.
The window still copies the serialized row. A blocking worker validates
the target and all command identities, prioritizes visible attachment
conflicts and selects the next 16 commands. Decoding cannot issue an
engine request. Only a caller still waiting within the original deadline
can enqueue the page. The existing editor and cursor checks reject stale
replies. Ordinary reads borrow SQLite text. A write still validates and
stores its complete journal. The v1 schema and paired recovery counters
remain compatible with older builds.

### Step 6 evidence on macOS

The local logs are in `artifacts/gen-410/step6`. These are separate
experiments. The scene timings exclude painting. The draft timings
exclude UI layout and provider work.

* The Mac release driver `71271b71` (SHA-256 prefix in `final-build2.log`)
  passed 20 background journeys in 721 steps. See `last_flows.log` and
  `more_flows.log` for the two groups. They include lost receipts, Stop,
  crash recovery, archive, delegated approvals and delivery. The 22
  focused release tests for import, inspector tabs and scenes passed.
  Visible-window behavior and paired resource targets remain open.
* The focused suites passed 72 engine, 87 client, four desktop-platform
  and nine dependency-rule tests. Stage the Claude integration binary
  beside its scripted peer and launcher outside Documents on macOS.
  The child tool started during the parent Turn and finished while idle,
  retaining its label and output. No live account was used.
* A dropped first window left the upgrade pending. The next usable
  window consumed it once. A corrupt marker remained untouched.
* The old queue and runtime code admitted a repeat after eviction or
  left work queued after a confirmed reply during Stop. The regressions
  now reject the repeat and consume only the confirmed delivery.
* The pre-fix archive deadline expired without a second sweep. A Side
  follow-up stayed stuck across launches. A late receipt ate indentation
  and removing a chip left an unclaimed file. All four failed before
  their fixes and passed afterwards.
* Dependency and platform checks passed. The platform inventory now
  also covers existing descriptor-relative attachment publication and
  removal, crash reports, and the supported-OS Skill link tests.

#### Synchronous local edits

A temporary Rust probe used the real paired v1 store, a fresh directory
per cell and the same single-job test profile. Append one two-byte
character, synchronously save, repeat 65 times, exclude two warm-ups
and take the 60th of the remaining 63 times. Reopen and verify the
text and pending count. The only variable was legal trailing JSON
whitespace after large local drafts. Rounding to 256-byte lengths
keeps SQLite from shifting the following journal on most keystrokes
at a cost of up to 255 bytes per large draft. Crossing a boundary
can still cost the full write. No schema or sync setting changed.

The live connection now writes ahead, still with `synchronous=FULL`. An edit
appends to the log and syncs once, instead of creating a journal and syncing
it, the page and its removal. A probe with SQLite on this Mac wrote 14 KiB for
a small edit instead of 32 KiB. The times below predate this.

| Draft and pending corrections | Before p95 | After p95 |
| --- | ---: | ---: |
| 1 KiB, 32 (unchanged path) | 0.718 ms | 0.713 ms |
| 64 KiB, 0 | 1.494 ms | 1.412 ms |
| 64 KiB, 16 | 6.060 ms | 3.321 ms |
| 64 KiB, 32 | 12.981 ms | 5.651 ms |

The last case peaked at 12.476 ms after the change. See
`edit-probe.rs`, `editbase.log` and `editpad.log`. Repeat on Windows
and Linux before applying the Mac difference to other filesystems.

#### Scene computation

The native backdrop reuses one grid and quiet mask across ticks, keyed
by cell metrics and quiet zone. Orbit skips cells known to have zero
density. Compare the original and current Rust functions with identical
built-in shapes, times, viewport changes, quiet areas and opacity.
All 4,398,240 glyph, ink and tone tuples matched bit for bit.
For five interleaved batches of 64 frames per version at 1536 × 960,
median compute time fell 4.0% for Ocean, 18.8% for Orbit, 2.3% for
Koi Pond and 1.8% for Migration. Meadow took 0.8% longer. See
`scene.rs` and `bench.log`. This says nothing about GPU time.

#### Explicit receipt checks

Compare the original `b4b8f01e` selection with the new path in the
same unoptimized Rust test binary. Use 1 KiB messages, 25 repetitions
per depth, discard four warm-ups, then take the 20th of 21 timings.
All 16 returned commands matched on every iteration. The middle column
includes the original synchronous read, validation and selection. The
next is just the row snapshot still needed on the window thread.
The last includes decoding and selection, excluding thread scheduling,
engine lookup and UI notification. See `page-probe.rs` and `pagecheck.log`.

| Pending commands | Before p95 | Window snapshot p95 | Through selection p95 |
| ---: | ---: | ---: | ---: |
| 16 | 0.326 ms | 0.034 ms | 0.294 ms |
| 256 | 3.015 ms | 0.186 ms | 2.754 ms |
| 1,024 | 11.987 ms | 0.723 ms | 10.927 ms |

At depth 1,024 the snapshot still copied a 2,290,413-byte journal.
This is a window latency improvement, not constant-time storage.
A timed-out Side chat check left the original ID unresolved and the
cursor in place. A subsequent explicit check retired it once.

#### Animated idle and late recovery

The pre-tuning driver `8965bd7e` and beta `8e353f04` have one matched
pair in `artifacts/native-rust/2026-12-31T01-00-32.519Z`. The second
pair was excluded. CPU below uses a single core as 100%.

| Phase | Beta | Pre-tuning Rust |
| --- | ---: | ---: |
| Animated new session, app | 4.637% | 6.046% |
| Stream, app | 25.290% | 15.619% |
| Seconds 30–60 after Stop, app | 0.164% | 0.010% |
| Same interval, app plus scripted provider | 0.487% | 0.313% |

The desktop render count stayed at 667 between the two recovery marks.
The scripted provider accounted for 0.303% CPU during this interval on
Rust. The animated screen remains the idle optimization target. Use
`lateRecovery` in new runs to report quiet conversations separately.
These baseline readings do not qualify the subsequent driver `71271b71`.

#### Rejected optimization

A trial isolated the toolbar during an active Turn. The window received
roughly 130 composer renders per stream. Two background runs per build
did not establish lower streaming cost. Remove the cache and its extra
observer. The files `controls-trial.patch` and `candidate.log` identify
the discarded experiment. The background runs are diagnostics only.

### Optimization round, 1 January

The round starts at `f5a6da5d`. Every pair runs the staged beta `8e353f04`
and the driver of the named commit on the same Mac, one after the other, with
the same scripted provider, window, appearance and power source. A pair that
loses focus or differs in its conditions does not count.

The deciding look is the one most people use: transparency at 40 % and a
scene that also moves inside Sessions. Two matched pairs at `b4be88be`,
`artifacts/native-rust/2027-01-01T12-13-34.260Z`, means:

| Metric | Beta | Rust | Ratio |
| --- | ---: | ---: | ---: |
| CPU, text streams | 23.6% | 6.9% | 0.29 |
| CPU, new session | 4.5% | 3.1% | 0.70 |
| CPU, settled Session | 5.3% | 3.2% | 0.59 |
| GPU, text streams | 22.6 ms/s | 10.3 ms/s | 0.45 |
| GPU, new session | 11.1 ms/s | 7.4 ms/s | 0.66 |
| GPU, settled Session | 11.8 ms/s | 7.6 ms/s | 0.64 |
| GPU of the window server, text streams | 233 ms/s | 74 ms/s | 0.32 |
| GPU of the window server, settled Session | 41 ms/s | 40 ms/s | 0.99 |
| Energy, text streams | 0.82 J | 0.22 J | 0.27 |
| Memory, median in use | 558 MiB | 105 MiB | 0.19 |
| Instructions, new session | 54 M/s | 63 M/s | 1.17 |
| Instructions, settled Session | 59 M/s | 63 M/s | 1.08 |

With the default look, which has no transparency, one pair at `20f4525c`
(`2027-01-01T12-55-17.718Z`) gives 5.2% against 21.4% CPU and 6.7 against
17.4 ms/s GPU while text streams, and 103 against 476 MiB. The window server
is the exception there: 37 against 18 ms/s.

Real turns in the deciding look, GPT-6 Luna and Claude Haiku 5.5 at medium
effort, `20f4525c`. Each app got the same requests in its own folder. Replies
differ in length, so compare the rates. Only phases that kept focus and had no
build beside them are listed. Evidence in `artifacts/gen-410/cheaper/live`.

| Phase | Model | CPU, beta and Rust | GPU ms/s, beta and Rust |
| --- | --- | ---: | ---: |
| Short reply | Haiku, two runs | 29.6%, 31.1% · 10.4%, 9.1% | 21.5, 21.9 · 12.9, 13.2 |
| Edit two files | Haiku, two runs | 13.8%, 16.9% · 5.5%, 6.8% | 12.4, 13.7 · 10.0, 9.9 |
| Edit two files | Luna | 13.2% · 4.6% | 11.4 · 9.0 |
| Reply beside the panel | Haiku, two runs | 35.8%, 29.8% · 11.9%, 12.8% | 23.3, 21.1 · 14.0, 14.6 |
| Long reply | Luna | 20.4% · 7.6% | 15.8 · 11.9 |
| After Stop | Luna | 5.3% · 2.9% | 12.0 · 8.3 |

Both apps made exactly the requested edits, stopped when asked, and left no
process behind. A queued message ran after its Turn, and quitting mid-Turn
recorded it as interrupted.

- **Instructions of a moving scene stay above the beta.** The native app
  computes the scene on the CPU, the beta in a shader. It needs fewer cycles
  for them (0.54 to 0.61 of the beta). A shader would cut them, cost GPU time
  and need a version for each renderer.
- **The system's share follows the number of frames.** It composites the
  translucent window for each one, and both apps show eight a second while
  only the scene moves. The app shares one frame between streamed text and the
  scene, which took a stream from 18 to 14 frames a second.
- **Stage Manager changes what a frame costs the system.** In a test window a
  change across the full width took 6.1 ms with it and 4.2 ms without. Near
  the left edge it was 5.5 to 6.2 ms and 4.0 to 4.5 ms, on the right 0.9 to
  2.2 ms and 1.8 to 4.6 ms. One run without it, between two with it. The app
  itself was not measured this way, and both apps would gain.
- **About 0.6 ms of GPU time per frame is charged for submitting it at all.**
  Drawing less cannot lower that part.
- A trial called the window opaque to spare its shadow. It saved up to 87% in
  a test window and nothing in the app, whose almost clear color already
  avoids that cost. It was taken out.
- Results for a translucent window from before `0875ad89` do not count. The
  window was not translucent then.

**Daily use, recorded from the owner's installed app.** The scripted window is
smaller, and three window surfaces alone take 61 MB in the owner's.

| Installed version | In front | Memory in front, mean and peak | Hidden |
| --- | ---: | ---: | --- |
| `c7a2f021` | 7.6 min | 196 and 293 MB | 145 MB |
| `2faf8ffb` | 3.7 min | 141 and 153 MB | 135 MB, CPU and GPU at zero |

CPU in front was 12% and 10% on average, partly while builds loaded the Mac.
The sample is short. `c7a2f021` passed 290 MB three times, and the cause was
not traced. Watch for it in the newer version.
