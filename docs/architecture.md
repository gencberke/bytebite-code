# Architecture

Status: current implementation boundaries and target architecture. Exact behavior is settled per domain in [specs](specs/README.md); terms are defined in [glossary](glossary.md). Prior acceptance evidence is recorded in [testing](testing.md); this documentation update is not a fresh run.

Step 3 and the first Codex Turn are accepted under their specs (D-17 to D-23). The first bounded durable-history subset is implemented and accepted under [durable-history.md](specs/durable-history.md) (D-24/D-25). Session foundation and native Codex continuation are implemented; Project management is implemented and accepted in Group 2; checkpoints remain a target. Acceptance state is recorded in their briefs. Workspace file changes persist independently of app history.

## Desktop application modes

R1 introduces shared `SessionController` and indexed `SessionDetailState` under
`src/app`, a `SessionSource` under `src/app-source`, and real/mock composition
roots. The current Session source transports the existing generated commands,
snapshots and events; additional domain interfaces arrive with their journeys.
Selection/configuration queues, send admission and per-Session drafts live in
the controller. `SessionScreen` composes the same composites in both modes.
`real-source` owns Tauri connection and platform calls; `mock` owns only an
in-memory world. `index.html`, `fixtures.html` and `mock.html` are separate Vite
entries. The browser mock needs no native host. The acceptance host uses only
its disposable store when rendering the mock entry.

The pilot covers existing messages, approvals, Stop and organization. The design
below also describes the incremental boundary for the remaining M1 journeys;
those capabilities are not claimed as implemented by this extraction.

### Modes and boundaries

- **Separate modes, shared UI.** Mock mode owns a consistent simulated world; real
  mode owns real state and exposes only its supported capabilities. No
  per-capability mock fallback inside real mode. One set of screens and
  composites; no mock-specific layout, copy or interaction.
- **Isolation.** Mock actions never invoke real providers or mutate real app
  history or workspaces. Mock code is not part of the real application entry.
  Real failures and missing capabilities stay observable.
- **Incremental contracts.** Durable contracts stay Rust-generated. Where a
  generated contract exists, both sources speak it, so existing mappers are reused
  unchanged. For a capability without a contract, the source interface defines a
  *provisional* type that is the proposal for the Rust contract and is replaced
  by the generated type during real integration. No permanent third type layer.
- **A boundary, not a monolithic file.** Source selection is explicit, per domain,
  and added as journeys need it. No speculative layers for capabilities not being
  built.

### Shared app and source boundary

```text
Shared product UI: screens, composites and interactions
                         |
      Shared application layer: controllers, view mapping, read caches
                         |
             Domain data and action interfaces
                         |
          +--------------+--------------+
          |                             |
       MockSource                   RealSource
   World + scenarios            Real data/command mapping
                                        |
                            Generated contracts / Tauri
                                        |
                            Engine, providers and storage
```

The boundary expresses application needs such as sending a message, answering a
Request or loading older history. Tauri command names, connection sequences and
provider protocols stay inside the real implementation. An illustrative Session
interface, not a final payload specification:

```ts
interface SessionSource {
  control(sessionId: string): Readable<SessionControlData>
  history(sessionId: string): Readable<HistoryWindowData>
  items: ItemReader

  select(sessionId: string | null): Promise<CommandAdmission>
  send(input: SendMessageInput): Promise<CommandAdmission>
  answer(input: RequestAnswerInput): Promise<CommandAdmission>
  stop(input: TurnTarget): Promise<CommandAdmission>
  loadOlder(sessionId: string): Promise<void>
}
```

- Control data holds the current actionable state; history describes the loaded
  window. Stop, composer availability and pending Requests never depend on which
  historical Turns are visible.
- `CommandAdmission` is acceptance or rejection, not completion. Progress, Request
  resolution and terminal outcomes arrive as source updates. Transport uncertainty
  stays distinguishable from a confirmed rejection.
- Selection stays an explicit action (the engine marks the Session read); reading
  a cached window must not perform that mutation.
- Capability differences are expressed as data, available actions and their
  reasons. A not-yet-integrated feature is absent in real mode and tracked on the
  board.
- Relative time, icons, grouping and other presentation rules stay in shared
  mappers. Mock and real never acquire separate formatting rules.
- Folder and file selection, file access, editor opening and window operations go
  through a platform boundary with a simulated implementation in mock mode.

### State ownership and application lifetime

| State | Owner | Examples |
| --- | --- | --- |
| Authoritative domain state | Real engine, or `MockWorld` in mock mode | Projects, Sessions, Turns, Requests, queue, saved settings. |
| UI read cache | Shared application layer | Session list projections, loaded history windows, Item content. Derived; never invents an outcome. |
| Interaction state | Shared controllers or the component | Selected view, drafts, open menus, scroll position. A settings form draft is distinct from the saved setting. |
| Scenario execution state | Mock runtime only | Scenario stage, awaited answer, scheduled events, simulation clock, deterministic identifiers. |

