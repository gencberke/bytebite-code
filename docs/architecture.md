# Architecture

Status: sketch for discussion. It fixes the shape and the boundaries; exact behavior is settled per domain in `specs/`. Terms are defined in `glossary.md`.

Step 3 and the first Codex Turn are accepted under their specs (D-17 to D-23). The first bounded durable-history subset is implemented and accepted under `specs/durable-history.md` (D-24/D-25). Session foundation and native Codex continuation are implemented; Project management is implemented in the current Group 2 candidate; checkpoints remain a target. Acceptance state is recorded in their briefs. Workspace file changes persist independently of app history.

## Current durable-history boundary

`crates/sphyrna-engine/src/history_store.rs` owns pinned rusqlite 0.41.1 with
bundled SQLite 3.54.1. Schema v4 adds canonical-root Projects to Session summaries, ordered Turn/Item rows,
Requests, command receipts, owned-runtime records and a sequence. D-27 removes the stored event log and
process-bound effect intents. Version 1 migrates from its saved projection in one
transaction, preserving identities, order, completed bodies and receipts. The
provider instance is `default`; new durable Codex conversations retain their
confirmed reference. Earlier Sessions without a reference remain read-only.

One engine lock serializes the single SQLite writer. A transition prepares only
changed entities, commits their saved subset and the receipt, then applies and
publishes them before dispatching provider effects. Streaming text/output appends
publish only their fragment and do no SQL after their Item metadata exists.
Bounded output adds a UTF-8 prefix-trim count; engine and renderer keep the 8 MiB
tail and dropped-byte count without resending accumulated output.
Failed writes leave the last committed entities intact, expose the storage error,
reject new work/answers and release all active runtimes best-effort.

Sessions, runtimes and response permits are keyed by Session; Item/Request native
references are indexed within their Turn. The canonical workspace is reserved
while a Turn is active (D-30). Different workspaces may work concurrently. Connect
returns summaries, draft and storage state at a sequence. A separate detail read
has its own sequence fence; the same connection carries all later entity updates.
Accepted Turns snapshot verified provider configuration before runtime scheduling.
The selected detail indexes Items and notifies only the changed timeline row on
a fragment; changing selection/resync rebuilds the detail once. The host runs
dispatch, connect and detail reads on blocking workers rather than
the window thread. Launch selects the new-session draft; selecting history starts
no provider work.

The host supplies `app_local_data_dir()/history.sqlite3`; normal builds have no
test data-path override or default development workspace. The engine retains the
existing inode-based open-file-description ownership lock, DELETE rollback
journaling, FULL synchronous writes and 250 ms busy timeout. Symlink/hardlink
ownership and release remain covered by native H4. This establishes application
process crash consistency, not an additional hardware power-loss guarantee.

Unfinished message/reasoning text, command output and change bodies are cleared
before SQL serialization. Explicit Item completion supplies authoritative content.
Startup recovery interrupts every active Turn and expires its pending Requests,
without replay or provider setup. Explicit Quit awaits every owned runtime before
saving truthful interrupted state. Completed history and receipts remain readable
with unavailable providers/workspaces. `Engine::new` is an explicit SQLite-memory
constructor for focused tests; the native host always opens its file store.

`specs/session-foundation.md` and `session-foundation-brief.md` own behavior and
evidence. `specs/session-continuation.md` and `session-continuation-brief.md`
extend this boundary: an explicit follow-up starts a new runtime, resumes the
stored conversation and verifies model/workspace/policy before one new Turn.
Prior Items and Requests are never replayed; no replacement thread is created.

Runtime registry callbacks commit the exact launchd label before registration,
then the validated coalition and boot-session UUID before the private launcher
executes Codex. Both setup inspection and Turn runtimes use this boundary.
Cleanup removes a record only after confirmed coalition/job cleanup; failure
keeps it and blocks new work. Launch reaping runs outside the engine lock, so
history is readable immediately. Setup and sends wait until reaping succeeds.
The boot UUID prevents selecting a reused coalition after reboot.

Untested CLI versions require an in-memory acknowledgement for the default
provider instance and exact version. The version is rechecked on send; a changed
version may fail the accepted Turn before provider work, preserving the user's
text. A Turn's late version report cannot overwrite a newer setup generation.
Acknowledgements are not restored from receipts or saved history.

## Project organization and selection

Projects are indexed by app identity with a unique canonical root and stored
manual position. Session summaries carry membership, title, pin and unread.
Migration from v3 creates the Project table atomically; old Sessions remain
folder-only and keep their history, receipts and provider references. No Project
is inferred from a workspace. Promotion and Project removal update all affected
summaries in one transaction. Session deletion removes its Items, Requests, Turns
and associated receipts before removing the Session, then stores the deletion
receipt; active or still-cleaning runtimes prevent deletion. Legacy receipts
without a recorded Session association cannot be attributed retroactively.

Selection remains ephemeral but is ordered through an engine command so selecting
and clearing unread shares the same lock/commit order as Request and settlement
updates. The screen serializes selection requests before detail reads; connection
resync only reloads detail and does not reapply selection or clear a manual mark.
Starting a Session selects it before provider events. Unselected settlement or
new Requests update durable unread. Project grouping, pin ordering and Session
creation ordering map from stored fields; collapse stays in view state. Recent
folders derive from folder-only Sessions.

The draft's optional Project identity resolves its stored root. Missing folders
invalidate the draft instead of retaining a previously valid target. Organization
commands never start provider work or mutate workspace files; explicit target
configuration still performs the existing provider setup.

