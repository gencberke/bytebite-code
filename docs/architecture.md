# Architecture

Status: sketch for discussion. It fixes the shape and the boundaries; exact behavior is settled per domain in `specs/`. Terms are defined in `glossary.md`.

Step 3 and the first Codex Turn are accepted under their specs (D-17 to D-23). The first bounded durable-history subset is implemented and accepted under `specs/durable-history.md` (D-24/D-25). Broader session management, provider resume and checkpoints below remain targets. Workspace file changes persist independently of app history.

## Current durable-history boundary

`crates/sphyrna-engine/src/history_store.rs` owns pinned rusqlite 0.41.1 with
bundled SQLite 3.54.1. One connection, serialized by the engine state lock, writes
schema version 1: saved projection, ordered events, command receipts and
process-bound effect intents. A command commits all four in one transaction
before its provider effect or accepted receipt escapes. Provider observations
commit the saved subset before publication; pure stream updates only publish
live. Stored event sequences increase across commits/recovery; transient live
sequences need not survive a process loss. Timestamps use integer milliseconds
represented exactly across SQLite JSON, Rust and JavaScript.

The host supplies `app_local_data_dir()/history.sqlite3`; normal builds have no
test data-path override. The engine takes a nonblocking open-file-description
lock on byte zero of the database inode for its lifetime, separate from SQLite's
POSIX lock-byte range. Symlinks and hardlinks share ownership. macOS native
acceptance proves normal/dead-owner release and both alias cases. Linux uses its
corresponding OFD API but is not verified; other platforms report unsupported
ownership rather than silently running without a lock. Do not rename/replace a
live store externally. SQLite uses DELETE rollback journaling, FULL synchronous
writes and a 250 ms busy timeout. This establishes application-process crash
consistency, not an additional hardware power-loss guarantee.

This subset is not yet the write path sketched below. There is no decider: a
command changes the snapshot under the state lock and the changed snapshot is
committed. The projection is one JSON document for the whole application, and
each `events` row is a full copy of it; nothing reads `events` or `effects` back
except the consistency check and retirement. Live updates carry the whole
Session. D-27 replaces this shape before follow-up messages.

The saved projection excludes provider setup/authentication and clears unfinished
message/reasoning text, command output and change-body fragments before any SQL
serialization. Explicit Item completion carries full authoritative content.
Requests retain offered targets/options, selected response and submission evidence;
neither selection nor socket submission proves the work succeeded.

Startup loads history without provider setup, then atomically interrupts active
Turns, expires live Requests and retires dead-process effects. Settled receipts
and IDs remain stable. No effect is replayed. Explicit Quit first awaits existing
runtime cleanup, then saves interrupted/closed state without completing partial
content. A SQLite error restores the pre-transition live state, exposes the store
path/error, rejects new work and shuts down active runtimes best-effort. Corrupt,
newer or unavailable stores are never replaced by an empty/in-memory fallback.
`Engine::new` remains an explicit SQLite-memory constructor for focused integration
fixtures; the native host always opens its file store.

## What we take from T3 Code

Read at the pinned commit (`reference/README.md`), mainly `packages/contracts/src/orchestrationV2.ts`, `packages/provider-core/src/server/ProviderAdapter.ts`, `docs/internals/overview.md` and `docs/orchestration-v2/`. These are the ideas that make its session handling work, restated without its implementation:

1. **The app owns identity.** Projects, sessions, turns and items have ids we allocate. A provider's ids are stored as references for resuming and correlating, never as identity.
2. **Sessions are durable, provider runtimes are disposable.** A session survives provider crashes and app restarts, and stays with its provider in the currently planned releases. A provider runtime is opened when a turn needs one and released when idle.
3. **One write path.** A command is decided into events and effects with no I/O. Events, the projections they change, the command receipt and the outbox effects are committed in one transaction. Effects run only after commit, and their results come back as more events.
4. **Serialize per session, parallelize across sessions.** Commands and effects for one session run in order. Different sessions run at the same time.
5. **Adapters normalize.** Each adapter turns its provider's protocol into one shared event vocabulary of entity updates. A terminal event from the adapter, not a status field, decides that a turn has ended. An interrupt is a request, acknowledged later by that terminal event.
6. **Capabilities, not names.** The engine asks what a provider instance can do and never checks which driver it is.
7. **A turn records its model selection.** Within a session, model and option changes follow the provider's capabilities; changing provider within the session is deferred for possible future consideration.
8. **A turn settles after required follow-up work.** When checkpoints are available, capturing one is part of settlement; sessions without Git cannot require a checkpoint (D-8). Diffs are derived from checkpoints, not from what a provider reports.
9. **Restart is a designed path.** After a process loss, effects bound to the dead process (start, steer, interrupt, respond) are not replayed; in-flight turns are closed out and requests that can no longer be answered live are marked so.

## Shape

```
        UI (React, in the Tauri web view)
          |  commands            ^  snapshot, then events after its sequence
          v                      |
   +------------------- Tauri shell --------------------+
   |                 engine (Rust)                      |
   |  command -> decider -> commit ------> projections  |
   |                 ^         |  events + receipt      |
   |                 |         v  + outbox, one txn     |
   |          ingest events   effect runner             |
   |                 ^         |                        |
   +-----------------|---------|------------------------+
                     |         v
               provider adapters  ->  child processes (harnesses)
                                      git (checkpoints)
```

