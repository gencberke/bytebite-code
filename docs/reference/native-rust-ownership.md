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
