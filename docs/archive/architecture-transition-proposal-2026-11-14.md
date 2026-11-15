# Original post-M1 architecture proposal — historical record

> Superseded on 2026-11-14 by the owner-approved [two-stage recovery plan](architecture-recovery-2026-11-15.md). The original proposal is retained below with its original source identity and sequencing assumptions. It grants no current implementation or execution authority.

---

# Post M1 architecture transition

Status: queued. Planning requested by the owner on 2026-11-14. Implementation
starts after the [mock-first M1 delivery](mock-first-app.md) closes, not during
its remaining integration or acceptance. This plan authorizes no product changes,
provider runs, packaging actions or Git publication.

## Goal and user outcome

Keep Rust, Tauri, React and SQLite, while making future changes local and easier
to verify. A new provider, setting or Turn follow-up should fit an explicit
ownership boundary instead of expanding a controller that knows the whole app.
Preserve delivered M1 behavior, durable data, visuals and recovery guarantees.
Make the development loop reproducible: an implementer can exercise the affected
flow, select meaningful checks and identify exactly which source and binaries ran.

The target is a modular local application with one authoritative transition
boundary, not a distributed system or a general orchestration framework.
Modularity is judged by dependencies, state ownership and change impact, not
file counts. Structural improvements do not imply measured performance gains.

## Position after M1 and activation

The owner requested this transition **after** the current M1 delivery plan.
The default entry gate is R7: accepted M1 behavior/visuals and the delivery and
packaging conditions recorded by that plan. R6 is a verified candidate, not
delivery; completing J06 alone also does not activate this work. If the owner
chooses a different handoff, record that explicit sequencing decision here
without relabeling an R6 candidate as delivered.

Before activation:

1. Read the M1 closeout, status, roadmap and affected implemented specs. Record
   the delivered commit, schema, generated contracts, build, provider versions
   and outstanding accepted limitations.
2. Verify that M1 writers and native acceptance have released the relevant paths
   and runner. Do not touch their preparation checkouts or use their dirty state
   as the transition baseline.
3. Reconcile every proposed change against delivered code. M1 may already have
   solved it: mark that work satisfied with evidence or remove the obsolete
   proposal. Claude and checkpoint integration remain M1 obligations; this plan
   is not a destination for deferring them.
4. Assign one implementation completion owner and explicit path ownership.
   Planning approval is not standing implementation or live-provider authority.
5. Select the first bounded slice and checks. Maintain a working application
   between slices. Do not develop M2 features concurrently through the same
   changing boundaries without an explicit ownership/dependency agreement.

No deadline or effort estimate is inferred. Size the slices after inspecting the
delivered baseline; current M1 preparation is not a reliable estimation basis.

## Evidence and limits of the starting analysis

Investigation and planning date: 2026-11-14. Main moved from `10d65b2` to
`04645bf2c0c02b161b4967b0db3b5f84fb0a4f09`; that delta changes only status,
journeys and the active M1 plan. These observations concern that source, not the
future delivered M1 application. File links below resolve current source and
must be checked against this recorded identity when interpreting the observation.

| Observation and source | Implication | Recheck at activation |
| --- | --- | --- |
| [Engine dispatch](../../crates/sphyrna-engine/src/lib.rs) contains admission, routing, transition, effect execution and shutdown. Domain files such as [queue](../../crates/sphyrna-engine/src/queue.rs) use broad parent access. | File extraction alone has not established narrow ownership. Separate decisions from coordination without breaking ordering. | Actual mutation access and responsibilities already extracted by M1. |
| [SessionController](../../apps/desktop/src/app/session-controller.ts) mirrors settings, providers, diagnostics, attachments and other sources into a shared state/listener set. [SessionScreen](../../apps/desktop/src/screens/session-screen.tsx) subscribes to it. | Domain interfaces still converge into broad invalidation and change coupling. | Remaining broad subscriptions after J06; render cost requires measurement. |
| [Provider crate](../../crates/sphyrna-provider/src/lib.rs) defines Provider and exports ProcessProvider; [engine dependencies](../../crates/sphyrna-engine/Cargo.toml) include this crate. | Interface and concrete process implementation share a production dependency boundary. This does not prove the engine starts a fake provider. | ProcessProvider consumers, Claude placement and acceptance-only dependencies. |
| [Composition root](../../apps/desktop/src/app/main.tsx) creates the controller outside React; [host](../../apps/desktop/src-tauri/src/main.rs) delegates to the engine. | Preserve lifetime independent of screen mounting and keep transport thin. | Disposal, hot reload and source replacement after extraction. |
| [Check runner](../../scripts/check.mjs), [engine runner](../../scripts/engine-integration.mjs) and [staging](../../scripts/process-staging.mjs) provide real integration and hashed binaries; [ESLint](../../eslint.config.mjs) has no architectural import restrictions. | Extend existing tooling with focused selection and boundary checks. | Current selectors, manifests and guards at M1 closeout. |
| [Checkpoint mechanics](../../crates/sphyrna-checkpoint/src/lib.rs) were not connected to Turns in this main source. | Settlement and workspace ownership need an explicit integration boundary. | Inspect completed M1 integration; do not treat this historical gap as remaining work. |

