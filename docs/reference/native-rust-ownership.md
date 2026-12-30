# Native desktop ownership

The [native plan](../plans/native-rust-desktop.md) compares this candidate
with the shipped beta.1 client. Both the native window and the engine run
in one process. Adding a second surface for an action should require no
schema, storage or admission change.

| Owner | State and decisions | Boundary |
| --- | --- | --- |
| `apps/native` binary | Process startup, GPUI window and shutdown order | Opens the client host, attaches event and result receivers and passes scoped actions to the window. |
| `apps/native` presentation | Visible text and selection, composing input, layout, focus, tabs, scroll anchors, local display preferences and which bounded pages are visible | Maps gestures into actions. A tab holds an editor issued by the client. A pending indicator is a view of an action in flight. It cannot attest that a message was accepted. |
| `bytebite-code-native-client` | Host lifetime, durable local edits and attempts, delivery identity, reconciliation, connections, dispatch lanes and projections | Exposes scoped actions, bounded reads and typed outcomes. Keeps the engine handle, draft database and delivery journal private. Does not depend on GPUI or Tauri. |
| `bytebite-code-engine` | Session, Turn, queue, provider admission, authoritative command receipts and history | Verifies the destination, storage and identity before accepting work. Restores durable state and publishes events. Publishes compact Session facts for local editor type and lifetime checks. A message delivery check only reads the recorded receipt. |
| `bytebite-code-contracts` | Command and projection vocabulary | The Rust view of a message target includes nested attachment destinations. It adds no wire variant. |
| Provider adapters and platform implementations, including `bytebite-code-runtime` | Provider protocol, child processes, OS services and preview lifetime | Keep provider work and OS calls outside rendering. Platform projections do not grant storage or engine access. |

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
- A tab replaces its 110 ms save timer and flushes before delivery and exit.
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