Use small domain stores with the existing `useSyncExternalStore` pattern; no new
state-management dependency. Keep Item-level subscriptions and separate structural
changes from text fragments. Create the source at application startup outside
React screens; navigation and remounts neither restart work nor recreate the
world. Controllers own selection and send ordering and drafts independently of
the mode.

### Mock world and scenarios

`MockWorld` holds one connected set of entities with stable identities. Shared
transition functions handle commands and simulated external observations and
apply related changes together before publishing: answering a Request changes its
receipt, Session attention and the subsequent work at once. No surface keeps its
own authoritative copy.

| Scenario part | Responsibility |
| --- | --- |
| Starting world | Seed Projects, Sessions, history and relationships; fixture samples are the natural seed. |
| Capability profile | Supported operations and provider availability. |
| External behavior | How submitted work produces text, tools, Requests, delays, failures and terminal outcomes. |

Scenarios are typed TypeScript modules and small state transitions: no scenario
language, no workflow framework. Fixture-local demo controllers are not the
application runtime. Ordinary user actions stay usable throughout a scenario; the
owner never advances screenshots or types magic prompt text.

Runtime scope, deliberately small:

- In memory, with a controllable clock, deterministic identifiers and an ordered
  event queue. Shared presentation timing reads the same clock (presentation timestamps and interrupted notices share the injected clock).
- Reset creates a new run identity; scheduled work from an earlier run cannot
  mutate the new world. Components own no provider-simulation timers.
- A scenario and its stage are addressable from the URL, so any state can be
  reopened and captured reproducibly. A reload reopens that address.
- "Application restart" is a world transition that drops live work and expires
  Requests as the product promises. It is not evidence about real persistence.
- A development panel selects and resets the world, controls time and triggers
  defined failures. It is separate from product navigation.
- **Deferred:** persisting a development run across reloads (IndexedDB) and a
  native host mode that skips the engine. Add them when a concrete need appears.

### Hosting and isolation

- **Browser:** a third Vite entry, `mock.html`, beside `index.html` and
  `fixtures.html`, with its own composition root. The real entry never imports
  mock code. This is the fast iteration and owner-viewing path.
- **Native webview:** the existing acceptance build with an isolated
  `SPHYRNA_DATA_DIR`, navigated to `/mock.html` the way the parity harness opens
  `/fixtures.html`. The host still constructs its engine on the isolated store;
  the mock page never calls it. This gives WebKit rendering and captures
  without a host change.
- **Invariant:** a mock run never opens the user's real store and never starts a
  provider. The ordinary application path keeps its real source with no fallback
  to simulation.

Code placement:
`apps/desktop/src/app-source/` for domain interfaces and provisional types,
`apps/desktop/src/real-source/` for the engine connection and platform
operations, `apps/desktop/src/mock/` for world, scenarios, clock and the
development panel, with composition roots under `apps/desktop/src/app/`.

### Checks

- **Mock journeys:** a `mock` selection in the native harness replays each journey
  through visible controls in the same webview and saves captures. A journey
  assertion is written once and, where the observable flow is shared, reused for
  the real run with its own setup and additional effect assertions.
- **Narrow tests** for named risks: cross-surface consistency after a command,
  stale scheduled events after reset, work continuing during navigation,
  switching Sessions during a send. A small standard test runner for world and
  controller logic is a permitted development dependency; record it when added.
- **Real mode** keeps the existing policy unchanged: native acceptance with only
  the external provider scripted. Mock evidence never substitutes for it and
  proves nothing about connection races, process cleanup or storage effects.
- **Mock/real comparison** of the same state replaces fixture/app pairing once a
  journey's mock is accepted; fixture/mock pairing guards the composites.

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

[Session lifecycle](specs/session-lifecycle.md), [durable history](specs/durable-history.md) and [continuation](specs/session-continuation.md) own current behavior. An explicit follow-up starts a fresh runtime and resumes the stored conversation; prior Items and Requests are not replayed and no replacement conversation is created. Startup currently loads all Sessions, Turns, Items, Requests and receipts; detail reads clone the selected Session.

Runtime registry callbacks commit the exact launchd label before registration,
then the validated coalition and boot-session UUID before the private launcher
executes Codex. Both setup inspection and Turn runtimes use this boundary.
Cleanup removes a record only after confirmed coalition/job cleanup; failure
keeps it and blocks new work. Launch reaping runs outside the engine lock, so
history is readable immediately. Setup and sends wait until reaping succeeds.
The boot UUID prevents selecting a reused coalition after reboot. Cleanup retains its process scans; scanning on every message or at a fixed 200 ms interval is no longer used. The current ownership mechanism uses macOS private APIs; packaging remains open.