The Tauri shell is a thin host: it forwards commands to the engine and engine events to the web view. The engine can run and be tested without it. Configurable window-close background behavior remains a target (D-11, milestone M2). Explicit Quit follows `specs/durable-history.md` and awaits runtime cleanup before closing.

## Crates

Start with the fewest that keep the boundaries enforceable. Split further only when a crate holds two things that change for different reasons.

| Crate               | Holds                                                                                          | May depend on            |
| ------------------- | ---------------------------------------------------------------------------------------------- | ------------------------ |
| `sphyrna-contracts` | Ids, entities, commands, events, snapshots. Serializable. Source for generated TypeScript types. | nothing of ours          |
| `sphyrna-provider`  | The adapter trait, capabilities, the adapter event vocabulary, the fake provider, conformance tests every adapter must pass. | contracts |
| `sphyrna-engine`    | Decider, commit, projections, outbox and effect runner, session management, checkpointing, SQLite storage. | contracts, provider |
| adapter crates      | One per driver, added with each real provider.                                                 | contracts, provider      |
| `apps/desktop/src-tauri` | The binary: wires adapters into the engine and exposes it to the web view.                | everything above         |

Production dependencies preserve these boundaries: the engine never depends on an adapter crate or Tauri, and adapters never depend on the engine. A driver's headless integration tests may link the engine as a dev dependency; it is absent from the production dependency graph. The Codex driver is `sphyrna-codex`; its protocol/ownership bounds are in that crate's README.

## UI and engine seam

The UI and the engine are built by separate tracks (`status.md`), so the boundary between them is fixed here.

- **Contracts belong to the engine.** Ids, entities, commands and events are Rust types in the contracts crate. Their TypeScript types are generated (D-3) and never edited in the UI.
- **View types belong to the UI.** Each feature's `<feature>-view.ts` describes what a composite shows, for example a formatted time or a delivery state. View types are not engine state and do not have to match contracts one to one.
- **One mapping per feature.** When a screen is wired to the engine, one module per feature maps contracts to view types. Composites never import contract types or engine stores; screens hold the wiring (`design/STYLEGUIDE.md`, "Layers").
- **States must agree.** A state a view type shows, such as a Request being expired or a message failing to send, must come from a glossary term or a spec. Until the spec exists, the state is a placeholder, listed in `design/ui-backlog.md` (for example, the runtime mode set before the D-7 spec). When a spec fixes the states, the views follow in the same change or get a backlog entry.
- **Samples are not contracts.** Fixture samples show what the UI can display. They are not evidence of engine behavior.
- **What the UI needs** from the engine, surface by surface, is listed in `design/engine-needs.md`. Check a spec or contract against it.

## Simplifications against T3 Code

Each is a proposal the owner can reverse.

- **No network protocol.** Commands go over Tauri's command bridge and events over its event channel. We keep the snapshot-plus-sequence subscription, because it is what lets the UI recover from a reload without a special case.
- **No clients, environments or wire versions.** One UI, one machine, always the same build as the engine.
- **Flat before deep.** T3 Code models `Thread > Run > RunAttempt > ExecutionNode` tree. The skeleton models Session > Turn > Item. Attempts arrive with retry and steering. Subagents (O13) and delegated tasks (O14) are kept, so the session tree (a child session with its parent) arrives in milestone M2 (D-16).
- **Whole-entity events.** Like T3 Code, an event carries the updated entity rather than a field-level delta. Simple to apply in Rust and in the UI.

## Orchestration across sessions

T3 Code has three separate mechanisms. Switching providers inside a session is deferred; the other two have separate inventory decisions:

1. **Switch with handoff**: changing providers inside a session and handing context to the new provider is deferred. Model and option changes within the same provider are kept when supported.
2. **Fork**: start a new session from a point in another on the same provider, with the ability to transfer the result back.
3. **Delegated tasks**: an agent uses an app-provided tool to start a child session with a selected provider and model and receive its result. The tool transport, including whether it uses MCP, remains to be specified.

## Open questions

For the owner, before or during the step that needs them:

1. **Turn or Run — resolved.** Sphyrna uses Turn for a user-to-agent cycle (D-12).
2. **Event log retention — bounded decision.** No automatic history/event pruning in the first durable-history subset (D-24). Longer-term policy remains later work based on measurements; event retention and session history are separate concerns.
3. **Streaming text — resolved for the first subset.** Completed messages only (D-24), with durable Turn/Request metadata and truthful interrupted recovery. Unfinished text remains live-only. T3 Code’s different throttled persistence is recorded in the inventory.
4. **Provider implementation order and protocols — partially resolved.** Codex comes first over app-server stdio (D-21), with file writing and approvals (D-22), using workspace-write/on-request (D-23). Its bounded behavior is agreed in `specs/first-codex-turn.md`; 0.167.0 runtime compatibility is verified on macOS arm64 (`first-codex-brief.md`); other versions/OSes are unverified. Claude's protocol is still open; both providers remain required in the first release (D-9).
5. **Projects without Git.** Sessions can run in non-Git folders without checkpoints, checkpoint-based turn diffs or revert. Checkpoint tracking starts when the folder becomes a Git repository; detection and the initial baseline require a spec.
6. **Worktree per session.** A worktree is optional when starting a session. Worktree management details require a spec.
7. **Rust choices for the skeleton — resolved for step 3.** Tokio (D-18), ts-rs (D-19), in-memory state (D-17). For step 5, rusqlite with bundled SQLite, one engine writer and an application-local store are accepted (D-25); exact boundaries are in `specs/durable-history.md`.
