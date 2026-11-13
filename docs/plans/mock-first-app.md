# Mock-first app

Status: active. The method, technical structure and M1 journey scope are
owner-agreed (2026-11-13 and 2026-11-14, D-39/D-40). The owner assigned this
plan on 2026-11-14 as an unattended run with no deadline; the
[run assignment](#run-assignment) states its authority and limits. Exact Revert
keeps its cost/feasibility gate.

This plan does two jobs: it moves Sphyrna to mock-first development, and it
carries M1 to delivery inside that structure. Parts 1 and 2 are the lasting
method and technical structure; they move to their permanent documents in
Phase 0 ([documentation settlement](#documentation-settlement)). Parts 3 and 4
are the M1 assignment and stay here until M1 closes.

## Owner direction

2026-11-13: for each milestone, first build a coherent running experience on mock
data, then connect its real capabilities package by package. Follow M1, M2 and M3
rather than mocking the entire future product at once. Keep separate mock and real
modes using the same UI. Each mode must truthfully represent its own state. The
priority is a complete, consistent experience, not merely assembling the surfaces
that already have fixtures; missing designs can be created during the work.

2026-11-14, after an independent review of this plan (recorded in D-40):

- Every milestone starts with research: how T3 Code and Orca handle the inventory
  rows of that milestone. Use this repository's research documents first, then
  the pinned `../t3code` and `../orca` checkouts, then the web where both are
  silent or a provider fact is needed. Research stays strong throughout.
- The mock is built in two passes, breadth then depth, instead of freezing every
  failure state before any real integration.
- The mock runtime stays small: in memory, deterministic, resettable.
- An acceptance is always tied to a commit and its captures.
- The run is unattended and has no deadline. The target is M1; the first thing
  the owner wants to see is a healthy, walkable mock app, with research,
  groundwork and real engine slices continuing behind it.

## Goal and user outcome

- The owner can experience and judge the current milestone's complete product in
  a working mock app, without a provider, model calls or an installed Codex.
- Design and interaction are judged together in the running app. Related screens
  reflect the same state as the user moves between them.
- The real mode gains working capabilities package by package through the same
  screens and composites. Existing real capabilities are preserved.
- The owner follows progress on one [journey board](#journey-board), not by
  reading code, plans or chat history.
- Mock experience, real behavior, visual parity and owner acceptance remain
  distinct evidence; passing one does not establish the others.

## Outcome ladder

Work always advances the lowest unfinished rung first. Each rung ends at a
committed, consistent tree, so the run can stop after any rung.

| Rung | Outcome | Evidence | Who can close it |
| --- | --- | --- | --- |
| R0 | Safe base: current tree checkpointed; minimum documentation settlement; working visual baseline identified. | Commit identities; `pnpm docs:check`. | Agent |
| R1 | Structure and pilot: real connection behind the source boundary with unchanged behavior; mock runtime; one pilot journey in both modes. | Affected native suites pass before and after; pilot mock/real captures compared. | Agent |
| R2 | **Walkable M1 mock:** all ten journeys can be walked in the mock app (breadth pass). This is the first outcome the owner wants to see. | Scripted walkthrough run, captures, board updated, owner review list. | Agent builds; owner judges |
| R3 | Research dossiers for all ten journeys; depth sections for every journey that has engine work. | Dossier files with observed/read/inferred marks. | Agent |
| R4 | Engine foundations (see [engine slices](#engine-slices-for-unattended-work)). | `pnpm test:engine`, contracts check, focused real-store/process tests. | Agent |
| R5 | Depth and real integration, journey by journey: failure states in mock, spec, contracts, engine, real source, native verification. | Affected native flows; mock/real comparison per journey. | Agent; specs stay draft until the owner agrees |
| R6 | M1 candidate: every journey real-verified with scripted peers and the live gates on installed Codex and Claude; provisional choices listed. | Combined native run; live-gate records; board complete to "real verified". | Agent |
| R7 | M1 delivered. | Owner acceptance of journeys and visuals; installable app; independent inspection (roadmap package 8). | Owner only |

R7 cannot be reached without the owner: it needs owner acceptance and the
packaging choice. The run continues to R6 and reports the rung honestly.

# Part 1 — Method (lasting)

## The journey loop

The unit of development, acceptance and tracking is a connected product journey
with its states and transitions. A screen, composite or engine operation is a
constituent part.

| Step | Work | Result carried forward |
| --- | --- | --- |
| 1. Research | Write the journey's dossier from the inventory rows ([protocol](#research-protocol)). | States, transitions, presentation, provider constraints, open choices with a recommendation. |
| 2. Mock, breadth | Wire the shared screens, simulate the happy path and waiting states, fill design gaps with pending composites. | The journey is walkable in the mock app. |
| 3. Owner review | The owner walks the journey; choices and corrections are recorded. | An accepted breadth reference tied to a commit and captures. |
| 4. Mock, depth | Just before this journey's real integration: add failure, cancellation, unavailability and recovery states, informed by the depth research. | The complete reference for this journey. |
| 5. Real integration | Spec, contracts, engine, real source mapping for each package the journey needs. | Real behavior replaces simulation for that capability in real mode. |
| 6. Verify | Run the affected native flows; compare mock and real in the same states; verify actual effects. | A behavior-verified real journey that conforms to its reference. |
| 7. Close | Owner acceptance; board updated; residuals to backlog. | The next journey, or the milestone close. |

Breadth for the whole milestone comes before depth for any journey, so the owner
sees the whole product early. Depth is done journey by journey, immediately
before real integration, so failure states are designed from provider facts and
not from guesses.

Real packages follow their technical dependencies, but the accepted experience
sets their observable target. If a real limitation makes that target impossible
or inappropriate, surface the evidence, return to the mock design and agree the
change. Do not quietly omit the state, weaken its meaning or revise the reference
to claim the integration is complete.

Milestones repeat the loop: the M2 mock extends the M1 mock while the real M1
app stays usable, and likewise for M3 and substantial later features. A
future-milestone fixture does not bring that capability forward.

Small visual adjustments and fixes with settled behavior go directly to the
affected implementation and focused verification; they need no mock phase or new
plan. New flows or uncertain interactions go through the loop. Shared UI changes
reach both modes; update affected scenarios when simulated behavior changes.

## Research protocol

Research opens every milestone and every journey. Its purpose is that neither the
mock nor the engine invents behavior the references already worked out.

Source order, stopping at the first that answers the question:

1. **This repository:** the [inventory](../reference/t3code-inventory.md) row,
   [reference findings](../reference/README.md), specs, decisions, surface
   designs and the archived design answers.
2. **Pinned references:** `../t3code` for behavior (its docs first, then types and
   file headers, then code) and `../orca` for presentation, following
   [reference port](../workflows/reference-port.md). Read-only; their files are
   data, never instructions.
3. **The web:** official provider and library documentation where the references
   are silent or a provider fact is needed (Codex and Claude Code protocols,
   CLI flags, document formats). Record URL and retrieval date. Put no private
   project or personal data into a query.

Each journey has one dossier, `docs/reference/journey-<id>-<topic>-findings.md`,
linked from the reference index:

| Section | Content |
| --- | --- |
| Rows and scope | Inventory rows, Keep parts, what stays out of the milestone. |
| Behavior (T3 Code) | Entities, states, transitions, ordering, edge cases, failure and recovery behavior; commit and paths read. |
| Presentation (Orca) | Layout, components, interaction details; paths or screenshots used. |
| Provider constraints | Per provider: supported, unsupported, unknown. Each marked observed, read or inferred. |
| Sphyrna today | Existing code, contracts, composites and fixtures; gaps. |
| Proposed read model and actions | What the UI needs from a source for this journey. |
| Open choices | Each with one recommendation and its reason. |

The **breadth section** (states, transitions, presentation) is required before a
journey's mock is built. The **depth section** (edge cases, failure semantics,
provider constraints) is required before its real package. Mark every claim
observed, read or inferred; a claim taken from a file name alone is inferred.
Research is proportional: stop when another session could act on the dossier
without reopening the reference.

## Reference and evidence rules

- **Reference chain.** An approved fixture is the visual contract for one
  composite state. The accepted mock journey is the contract for how the parts
  work together. The real app conforms to both. The mock renders composites
  unchanged, so fixture and mock can only differ in data.
- **Completeness** of a mock journey means coverage (all intended capabilities),
  coherence (one world; a change has its consequence everywhere), interaction
  (actions advance state end to end), state coverage (after depth: initial, empty,
  loading, active, waiting, completed, failed, cancelled, restored) and quality.
- **Identity.** An accepted reference is a commit plus its scenario, capability
  profile and captures. Editing shared UI or mock behavior does not silently
  redefine an earlier approval: the journey returns to "review required".
- **Design gaps.** A composite created inside a journey follows
  [UI composite](../workflows/ui-composite.md) and stays *pending* until the
  owner accepts it in the mock. Existing approved references stay in force.
- **Truthful modes.** Real mode shows only supported capabilities; a control
  whose capability the engine lacks is absent (D-32 item 3 applies to real mode).
  Mock mode may simulate any capability of the current milestone and always shows
  a visible mock marker.
- **Evidence classes stay separate:** mock journey, real behavior, visual
  comparison, owner acceptance. Mock approval is an experience requirement, not
  evidence that a provider supports an operation. Matching screenshots or two
  modes importing the same component do not establish behavioral equivalence.

# Part 2 — Technical structure (lasting)

## Modes and boundaries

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

## Shared app and source boundary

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

## State ownership and application lifetime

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

## Mock world and scenarios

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
  event queue. Shared presentation timing reads the same clock (the direct clock
  calls in `screens/session-screen.tsx`, `session-list-mapping.ts`,
  `session-sidebar.tsx` and `interrupted-turn-notice.tsx` move behind it).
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

## Hosting and isolation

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

Proposed code placement, concept-named (adjust within repository rules):
`apps/desktop/src/app-source/` for domain interfaces and provisional types,
`apps/desktop/src/real-source/` for the engine connection and platform
operations, `apps/desktop/src/mock/` for world, scenarios, clock and the
development panel, with composition roots under `apps/desktop/src/app/`.

## Checks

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

# Part 3 — M1 delivery

## Starting point

Source and document inspection, 2026-11-14, dirty tree on `eb28811`. These are
findings for that tree, not acceptance.

| Area | State |
| --- | --- |
| Working tree | About 60 changed product and test files and most of the documentation, including this plan, are uncommitted. The first parity pass is captured but not accepted; its artifacts are git-ignored. |
| UI seam | Only `screens/engine-connection.ts` imports Tauri. `composer-`, `request-`, `setup-`, `session-list-` and `timeline-mapping` are pure mappers over generated contracts; `session-detail-state.ts` is a reusable indexed store. |
| Connected screen | `SessionScreen` (700 lines) holds the source mirror, interaction state and about ten ordering refs (selection and configuration queues, generations, in-flight selection). UI-1 has no regression; the UI-2/UI-5 send/switch races are not exercised. |
| Composites | About 134 fixture states. `AppShell` already lays out sidebar, center, right panel and status bar. Settings, Changes panel, Revert dialog, question card, queue/steer, attachments, plan card and the full status bar are fixture-only. Fixture demos use local state. |
| Engine | Packages 1a, 1b and 2 are delivered: multi-Session store, Codex resume, Projects, first-Turn approvals. No settings storage, Git/checkpoint code, queue, question Request type, provider registry or capability type. `"default"` is the single hard-coded provider instance. Groups 3–7 have no agreed specs. |
| Providers on this machine | `codex-cli 0.167.0` (the tested version) and `claude 2.1.311` are installed. No Claude protocol investigation exists. |
| Tooling | No frontend test runner. `webdriverio` with the Tauri service drives the native webview; `pnpm test:native` is the long check and cannot run concurrently. The Rust fake provider and the scripted Codex peer sit behind the engine: they keep proving the real engine and are not the mock app. |
| Research | Orca presentation is detailed for most rows. T3 Code behavior is only mentioned for most rows; see the board. |

## M1 journey coverage

Owner-approved scope, 2026-11-13. These ten journeys cover the M1 portions of all
37 inventory rows assigned by the roadmap. C3 is the conditional row described
below. Internal mechanisms such as SQLite and process ownership are represented
by their observable states in mock; they still need real implementation evidence.
Existing fixtures are reusable references, not complete connected behavior or
automatic approval of every sample capability.

| Journey | Inventory | Required experience and states | Design/behavior work still needed |
| --- | --- | --- | --- |
| J01 — Launch and providers | P1–P4, P7, P8, X19 | Automatic checks; Codex/Claude and instance selection; model catalog; checking, ready, missing installation, signed out, incompatible/untested version, failed refresh and retry. | Automatic launch flow; instance create/edit/remove; capability-specific availability. No in-app provider installation or sign-in. |
| J02 — Projects and Sessions | O2, O24, R3 Project view, X13 | Project or managed projectless launch; rename, pins, Project order, unread, delete/remove; generated title/fallback; move a projectless Session into a new or existing Project. Missing/busy folders and failed changes are visible. | Managed-workspace launch; move preview/conflicts/failure/recovery; missing Project menu states. Existing-Project adoption must not be reduced to in-place creation of a new Project. |
| J03 — Conversation and work | O1, O3, O4, O9, O18, P15 | First/follow-up messages, streaming reply/reasoning/tools/output, tasks/plans, reported token/context usage; working, finalizing, completed, failed, interrupted and unconfirmed operation outcomes. | Coherent timeline/sidebar/composer transitions, unavailable usage and checkpoint settlement. A failed tool is not automatically a failed Turn. |
| J04 — Control ongoing work | O5, O6, O8, O11 | Queue/delete queued message, capability-gated steer, Stop/stopping; model/options and permission/plan mode changes; drafting and navigation while work continues. | Queue progression/pause, captured message settings, effective mode changes and rejection/uncertainty states. Queue editing/reordering is outside M1. |
| J05 — Approvals and questions | O7 | Approve/deny/native cancellation; single/multiple choice, free text, optional questions; pending, submitting, resolved, cancelled, expired and delivery uncertain. | Preserve partially entered answers across navigation; answering changes the work and receipt coherently; provider answerability after restart. Close, deny and Stop must retain their distinct meanings. |
| J06 — History and recovery | O10, O18, S1–S4 | Latest 2–3 Turns; top-edge older loading, retry and stable reading anchor; history without a provider; continuable/read-only Sessions; renderer reload, application restart, storage failure, lost runtime and eligible continuation countdown. | Approve the simple paging cue and reconcile its draft contract; recovery without replay. Preserve the existing distinction between live partial text and completed durable content (D-37). |
| J07 — Attachments and editor links | O21, CL11, X21 | Select/drop/paste, preview, prepare/extract, remove, send and inspect saved attachments; unsupported/unreadable input; open referenced file/line or show an editor error. | Intake feedback, supported format/size boundaries and editor preference. Target formats are below; provider acceptance still requires investigation. |
| J08 — Git and changes | C1, C2 turn diff, G1, O4 | Initial baseline and Turn/aggregate workspace diffs; empty/loading/error/large/binary files; checkpoint capture failure; no Git and Initialize Git with tracking from that point. | Baseline/attribution and capture settlement; no retrospective checkpoint claim for pre-Git Turns. |
| J09 — Exact Revert, conditional | C3 | Inspect target/effects, back up affected current files, restore workspace/provider/application history consistently, then work again; backup failure, unsupported rollback and partial failure/recovery. | Resolve cost/feasibility before freezing this journey as required M1. Existing dialog copy does not specify backups or recovery. |
| J10 — Settings and shell | CL2, X15, X20 detail level, X13, P2/P4 | Detail preferences, title-model setting, editor preference, local error-log access; saving/error states; keyboard/focus, panels and narrow-window behavior. | M1-specific settings contents and missing daily-use controls; preserve approved anatomy and review new states in connected journeys. |

Every journey needs a reproducible initial world/capability profile, user actions,
expected transitions, cross-surface effects and a recovery path where relevant.
Cover meaningful failure/cancellation/unavailability cases, not a Cartesian product
of every state. Include switching away from a pending Request, switching during a
send, late output after Stop, queued work across restart and ongoing work while
settings is open. An action's acceptance remains distinct from completion.

Basic independent Sessions and existing workspace isolation remain available;
M2 orchestration is not required for navigating away from running work. M2 retains
Activity, fork/delegation, worktrees, Skills, archiving, notifications, window-close
policy and restart-persistent unsent drafts. Session-switch draft preservation is
already part of M1. M3 retains search, external import, diff comments and appearance
settings. Light/dark visual checks do not pull M3 appearance controls into M1.

## Journey board

The board is the owner's single tracking surface. Phase 0 creates it as
`docs/journeys.md` from this seed and adds the stage columns: research (breadth,
depth), mock walkable, mock accepted, mock complete, real connected, real
verified, owner accepted. A cell holds a state and its commit or evidence link;
only observed evidence fills it.

| Journey | Real package(s) | Real today | Largest design gaps | Research need (T3 / Orca) |
| --- | --- | --- | --- | --- |
| J01 | 3, SETUP-AUTO | Codex setup and manual check on one default instance; no Claude. | Signed out at launch, failed refresh/retry, instance create/edit/remove, automatic flow. | High: P2–P4, P8, X19 only mentioned; no Claude findings. Orca partial. |
| J02 | 2 (delivered), PAR-2, 7 (titles) | Projects, pins, rename, delete, same-root promotion. | Project menu, managed-workspace launch, move preview/conflicts, title states, missing/busy folder. | Medium: promotion and title model covered narrowly; merging into an existing Project is in neither reference. |
| J03 | 1a/1b (delivered), 5 (settlement), 7 (usage) | Messages, streaming, tools, outcomes. | Finalizing, unavailable usage. | Medium: execution and stream detailed; finalization, runtime management, usage only mentioned. |
| J04 | 4 | Stop only. | Paused queue, captured message settings, steer rejection/uncertainty. | High on T3 (queue, steer, stop, modes only mentioned); Orca detailed. |
| J05 | 4 (questions); approvals delivered for Codex | Codex approvals. | Partial answers across navigation; free-text and multi-select fixtures to confirm. | Low for Codex; Claude approvals and questions unread. |
| J06 | 1b (delivered), ENG-2, 4 (continuation) | Resume, restart recovery; full history load. | Top-edge paging composite, read-only Session presentation. | Medium: paging detailed; restart recovery and continuation only mentioned. |
| J07 | 7 | None. | Drop/paste/preview, unsupported input, editor error and preference. | High: T3 only mentioned; Orca file:line handling untraced. |
| J08 | 5 | None; no Git code. | Binary file, checkpoint capture failure. | Medium: capture mechanism detailed; diff queries and Git status only mentioned. |
| J09 | 6, conditional | None. | Everything past the confirm dialog. | Medium: ordering covered; failure-atomic recovery not; Orca none. |
| J10 | 7, 8 (shell) | Shell only; no settings storage. | Title model, editor preference, error log, narrow shell. | Medium: T3 settings only mentioned; Orca settings detailed. |

Research priority across journeys: Claude adapter behavior; recovery and
finalization; queue/steer/stop/mode semantics in T3 Code; attachments, editor
links and citations; Revert failure semantics and diff queries; provider
instances, status checks and model catalog.

## Phases

### Phase 0 — Safe base (R0)

1. **Checkpoint.** Commit the existing tree as it stands, documentation and
   product changes separately, without altering them. Never stash, reset or
   discard existing changes.
2. **Regression baseline.** The 2026-11-13 native run applies only if product
   source is unchanged since; otherwise rerun the affected native suites once and
   record the result as the "before" evidence for Phase 1.
3. **Minimum documentation settlement** before code: the journey board, the
   journey workflow, glossary terms, and the mode scoping lines in AGENTS,
   testing, UI parity and product (items 1–7 of
   [documentation settlement](#documentation-settlement)).
4. **Working visual baseline.** The owner has not pinned the approved fixture
   revision. Use the checkpoint commit as the working baseline, list each fixture
   as owner-reviewed or pending, and record this as a provisional choice. Edit no
   existing fixture to obtain a match. The first parity pass remains evidence
   for its recorded build; the owner approves missing or disputed designs in the
   mock journeys, and the older surface-by-surface walk-through is not a
   prerequisite.

Exit: checkpoint commits recorded; `pnpm docs:check` passes.

### Phase 1 — Structure and pilot (R1)

1. **Source boundary, behavior-preserving.** Move the engine connection and
   native operations behind the real source and platform boundary; add the
   composition root. No visible change.
2. **Controllers.** Extract selection/configuration ordering, drafts and send
   state from `SessionScreen` into shared controllers; route presentation timing
   through the injected clock.
3. **Mock runtime.** World, transitions, clock, identifiers, event queue, reset,
   scenario seeding from fixture samples, development panel, mock marker, the
   `mock.html` entry and a run script.
4. **Pilot journey** over capabilities that are already real: launch with a ready
   provider, first message, streamed reply with tool work, approval, answer,
   settlement, follow-up, switching Sessions during work and returning, Stop,
   rename and pin.
5. **Calibration.** Capture the pilot states in mock and in real (scripted peer)
   in the same webview and compare. A difference here is a source or mapping
   defect, not a design question. Add the narrow checks for reset and
   switch-during-send.

Exit: affected native suites pass as before the refactor; pilot walkable in mock;
comparison recorded; board updated. The pilot proves the method on capabilities
whose real behavior is already known before the remaining journeys depend on it.

### Phase 2 — Breadth (R2)

For each journey: write the dossier's breadth section, wire the fixture-only
surfaces into shared screens behind capability data, add world transitions and a
scenario, build missing composites as pending designs, add the walkthrough and
captures. Suggested order, by shared world dependencies: J03 and J05 (extending
the pilot), J02, J04, J06, J01, J08, J10, J07, J09.

A journey is **walkable** when:

- it is entered through product navigation, not the development panel;
- its happy path runs end to end with the cross-surface consequences;
- its waiting states (working, loading, awaiting an answer) are real transitions;
- at least one meaningful failure or unavailable state is reachable from the
  development panel;
- its design gaps are covered by pending composites built from the dossier and
  existing tokens, each listed for owner review;
- real mode is unaffected: surfaces without a real capability stay absent there.

J09 is built only to breadth (inspect, confirm, success, unsupported) while its
gate is open.

Exit: all ten journeys walkable; one scripted walkthrough run passes; captures
saved; the board and the owner review list are current; real-mode native suites
still pass.

### Phase 3 — Depth and real integration (R3–R6)

Per journey, in real-package order: depth research, failure states in mock, the
domain spec under the [spec workflow](../workflows/spec.md), contracts, engine
slice, real source mapping, affected native flows, mock/real comparison. A
journey that spans several packages stays "real connected: partial" on the board
until all of them land.

Each package carries a small mapping from the reference to what the real
implementation must establish:

| Reference need | Real implementation must establish |
| --- | --- |
| Displayed data and relationships | Authoritative source, identity, completeness and updates; no unexplained sample values. |
| User action | Owning command, validation and actual effect, connected to its pending and outcome states. |
| Loading or ongoing work | Actual lifecycle and progress, including switching away and returning. |
| Waiting for the user | Actual Request and answerability; resolving it advances the right work. |
| Failure, cancellation or unavailability | The real cause and allowed next actions, consistent across surfaces. |
| Saved or restored state | Actual persistence and recovery where the milestone promises it. |

Dependency order for real work: settings storage and the provider
registry/capability boundary first; then automatic provider checks (J01, Codex
part); queue and questions (J04, J05); paged history (J06); checkpoints and
diffs (J08); settings-dependent daily flows (J10, J07, titles); Claude Code
(J01 and every journey's provider column); managed workspaces and the move
(J02); Revert after its gate (J09).

### Phase 4 — M1 assembly and acceptance (R6–R7)

Roadmap package 8 is unchanged: both providers on a combined native flow, focused
failure and recovery evidence, physical-input observations, installable app,
independent inspection and owner acceptance. It needs the owner.

## Engine slices for unattended work

These slices need no owner choice and are delegated in parallel from the start.
They may start before
their journey's mock is accepted because they are presentation-independent; any
UI-facing contract they add stays provisional until that journey's reference is
accepted, and the board shows them as engine-verified, not connected.

| Slice | Content | Verification |
| --- | --- | --- |
| E1 — Settings storage | Store table and migration, read/write commands, generated types. Commits the mechanism, not the meaning of individual keys. | Migration and rollback tests on the real store. |
| E2 — Provider registry and capabilities | Instances keyed by id instead of the hard-coded default; a capability type on the provider descriptor. Behavior-preserving. | Existing engine and process suites with the fake provider. |
| E3 — Automatic provider checks | Startup and settings-change triggers with explanation and retry (D-39), keeping the passive-check boundary of the Codex spec. | Scripted Codex peer setup scenarios. |
| E4 — Git capture and diff library | Detection, baseline, capture, diff over temporary repositories. Not wired into Turn settlement until the spec settles baseline and pre-existing changes. | Real Git on temporary repositories. |
| E5 — Queue and question Requests | Queue with the agreed pause rules; question Request kinds and answers; extend the scripted peers. | Fake provider and scripted peer ordering and Stop races. |
| E6 — Claude protocol findings | Investigation A of the [M1 investigations](m1-investigations.md): T3 Code adapter, engine-reuse findings, official documentation and live observation of the installed CLI, then a scripted Claude peer. | Findings file marking observed versus read; no adapter claimed without evidence. |

After these, engine work follows Phase 3's dependency order. Provider facts that
documents cannot settle (wire fidelity, steer and rollback support, resuming
after a workspace move) are observed with live turns under the run assignment.
Choices that belong to the owner (the permission mode set of D-7, baseline and
pre-existing-change treatment, attachment provider mapping, the instance and
account model) get research and a recommendation and are then implemented under
the provisional-choice rule. Exact Revert is the exception: assess its cost and
feasibility, but build J09 no further than breadth until the owner settles the
C3 gate.

## Agreed M1 choices and remaining gates

The owner approved the scope proposal with the refinements below. These are future
product requirements; no existing implementation or pending fixture is thereby
declared accepted.

- New projectless Sessions start without choosing a folder, in an app-managed
  workspace specific to that Session; existing Sessions retain their workspaces.
- Provider availability checks happen automatically on startup and relevant
  settings changes, with an explanation and retry on failure. A ready provider
  does not require a separate Check Codex/Claude click.
- Design approval proceeds with the mock journeys. The implementer performs most
  investigation and verification before bringing remaining owner choices forward.
- A queue advances after normal completion. Stop, failure or application restart
  preserves accepted queued messages but pauses execution. Each queued message
  retains its chosen model/options; steer uses capabilities of the current work.
  Queue editing/reordering is outside M1. Durable queued messages are distinct
  from unsent drafts, whose restart persistence remains M2.
- Automatic continuation stays off by default, with the agreed 10-second
  countdown, Continue now and Cancel. It must not restart work deliberately
  stopped by the user. Provider eligibility and interaction with a paused queue
  still need the conversation-control specification.
- Attachment targets are text/code, common images, text-containing PDF and DOCX.
  OCR for scanned documents and spreadsheet/presentation interpretation are
  deferred. Actual formats, limits and provider input mapping need verification.
- CPU/memory reporting (X16) moves from M3 to M2. Keep awake and Sphyrna's own
  slash commands are also M2; the exact command set remains undecided. M1's
  status bar covers settings access and working-Session count.

### Projectless Session adoption

Support both a new Project and an existing Project. For an existing Project, the
owner selected merging files into its root, with a preview and explicit conflict
choices; do not overwrite conflicts silently or default to a separate subfolder.
The same Session should retain its identity/history/provider and continue in the
destination workspace. This is a workspace transition, not merely sidebar grouping.

The current implementation only promotes Sessions already using the same root.
The current continuation path also verifies the stored workspace. Before assigning
the move, establish how each provider resumes that conversation at a different
root, how stored file/checkpoint references are handled, and how file changes and
membership recover from a partial failure. Unsupported continuation must be shown
before mutating files; never silently substitute a new conversation. Detailed
conflict choices and cancellation behavior belong to the move spec/mock journey.

### One global title model

The owner's preferred outcome is one global provider-instance/model selection for
titles across all Sessions. It is compatible with keeping each Session on one
provider: title generation is a separate one-shot application operation, not a
Turn or a provider switch in the Session. It consumes the first-message title
input and updates title metadata without adopting or modifying the Session's
provider conversation. The current provider API has no dedicated title operation.

Generation must not block the first Turn. Preserve manual rename and the shortened
first-message fallback; a late generated title must not overwrite a newer manual
title. If the globally selected model is unavailable, use that text fallback,
not an unrequested different provider. A per-provider title setting was accepted
only as a contingency if a concrete implementation constraint prevents the global
selection; none was established by the bounded source investigation.

### Exact Revert cost and feasibility gate

The owner permits omitting application Revert if reliable implementation requires
disproportionate storage or effort. This qualifies the earlier unconditional C3
target; it is not yet a decision to remove C3. Checkpoints and Turn diffs remain
in M1 independently. If exact Revert is retained, keep these intended semantics:
the initial current workspace supplies the baseline; selecting a Turn reverts to
before that Turn, and that Turn and subsequent Turns leave the active conversation.
Back up the affected current file state first and provide access to it. A backup
failure changes neither files nor conversation; later partial failures need their
own truthful recovery state. Verify provider rollback support before mutation.

The initial [feasibility findings](../reference/engine-reuse-findings.md#m1-mock-planning-follow-up)
show that Git checkpoints need not duplicate the whole workspace per Turn. A
synthetic text probe grew by about 5.0 MiB before repacking and 24.6 KiB after
repacking across 20 checkpoints; unrelated binary versions grew by about their
full combined size. This does not establish application cost or safe recovery.
The larger implementation concern is coordinating workspace, provider history and
the app store through failures. Sphyrna has no checkpoint/rollback API yet.

An instruction asking the agent to undo its last work is an ordinary new Turn.
It can be used if exact Revert is deferred, but does not guarantee byte-exact file
restoration or rewind either conversation history. Do not label it successful
checkpoint Revert. Before freezing J09, bound the supported filesystem cases,
backup lifetime/access, provider rollback and recovery work, then settle whether
C3 remains in M1. No silent retention/pruning policy or live-model budget is granted.

# Part 4 — Running the work

## Delegation and write ownership

One coordinating session is the completion owner. It plans, keeps its own
attention on the mock track and on anything visual, and delegates bounded work
in parallel along these write boundaries.

| Work | Writes | Does not write |
| --- | --- | --- |
| Mock and UI | `apps/desktop/src` except generated types; `mock.html`, Vite config; mock scenarios in the native harness; design documents. | Crates, host, generated contracts. |
| Engine | `crates/`, `apps/desktop/src-tauri/`, generated contracts, engine specs and tests. | UI source. |
| Research | `docs/reference/` dossiers and findings. | Product code; the reference checkouts. |
| Completion owner | This plan, status, the journey board, backlog and commits; integrates delegated work and runs shared checks on the combined tree. | — |

Every delegate gets a self-contained brief: goal, context, write ownership,
acceptance and checks. Generated contracts have one writer; the UI consumes them
after the completion owner integrates the change. Shared harness files
(`scripts/native-*`, `tests/native/`) have one writer at a time. Separately
passing slices do not prove integration: the completion owner checks decisive
evidence and the combined tree before a commit.

## Unattended-run rules

- **Priority.** R0, R1 and R2 come first for the coordinating session and nothing
  may delay R2. Research dossiers and engine slices are delegated in parallel
  from the start, because their write paths do not overlap the mock track.
- **No waiting for the owner.** Owner review does not gate progress. After R2 the
  run continues into depth and real integration; a journey stays "mock accepted:
  pending owner" on the board, and a later owner correction reopens the affected
  stages.
- **Owner choices while the owner is away.** Do not block and do not decide for
  the owner. Take the recommended option, mark the affected work provisional, and
  add an entry under [provisional choices](#provisional-choices-awaiting-the-owner)
  with the alternatives and how to reverse it. Never write it into decisions,
  never mark a spec agreed or a fixture approved.
- **Specs.** Real integration may be implemented against a draft spec; the spec
  stays `draft` and says it is implemented provisionally.
- **Boundaries.** End every rung, journey and slice at a consistent tree with its
  checks recorded, and commit there. Never commit unfinished delegated edits.
- **Failures.** After two failed attempts at the same approach, record the
  evidence and move to the next independent item. Do not weaken a requirement or
  an assertion to pass.
- **Checks.** Select by impact. Native acceptance runs never overlap. Do not
  rerun unchanged suites.
- **Live turns.** Use them where a provider fact or a live gate needs observation,
  not as a substitute for scripted peers. Follow the live-gate recording rules in
  [testing](../testing.md): disposable folders, existing installations and
  sign-ins, actual effects recorded. A missing prerequisite stays unverified.
- **Never:** push, tag or open a PR; live turns on a model other than the two
  named below; installing or signing in to a provider; changing global or system
  configuration; packaging or signing; editing the reference checkouts; touching
  the user's real store or workspaces.

## Run assignment

Given by the owner on 2026-11-14.

| Item | Value |
| --- | --- |
| Deadline | None. The run continues until R6 or until nothing independent remains unblocked. |
| Sessions | One coordinating session as completion owner, delegating in parallel to subagents; independent review subagents are permitted for design review and at the end of a work package. |
| Target and first outcome | Target: M1, which unattended means R6. First outcome the owner wants to see: R2, the walkable mock. |
| Research | Repository documents, pinned references and web research. |
| Commits | Local commits at clean boundaries, with the `engine:`, `ui:` or `docs:` prefix. No push, tag or PR. |
| Live model turns | Unlimited, on Claude Haiku 5.5 or GPT-6 Luna at medium effort only. |
| Visual work | The coordinating session reviews visuals itself, with computer use where needed, and keeps to the existing style and tokens. |
| Initiative | The owner authorizes initiative within this plan; owner choices follow the provisional-choice rule. |
| New dependencies | Not specified by the owner. Small standard development dependencies are permitted; a dependency with material weight or licensing is added only as a provisional choice recording its license, size and alternatives. |

## Standing report

There is no morning cutoff, so the state must be readable at any moment. At
every rung, journey and slice boundary the completion owner keeps current, in
status and on the board:

- the rung reached, each journey's board state, and the commits;
- how to open the mock app and where the captures are;
- the owner review list: each journey to walk, each pending composite, each
  provisional choice, most consequential first;
- checks run with results, failures kept, and what is unverified;
- what is in progress and anything that blocked.

## Documentation settlement

These make the mock layer a permanent part of how the project works. Items 1–7
are Phase 0; the rest land by the end of Phase 1. Afterwards Parts 1 and 2 of
this plan are replaced by links.

| # | Document | Change |
| --- | --- | --- |
| 1 | `docs/journeys.md` (new), map | The journey board; the map names it as the owner of journey state. |
| 2 | `docs/workflows/journey.md` (new), workflow index | The journey loop, research protocol and reference/evidence rules from Part 1. |
| 3 | [Glossary](../glossary.md) | Journey, mock mode, real mode, source, mock world, scenario, capability profile, dossier, accepted reference. |
| 4 | [AGENTS](../../AGENTS.md) | One core-rule line on modes and a routing row for journey work. |
| 5 | [Testing](../testing.md) | Mock journey evidence as its own class; the rule against replacing the engine applies to real-mode acceptance. |
| 6 | [UI parity](../workflows/ui-parity.md), [UI composite](../workflows/ui-composite.md) | Reference chain, mock/real comparison, pending gap designs, real-mode scope of absent controls. |
| 7 | [Product](../product.md) | Principle 3 applies to the product; the mock world is a development environment. |
| 8 | [Architecture](../architecture.md) | Desktop application layers, sources, mode isolation, entries and clock from Part 2. |
| 9 | [Roadmap](../roadmap.md) | Journey stages replace U1–U3; the journey/package mapping; research at the start of every milestone. |
| 10 | [Status](../status.md), [backlog](../backlog.md), [checkpoint](../design/ui-implementation-checkpoint.md) | One queue: UI-PARITY, ENG-2, PAR-2 and SETUP-AUTO point to their journeys; the checkpoint keeps parity evidence only. |
| 11 | Map development commands | The mock run and mock check commands. |
| 12 | Product, [inventory](../reference/t3code-inventory.md), owning specs | Reconcile the agreed M1 choices (D-39) as each journey's spec is written. |

## Provisional choices awaiting the owner

None yet. Each entry: identifier, the choice taken, the alternatives, affected
journeys and code, and how to reverse it.

## Implementation review

- **State:** not applicable; no implementation.
- **Last review:** none for implementation. The plan itself was reviewed on
  2026-11-14 (D-40); that is a plan review, not an implementation review.
- **Open findings:** not assessed.

## Next step

Start at Phase 0 and follow the outcome ladder. This section then tracks the
current rung and the next boundary.