Untested CLI versions require an in-memory acknowledgement for the default
provider instance and exact version. Before accepting a message, a Turn-bound
provider checks its executable version outside the engine lock; no provider
runtime starts. The engine then rechecks the command receipt, current state and
setup generation under the lock before committing. An unacknowledged version
refuses the command without a Turn or message Item, preserving the composer draft
(D-33). Preparation is retained by that bound provider for execution; a later
draft inspection cannot replace its executable. Missing-provider failures still
settle an accepted Turn as specified. A Turn's late version report cannot
overwrite a newer setup generation. Acknowledgements are not restored from
receipts or saved history. Opening history alone performs no version probe.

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
updates. The shared Session controller serializes selection requests before detail reads; connection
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

Read at the pinned commit ([README.md](reference/README.md)), mainly `packages/contracts/src/orchestrationV2.ts`, `packages/provider-core/src/server/ProviderAdapter.ts`, `docs/internals/overview.md` and `docs/orchestration-v2/`. These are the ideas that make its session handling work, restated without its implementation:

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


The Tauri shell is a thin host: it forwards commands to the engine and engine events to the web view. The engine can run and be tested without it. Configurable window-close background behavior remains a target (D-11, milestone M2). Explicit Quit follows [durable-history.md](specs/durable-history.md) and awaits runtime cleanup before closing.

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

UI and engine boundaries hold whether one session or several build them. Assign
responsibilities in [status.md](status.md) or the active plan under D-36; changing
the model or chat organization does not change the architecture below.

- **Contracts belong to the engine.** Ids, entities, commands and events are Rust types in the contracts crate. Their TypeScript types are generated (D-3) and never edited in the UI.
- **View types belong to the UI.** Each feature's `<feature>-view.ts` describes what a composite shows, for example a formatted time or a delivery state. View types are not engine state and do not have to match contracts one to one.
- **One mapping per feature.** When a screen is wired to the engine, one module per feature maps contracts to view types. Composites never import contract types or engine stores; screens hold the wiring ([STYLEGUIDE.md](design/STYLEGUIDE.md), "Layers").
- **States must agree.** A state a view type shows, such as a Request being expired or a message failing to send, must come from a glossary term or a spec. Until the spec exists, the state is a placeholder, listed in [backlog](backlog.md) (for example, the runtime mode set before the D-7 spec). When a spec fixes the states, the views follow in the same change or get a backlog entry.
- **Samples are not contracts.** Fixture samples show what the UI can display. They are not evidence of engine behavior.
- **What the UI needs** from the engine, surface by surface, is listed in [engine-needs.md](design/engine-needs.md). Check a spec or contract against it.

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

Checkpoint detection and initial baselines for folders that become Git repositories, worktree management, and the Claude provider protocol remain open. See [backlog](backlog.md) for the current work and decision boundaries.

## Paged history (planned)

The owner selected paged history over a separate full-detail lazy-loading stage
on 2026-11-13. D-34 also accepts detecting cold corruption on first access while
retaining the existing storage-error policy. D-38's correction clarifies simple
upward conversation loading after the broad visual draft was rejected. The
technical spec/contract and implementation plan remain draft. This is planned behavior, not the
current store/read implementation described above.

The domain behavior lives in [paged-history.md](specs/paged-history.md), the exact read/event seam
in [the contract](specs/paged-history-contract.md), and engine/UI/integration responsibilities in
[the draft brief](plans/paged-history-brief.md). Summary startup and indexed command-receipt lookup are
included in that package. Turn overviews, nested work/receipt pages and versioned
text chunks prevent a long Session, one large Turn or one output from forcing a
full history load; authoritative live controls remain independent of the viewport.

The active visual proposal is only a small top-edge loading indicator followed
by the preceding Turn, preserving the viewport anchor. The semantic render-index,
manual body-navigation and clipboard-job expansion is withdrawn. Reconcile the
remaining internal read/render proposal with ordinary content presentation and
review the [replacement draft](design/paging-states.md) before application work.

Preserve the single writer, atomic migration/receipts, completed-content-only
persistence and owned-runtime recovery. Reads need real index bounds and live
sequence fences; clipping a full decoded Session or retaining every visited page
would not satisfy the design. Active provider-work memory and the full list of
Session summaries are measured separately from cold historical content.

The earlier two-stage brainstorm is superseded by this one integrated paging
proposal. No retention/deletion policy, provider context compaction, dependency
replacement or history implementation has been introduced. Acceptance and read/
memory measurements are specified in the new package; no performance result is
claimed before implementation.