## What we take from T3 Code

Read at the pinned commit (`reference/README.md`), mainly `packages/contracts/src/orchestrationV2.ts`, `packages/provider-core/src/server/ProviderAdapter.ts`, `docs/internals/overview.md` and `docs/orchestration-v2/`. These are the ideas that make its session handling work, restated without its implementation:

1. **The app owns identity.** Projects, sessions, turns and items have ids we allocate. A provider's ids are stored as references for resuming and correlating, never as identity.
2. **Sessions are durable, provider runtimes are disposable.** A session survives provider crashes and app restarts, and stays with its provider in the currently planned releases. A provider runtime is opened when a turn needs one and released when idle.
3. **One write path.** Prepare changed entities, commit their saved rows and command receipt in one transaction, then publish and run effects. Provider observations enter that same path. D-27 deliberately omits T3 Code’s stored event log and outbox.
4. **Serialize per session, parallelize across sessions.** Commands and effects for one session run in order. Different sessions run at the same time.
5. **Adapters normalize.** Each adapter turns its provider's protocol into one shared event vocabulary of entity updates. A terminal event from the adapter, not a status field, decides that a turn has ended. An interrupt is a request, acknowledged later by that terminal event.
6. **Capabilities, not names.** The engine asks what a provider instance can do and never checks which driver it is.
7. **A turn records its model selection.** Within a session, model and option changes follow the provider's capabilities; changing provider within the session is deferred for possible future consideration.
8. **A turn settles after required follow-up work.** When checkpoints are available, capturing one is part of settlement; sessions without Git cannot require a checkpoint (D-8). Diffs are derived from checkpoints, not from what a provider reports.
9. **Restart is a designed path.** After a process loss, effects bound to the dead process (start, steer, interrupt, respond) are not replayed; in-flight turns are closed out and requests that can no longer be answered live are marked so.

## Shape

```
UI (React): commands / summary snapshot / detail read / entity updates
                          |
                    Thin Tauri host
                          |
Engine: prepare changes -> SQLite entity rows + receipt -> publish / effect
              ^                                             |
              +--------- normalized provider events <-------+
                              provider adapters -> child processes
```


The Tauri shell is a thin host: it forwards commands to the engine and engine events to the web view. The engine can run and be tested without it. Configurable window-close background behavior remains a target (D-11, milestone M2). Explicit Quit follows `specs/durable-history.md` and awaits runtime cleanup before closing.

## Crates

Start with the fewest that keep the boundaries enforceable. Split further only when a crate holds two things that change for different reasons.

| Crate               | Holds                                                                                          | May depend on            |
| ------------------- | ---------------------------------------------------------------------------------------------- | ------------------------ |
| `sphyrna-contracts` | Ids, entities, commands, events, snapshots. Serializable. Source for generated TypeScript types. | nothing of ours          |
| `sphyrna-provider`  | The adapter trait, capabilities, the adapter event vocabulary, the fake provider, conformance tests every adapter must pass. | contracts |
| `sphyrna-engine`    | Session state, entity transactions, provider effects, recovery and SQLite storage; checkpointing is later work. | contracts, provider |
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
- **Entity updates and content fragments.** Metadata/completion updates carry one entity; text and command-output updates carry only appended fragments. No live event carries a whole Session.

## Orchestration across sessions

T3 Code has three separate mechanisms. Switching providers inside a session is deferred; the other two have separate inventory decisions:

1. **Switch with handoff**: changing providers inside a session and handing context to the new provider is deferred. Model and option changes within the same provider are kept when supported.
2. **Fork**: start a new session from a point in another on the same provider, with the ability to transfer the result back.
3. **Delegated tasks**: an agent uses an app-provided tool to start a child session with a selected provider and model and receive its result. The tool transport, including whether it uses MCP, remains to be specified.

## Open questions

For the owner, before or during the step that needs them:

1. **Turn or Run — resolved.** Sphyrna uses Turn for a user-to-agent cycle (D-12).
2. **Event log — resolved for this boundary.** D-27 removes the stored log and effect intents. Saved history and command receipts are never pruned automatically; a log returns only when a capability needs to read it.
3. **Streaming text — resolved for the first subset.** Completed messages only (D-24), with durable Turn/Request metadata and truthful interrupted recovery. Unfinished text remains live-only. T3 Code’s different throttled persistence is recorded in the inventory.
4. **Provider implementation order and protocols — partially resolved.** Codex comes first over app-server stdio (D-21), with file writing and approvals (D-22), using workspace-write/on-request (D-23). Its bounded behavior is agreed in `specs/first-codex-turn.md`; 0.167.0 runtime compatibility is verified on macOS arm64 (`first-codex-brief.md`); other versions/OSes are unverified. Claude's protocol is still open; both providers remain required in the first release (D-9).
5. **Projects without Git.** Sessions can run in non-Git folders without checkpoints, checkpoint-based turn diffs or revert. Checkpoint tracking starts when the folder becomes a Git repository; detection and the initial baseline require a spec.
6. **Worktree per session.** A worktree is optional when starting a session. Worktree management details require a spec.
7. **Rust choices for the skeleton — resolved for step 3.** Tokio (D-18), ts-rs (D-19), in-memory state (D-17). For step 5, rusqlite with bundled SQLite, one engine writer and an application-local store are accepted (D-25); exact boundaries are in `specs/durable-history.md`.