J06 preparation was inspected separately: engine base `d7caedb`, UI base
`adf7c5f`, with active uncommitted changes in `/tmp/sphyrna-r5-paging-*`.
Canonical normalized content, summary/recovery startup, bounded nested/text
reads, control/page/text stores, 64 KiB fragments, shared 16 MiB/1,000-entry
cache and four active/64 queued reads were preparation, not assembled acceptance.
The [journey board](../journeys.md) owns their eventual outcome. Temporary paths
are historical identities, never required inputs for executing this plan.

Existing [J06 experiments](../reference/journey-j06-recovery-findings.md#focused-alternatives-after-resume--2026-11-14)
support eliminating duplicate payloads and repeated cache-size serialization.
They do not establish native RSS or control-latency gains. The volatile-output
experiment measured retained text bytes, not heap usage.

### T3 comparison

Reference pin: `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, verified against the
local checkout. Relevant files read under that pin:

- `docs/internals/overview.md` and `connection-runtime.md`: execution ownership
  stays with the workspace host; shared client lifetime is independent of views.
- `apps/server/src/orchestration-v2/ThreadCommandExecutor.ts`: keyed command
  serialization. `EventSink.ts`, particularly `commitThenPublishNow`: transaction
  and publication still require explicit ordering after responsibility separation.
- `ProviderCommitBatch.ts`: bounded batching distinguishes snapshot work from
  control boundaries. Its limits and Effect implementation are not Sphyrna defaults.
- `docs/internals/adding-a-provider.md`, `packages/provider-core/src/server/ProviderHost.ts`
  and `packages/provider-testing/src/replayGate.ts`: provider seams, real-protocol
  replay and controllable ordering barriers.
- `scripts/check-changed.ts` and `docs/internals/performance-regressions.md`:
  impact-based checks and measurements against the active application path.

The [reference index](../reference/README.md) resolves the checkout. T3's remote
and multi-client scope explains infrastructure Sphyrna does not currently need.
Its large orchestrator is not a file-layout template. Adopt ownership and
verification ideas, not its Effect graph, RPC stack or package count. No reference
code is copied by this plan; future adaptations follow
[reference-port](../workflows/reference-port.md) and third-party notice rules.

## Scope and invariants

In scope: development tooling, frontend ownership/subscriptions, engine module
boundaries, provider interface separation, delivered runtime/settlement ownership
and measured resource-policy corrections. Keep commands, generated wire contracts
and persistence format unchanged by default. Any necessary change gets an explicit
compatibility assessment inside this plan, never hidden in a file move.

Preserve throughout:

1. Durable state and command receipt commit atomically. No provider/workspace
   effect follows a failed transaction. Admission is not completion; duplicate
   commands do not repeat effects.
2. Commit/publication order, epoch/revision fences and stale-result rejection.
   Smaller lock scopes cannot publish newer transitions ahead of older committed
   ones. Preserve J06 projection-failure rollback protections.
3. Provider I/O stays outside decision/SQL work. Runtime ownership, response
   permits, shutdown and recovery remain truthful across cancellation/process loss.
4. Stop, pending Requests and send eligibility remain independent of the loaded
   history window. Cache absence proves neither deletion nor terminal status.
5. D-37 cut-off unfinished content stays available until application relaunch.
   No silent eviction, persistence or truncation; saved history and receipts
   retain their no-automatic-pruning rules.
6. Normal Markdown, whole-reply copy, scroll anchors and supported large
   work/output/diff behavior remain. No special giant-Markdown renderer or
   plain-text fallback.
7. Mock never calls real providers/stores/workspaces; real never falls back to
   mock. Both retain shared product UI and truthful capabilities.
8. Provider instances own configuration/account lifecycle. Names/icons are valid
   presentation data; behavior uses capability and current eligibility rather
   than driver-name branches in screens or engine rules.
9. Preserve workspace exclusivity and the distinction between provider terminal,
   runtime cleanup and required Turn settlement. Navigation owns none of them.
10. Existing acceptance/failure cases remain obligations. Faster checks and
    structural guards do not replace native user-flow evidence.

Excluded: M2 features, execution graphs, remote-server deployment, new state
libraries, generalized event buses, broad repository-trait frameworks, automatic
event-log/outbox adoption, runtime reuse, DB worker/WAL/parallel-reader adoption,
OS ports, provider installation and global configuration changes. Conditional
experiments below do not authorize shipping those mechanisms.

## Target ownership and file organization

The composition root constructs sources and owns lifetime. Screens bind domain
views/actions and compose approved visual units. Domain controllers own interaction
state and cross-action ordering; read stores own derived caches. Real sources own
Tauri transport; mock sources own simulation. Sources do not gain separate product
rendering rules.

The engine stays the sole coordinator of accepted transitions. Domain decisions
receive necessary inputs and propose changes/effects; they do not acquire SQL or
provider access merely by moving into separate files. Storage commits, publication
preserves order, and runtime effects return observations through the same engine.

| Owner | Owns | Must not own |
| --- | --- | --- |
| Application root | Construction, disposal, application lifetime | Feature rules/provider protocols |
| Session coordination | Selection/unread order and genuinely cross-feature sequencing | Copies of every domain's state |
| Composer flow | Draft, send feedback, attachment-to-message sequence | Provider wire behavior or another authoritative queue |
| History stores | Pages/text, read leases, anchors, budgets, fences | Current control authority/durable outcomes |
| Settings/provider UI state | Saved values, edit drafts, availability presentation | Provider sessions started as rendering side effects |
| Engine coordination | Admission, revalidation, commit/apply/publish/effect order | Visual formatting/driver branches |
| Domain decisions | Queue, Request, organization, continuation rules | Arbitrary mutation of global storage/runtime state |
| Runtime lifecycle | Owned work, cleanup, cancellation | Completion before required settlement |
| Provider adapters | Native protocol/correlation and capability semantics | Engine/Tauri/React dependencies or another instance's mutable state |
| Storage | Canonical data, receipts, bounded reads, migrations | UI caches/provider execution |

Retain stable visual composites. Suggested destinations are subject to the entry
audit, not required empty directories:

```text
apps/desktop/src/
  app/                       # construction and lifetime
  app-source/                # domain ports; generated contracts reused
  session/                   # selection and Session coordination
  composer/                  # draft/send/attachment application flow
  history/                   # J06 stores, leases and bounded reads
  settings/                  # settings/provider application state
  real-source/               # transport and real-source mapping
  mock/                      # world, scenarios, clock; actual domain modules
  screens/                   # thin binding and composition
  components/                # visual composites and shared UI
  generated/                 # Rust-generated contracts

crates/sphyrna-engine/src/
  lib.rs                     # small public facade
  command_dispatch.rs        # admission and coordination
  transition.rs              # commit/apply/publication invariant
  runtime_lifecycle.rs       # owned work and shutdown
  session_state.rs
  queue.rs, question.rs, organization.rs, continuation.rs
  history/                   # canonical/read/recovery/projection responsibilities
```

Keep existing names where suitable. Do not move everything first. Separate
behavior-preserving relocation from state ownership changes. Temporary re-exports
need a removal step in the same slice; never maintain two authorities. Narrow
visibility and dependency direction matter more than directory depth or line limits.

## Staged execution

Default order: P0 → P1 → P2 → P3 → P4 → P5 → P6. Reproducible checks precede
high-risk state changes. Independent tooling/fixture tasks may run in parallel
after ownership is assigned; transition and lifecycle changes must not. Combined
integration and native acceptance have one owner and one runner.

### P0 — Reconcile delivered M1 and establish the baseline

**Rationale:** central files and missing integrations may differ after M1.
Refactoring against the research snapshot risks unnecessary changes or loss of
accepted behavior.

Trace dependency/state ownership for send, queue, Stop, Request answer, Session
switch, restart and checkpoint settlement. Follow one success and one failure/
cancellation path through UI/source/host/engine/adapter/storage. Identify proposals
already satisfied. Inventory durable, live, derived-cache and interaction state;
distinguish runtime tasks from entities even under one lock.

Record the delivered source/build/schema/contracts, visual references, retention
policy and check commands. Capture missing baselines using the measurement protocol
below. Reuse M1 evidence only where source/build and scenario remain applicable;
do not automatically rerun every historical suite.

**Exit:** baseline and revised slice list recorded here, exact identities, known
gaps, named completion owner and first slice. Set performance/regression budgets
before optimization results are available. Existing unrelated failures retain
their identities; do not silently treat an unknown baseline as passing.

### P1 — Reproducible development and verification

**Rationale:** lowering the cost of proving changes benefits every later slice
and reduces pressure to substitute compilation for behavior evidence.

1. Extend existing runners with focused suite/case selection where missing.
   Maintain an inspectable change-to-check mapping including dependents, contracts,
   migrations and process ownership. Unknown changes request explicit selection
   or broader checks, never an automatic empty selection.
2. Expose the existing acceptance host/scripted peers as a repeatable native
   development path with disposable store/workspace and explicit mode/fixture
   identity. Preserve normal production data paths. Clean owned processes and
   retain failure evidence. This path cannot overlap native acceptance.
3. Keep browser mock, scripted native and live native distinct. New live runs
   require explicit bounded authority; a convenient developer command grants none.
4. Extend current artifact manifests with commit/dirty-input identity, lockfiles,
   relevant tool versions, generated contracts, binary hashes, fixture, mode,
   checks and cleanup. Reuse evidence only when relevant inputs match, not merely
   because a previous log exists.
5. Enforce forbidden imports: components to Tauri, mock to real-source, application
   rules to visual implementation, engine to concrete adapters/host. Resolve
   existing violations in owned slices; no broad permanent exemptions.
6. Seed reusable protocol replay from existing authorized records, retaining
   version/protocol identity and scrubbing sensitive data. Add explicit gates for
   timing races. New live recording needs separate authority. Replays run through
   actual adapter/engine/store and supplement native acceptance.

**Checks:** positive/negative cases for selection and import guards; runner failure
and cleanup; one real scripted-native flow through the developer entry; replay
through a real adapter/store. Replacing sleeps must not remove the process boundary
from process tests. Use controlled time/IDs for decisions where it adds confidence,
without turning the entire runtime into a test framework.

**Exit and reversal:** existing commands remain usable, check selection explains
coverage, and failure cleanup works. If the new selector is unreliable, remove it
and keep explicit existing commands. No product migration is involved.

### P2 — Narrow frontend state ownership one feature at a time

**Rationale:** separate interfaces do not prevent broad invalidation if every
domain is copied into a shared controller snapshot.

Start with settings/provider administration if the delivered controller still
mirrors it. Give it explicit state/actions and subscriptions; preserve saved/draft
values, retries and instance identity. Remove its global mirror while preserving
genuine cross-feature effects. Then isolate composer/send/attachment sequencing,
followed by diagnostics and changes/revert state where needed. Selection and unread
ordering stay in Session coordination.

Preserve a single source connection and the existing store pattern. Do not reconnect
per feature or introduce a new state library. Mock implements the same boundary
without copying production persistence. Keep attachment preparation → message
admission → attachment association as one explicitly coordinated flow.

Related multi-domain updates must become visible coherently before notification,
or carry a shared committed revision for reconciliation. Narrow subscriptions must
not produce contradictory controls. Bind read leases/disposal to actual consumer
lifetime; evicting history cannot remove actionable Requests.

**Checks:** failed save, draft retention, selection during send, attachment admission,
answer during navigation and stale async results; notification/render measurement;
affected native flows and comparable mock/real pictures. Visible differences follow
parity and independent design review; refactoring never approves fixture changes.

**Exit and reversal:** no duplicate authoritative mirror, no unrelated feature
notifications for ordinary updates, one connection, preserved behavior. Revert one
feature extraction if needed; do not keep both state owners. Close a feature before
starting its dependent slice.

### P3 — Separate engine decisions from coordination

**Rationale:** broad State access couples rules to process lists, SQLite and unrelated
domains. Keep proven serialization while narrowing what a rule can see or change.

Pilot one command family, preferably organization or queue after tracing its real
dependencies. Supply explicit inputs and return proposed changes, receipt outcome
and effects as needed. Pass time/IDs where decisions need determinism. Prefer
concrete internal types; a trait needs an actual second implementation or boundary.

Keep preflight separate from authoritative revalidation. The coordinator rechecks
command identity, generation, Session/workspace ownership and eligibility before
commit. Extract dispatch/transition/publication only after the pilot is verified.
Narrow module visibility; relocating wildcard imports is not completion.

Initially retain the lock, writer, schema and receipt semantics. Do not combine
this stage with DB concurrency, queue capacity or wire changes. Provider observations
use the same transition boundary. A newly extracted publisher cannot do fallible
store reads after commit and leave a partially published transition.

**Checks:** real SQLite retries/idempotency, transaction and projection rollback,
preflight/generation races, affected queue/Stop/answer ordering and native pilot
flow. Decision tests cover real policy branches, not getters or implementation
shape. Inspect transaction/publication evidence before repeating the extraction.

**Exit and reversal:** relevant decisions cannot directly perform SQL/provider I/O
or mutate unrelated runtime state; one transition coordinator orders effects.
Revert one command family's extraction without data conversion or schema downgrade.

### P4 — Clarify provider, runtime and settlement ownership

**Rationale:** new adapters and post-Turn work should not require driver branches
in engine rules or make process lifetime depend on screen/cache lifetime.

If still needed, move ProcessProvider/scripted implementation out of the production
interface dependency. Choose test support or an existing adapter home from actual
consumers; do not create packages speculatively. Keep normalized observations and
runtime registry ports at the provider boundary. Host composition registers real
adapters. Check normal and acceptance dependency graphs separately.

Audit delivered Codex and Claude paths for instance-owned configuration, native
correlation, cancellation and truthful capabilities. Distinguish static support,
current instance availability and per-Turn eligibility. Preserve native option IDs
and uncertain delivery; no universal capability language or protocol that erases
provider differences.

Extract lifecycle ownership where still mixed: accepted launch, runtime, terminal
observation, required settlement, cleanup, shutdown and restart recovery. Apply
delivered checkpoint policy rather than inventing new completion rules. Workspace
reservation releases only at the existing safe boundary, including relevant
cleanup/settlement. OS mechanisms stay at adapter/platform edges; no new OS port.

**Checks:** both adapters' relevant recorded/scripted process cases; launch failure,
early Stop, late answer, terminal with pending cleanup, restart, checkpoint failure
and workspace contention. Verify actual disposable workspace effects and affected
native flows. Installed-provider runs require both compatibility need and authority.

**Exit and reversal:** production interface is independent of concrete adapters/test
transport; lifecycle ownership is explicit and behavior preserved. Separate package
moves from lifecycle edits. Revert either independently; temporary re-exports must
be removed before closure.

### P5 — Select resource changes from measurements

**Rationale:** bounded history does not bound every live buffer, unfinished body,
allocation or render. Concurrency rewrites without diagnosis can increase work.

Inventory each buffer/queue: owner, entry/byte accounting, producer/consumer,
release condition, overflow behavior and reconstructability. Include provider
frames, engine events, host IPC, renderer startup/replay, read queues, retained text
and parsed/rendered content. Encoded JSON bytes are not RSS; 64 KiB frames do not
bound total queued memory.

Keep current correct behavior unless the baseline identifies a problem:

| Measured problem | First candidate | Escalation only with evidence |
| --- | --- | --- |
| Tiny fragments dominate CPU/IPC | Bounded merging of adjacent same-Item/field fragments; flush at control/terminal/completion boundaries | Transport scheduling changes if merging is insufficient |
| Renderer cannot catch up | Explicit bounded buffer and authoritative resync | Acknowledged forwarding/backpressure if host accumulation is demonstrated |
| Stop/answer delay under load | Separate queue, lock and adapter-write delays; preserve control delivery/fairness | Bounded channel redesign with explicit cancellation and overflow semantics |
| History reads delay commands | Remove redundant work and nonessential work under lock; inspect SQL plans | DB worker/reader experiment covering sequence consistency and write contention |
| Unchanged bodies render repeatedly | Stable identities, narrow subscriptions, expensive-mapping memoization | Notification batching with terminal flush; no default parser replacement |
| Interrupted output increases active-path CPU | Separate retained-readable content indexes from active correlation if scans are proven | Retention/storage policy change only by separate owner decision |

Never discard unprocessed provider state just because renderer data can be reread.
A bounded channel can deadlock when the consumer is needed to poll its producer or
control path: verify the whole topology. Preserve Request/terminal order, trim counts,
revision fences and shutdown drain/cancel behavior. Batching needs a measured
responsiveness budget and maximum wait.

**Exit and reversal:** selected optimizations have paired evidence and preserved
behavior, or are rejected with reasons. No demonstrated need is a valid result.
Remove unsuccessful mechanisms instead of accumulating disabled frameworks.
Persisted-format experiments require a separate migration/backup/compatibility
assessment before touching delivered data; never downgrade a live user store.

### P6 — Assemble and leave one verified architecture

Inspect the combined dependency graph/state owners. Remove temporary facades,
duplicate state, obsolete paths and expired exemptions. Check real/mock entry
dependencies and source lifetime. Update architecture, command docs and affected
specs to match implementation; do not record deferred proposals as current facts.

Run justified combined regression on the assembled build: first/follow-up message,
streaming, queue/Stop, Requests, history navigation/reload, restart/resume, settings
and checkpoint/diff across supported providers. Retained Revert follows M1's final
C3 decision. Reuse exact applicable evidence, but separate slice passes cannot
establish assembled behavior. Keep visual and owner acceptance distinct.

Independent implementation review of changed transaction/lifetime boundaries is
proposed for the execution assignment; this plan dispatches none. Existing visible
change design review obligations remain. After substantial relocation use the
documentation continuation check: a fresh reader must find owners, safe commands,
evidence and next action without this chat. Follow the applicable delegation rules.

**Exit:** completion criteria below, residuals with owners, no permanent old/new
architectures. Transfer durable facts and archive this plan under the documentation
workflow when complete.

## Measurement protocol and decision criteria

At P0 record actual commands and fixture identities here or in linked artifacts.
Use disposable generated stores/scripted peers, never real user data or credentials.
Measure engine and WebView separately and exclude scripted-peer memory where
possible. Record limitations when per-process attribution is unavailable.

Suggested workloads can be calibrated once at P0 to represent delivered M1, then
held constant across comparisons:

| Workload | Contrast | Measurements and decision |
| --- | --- | --- |
| Startup | Same Session count with 10× completed history; separately 10× Sessions | Start → usable shell and selected control/window, CPU, records/bytes read, engine/WebView RSS. Distinguish history growth from summary growth. |
| Session navigation | Repeat A/B, then visit enough histories to exceed cache budget | Selection → usable controls/text, IPC calls/bytes, queued reads, retained cache, idle RSS. Cache should plateau; allocator RSS need not shrink immediately. |
| Stream shape | Equal total text, many small versus fewer large fragments | Events/IPC/encoded bytes, CPU, notifications, React commits/render duration, long frames and resyncs. |
| Controls under load | Active stream plus older reads; Stop/answer at explicit gates | UI action → admission → adapter write, separately terminal/receipt confirmation; lock wait/hold, SQL/projection/commit time and oldest event age. |
| Delayed renderer | Delay consumer then reconnect | Peak buffers, resync duration/count, exact final content/control and no duplicated effects. |
| Volatile retention | Repeated interrupted/failed Turns then restart | Retained Items/raw bytes, next-Turn CPU, RSS slope; D-37 readability before restart and correct loss afterwards. |
| Development loop | Settings, decision and shared-contract changes | Check selection, wall time, resource use, build reuse and missing coverage. Faster incomplete verification is not improvement. |

Record OS/hardware, build profile, tools/providers, fixture seed and warm/cold
conditions. Cold application launch is not proof of cold OS disk cache. Start with
five paired runs and median/range; do not claim reliable p95 from five samples.
Collect more only when variance or the decision warrants it. Keep instrumentation
identical across baseline and candidate and account for its overhead.

At P0 define responsiveness/regression budgets from baseline and product needs
before seeing optimization results. Structural work preserves exact behavior and
hard read/cache limits. Repeatable timing/RSS regressions beyond recorded noise/
budgets require diagnosis. P5 changes must improve their named problem without
degrading controls/correctness/memory elsewhere. No percentage gain is promised.
Record rejected alternatives to prevent repeated speculative experiments.

## Ownership and reversible delivery

### Risks and stop conditions

| Risk | Prevention and evidence | Stop or recovery condition |
| --- | --- | --- |
| A stale proposal undoes an M1 fix | P0 traces delivered paths and records already-satisfied work | Do not assign that slice until the actual gap is identified |
| Narrow stores expose incoherent control/history | Related state publication has explicit ordering/revision; delayed-read/navigation scenarios | Restore the prior coherent update boundary before continuing extraction |
| Decision extraction loses preflight revalidation or idempotency | Real store/process race and rollback checks, including duplicate command IDs | Revert the affected command slice; do not accept a weaker receipt invariant |
| Commit succeeds but publication/effect handling is incomplete | Preserve projection validation and ordered publication; test failure/cancellation boundaries | Stop dependent work and restore the last verified transition boundary |
| Runtime extraction releases workspace ownership too early | Test terminal with cleanup/settlement still pending and concurrent admission | Preserve the original ownership fence until the new one has process evidence |
| Bounded queues block Stop, lose data or deadlock | Exercise producer/consumer/control together, including overflow and shutdown | Reject the optimization; do not silently drop provider state |
| Faster checks miss shared regressions | Dependency-aware selection with explicit unknown paths; assembled acceptance | Use existing explicit/broader checks until selector coverage is corrected |
| Refactoring becomes an indefinite rewrite | One feature/command pilot, working app between slices, no speculative framework | Close or remove an abstraction that cannot demonstrate a concrete ownership benefit |
| Schema changes make reversal unsafe | Default to unchanged persistence; assess migrations separately | No old binary against newer live data without proven compatibility; use disposable copies |

These are implementation gates, not new product acceptance or approval rituals.
Ordinary implementation choices remain with the assigned owner. A change to
retention, product behavior, visual contracts, material dependencies or the entry
sequence follows the existing working agreement rather than being inferred here.

### Assignment and integration

Planning completion owner: this owner-requested architecture planning session.
Implementation completion owner: **unassigned until activation**. The current M1
coordinator retains all active product and native acceptance ownership.

| Future responsibility | Scope | Coordination |
| --- | --- | --- |
| Integration owner | Combined build, generated contracts, evidence, final docs | One contract writer and native runner |
| Frontend slice owner | Relevant controller/source/screen files and tests | No concurrent shared-controller writers |
| Engine slice owner | Decisions/transition/storage and integration tests | Serialize transition/lifecycle changes |
| Provider slice owner | Interface/adapter/test support and fixtures | Coordinate Cargo changes with engine/host owner |
| Tooling owner | Runners, import guards, manifests | Preserve production launch/data paths; verify failures |

One implementer may hold all roles; parallel work is optional. Every assigned
slice names paths, source identity, invariants, checks and rollback. Past M1
authority is not authority for new probes, packaging or commits. No commit/push/
tag/PR is part of this planning task.

Finish or revert a coherent slice before a dependent one. Keep schema changes
out of structural slices. Never reset another session's checkout, stash its work
or roll back user data. Old code compiling is not rollback acceptance: verify the
affected preserved flow after reversal and retain failed-attempt evidence.

## Completion criteria

- Delivered M1 behavior/data/Requests/runtime ownership/retention/visuals remain
  valid on the assembled result; deviations require separate owner agreement.
- Features own frontend state without a global authoritative mirror; connection
  and application lifetime do not depend on component mounting.
- Changed decisions have narrow dependencies; one transition coordinator retains
  atomicity, idempotency and publication/effect ordering.
- Provider interfaces are separate from concrete adapters/test transport; both
  delivered providers retain truthful capabilities and instance isolation.
- Runtime, settlement and workspace owners/release conditions are explicit using
  delivered M1 semantics, without speculative M2 infrastructure.
- Focused commands reproduce behavior, clean failures, identify source/binaries
  and enforce forbidden dependencies.
- Resource decisions use paired evidence distinguishing encoded bytes, retained
  content and RSS. Conditional optimization may close as unnecessary; unresolved
  correctness failures may not.
- Temporary facades/duplicate authorities are removed; docs reflect final code
  and preserve residual obligations.

## Review and handoff

- **Implementation review state:** not applicable; a queued plan with no product
  implementation changes.
- **Last review:** author self-check on 2026-11-14 against `04645bf`, M1's R6/R7
  boundary, current dependency/controller/runner code and pinned T3 transaction/
  batching code. Not an independent architecture or implementation review.
- **Open findings:** implementation not assessed. Final M1 paths, measurement
  budgets and implementation owner are resolved at P0/activation.
- **Next step:** finish M1 delivery, inspect its closeout and reconcile P0 before
  assigning implementation. Queued status and J06 preparation are not a dispatch.
