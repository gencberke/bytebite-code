# Mock-first M1 run — historical record

> The owner superseded the development method and assignment on 2026-11-14 (D-42). The current recovery plan is [Architecture recovery](architecture-recovery-2026-11-15.md); current M1 scope and evidence remain in the roadmap and journey board. This body retains its original context, links, permissions and statuses as historical evidence only; it grants no authority to resume, commit or run providers.

---

# Mock-first app

Status: active. The method, technical structure and M1 journey scope are
owner-agreed (2026-11-13 and 2026-11-14, D-39/D-40), amended by D-41. The owner assigned this
plan on 2026-11-14 as an unattended run with no deadline; the
[run assignment](#run-assignment) states its authority and limits. Session-to-Project
move and exact Revert are deferred beyond M1; C3 is closed by deferral.

Run execution **paused at the owner's request on 2026-11-14**. No further
implementation, delegated work or acceptance run is active. Resume only after
an explicit owner request. The [current pause handoff](../journeys.md#owner-requested-pause-after-mounted-consumer-checks)
records checkpoints, preserved work and remaining integration.

This plan does two jobs: it moves Sphyrna to mock-first development, and it
carries M1 to delivery inside that structure. Parts 1 and 2 are the lasting
method and technical structure; the method moves in Phase 0 and the technical
structure by the end of Phase 1 ([documentation settlement](#documentation-settlement)). Parts 3 and 4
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

Follow-up, 2026-11-14: the owner does not expect hundreds of pages inside one
chat message; they would provide that input as an `.md` file and expect the same
for extraordinary agent output. Do not build a special giant-Markdown renderer
for M1. Preserve normal message presentation and focus on bounded long-history
reads, retention and CPU cost. This does not authorize silent truncation, a
blanket plain-text fallback, or dropping large Turn/work-output/diff obligations.
Later owner direction, 2026-11-14 (D-41): exclude Session-to-Project move and
exact Revert from M1 and retain both in the backlog. C3 is closed by deferral,
not waiting for an owner decision. Preserve their completed mock/research; do not
extend them into real integration during this run. Managed projectless launch,
ordinary Project/Session organization, C1 checkpoints and C2 diffs remain M1.

## Goal and user outcome

- The owner can experience and judge the current milestone's complete product in
  a working mock app, without a provider, model calls or an installed Codex.
- Design and interaction are judged together in the running app. Related screens
  reflect the same state as the user moves between them.
- The real mode gains working capabilities package by package through the same
  screens and composites. Existing real capabilities are preserved.
- The owner follows progress on one [journey board](../journeys.md), not by
  reading code, plans or chat history.
- Mock experience, real behavior, visual parity and owner acceptance remain
  distinct evidence; passing one does not establish the others.

## Outcome ladder

Work always advances the lowest unfinished rung first. Each rung ends at a
committed, consistent tree, so the run can stop after any rung.

| Rung | Outcome                                                                                                                                     | Evidence                                                                                               | Who can close it                               |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ | ---------------------------------------------- |
| R0   | Safe base: current tree checkpointed; minimum documentation settlement; working visual baseline identified.                                 | Commit identities; `pnpm docs:check`.                                                                  | Agent                                          |
| R1   | Structure and pilot: real connection behind the source boundary with unchanged behavior; mock runtime; one pilot journey in both modes.     | Affected native suites pass before and after; pilot mock/real captures compared.                       | Agent                                          |
| R2   | **Walkable M1 mock:** all ten journeys can be walked in the mock app (breadth pass). This is the first outcome the owner wants to see.      | Scripted walkthrough run, captures, board updated, owner review list.                                  | Agent builds; owner judges                     |
| R3   | Research dossiers for all ten journeys; depth sections for every journey that has engine work.                                              | Dossier files with observed/read/inferred marks.                                                       | Agent                                          |
| R4   | Engine foundations (see [engine slices](#engine-slices-for-unattended-work)).                                                               | `pnpm test:engine`, contracts check, focused real-store/process tests.                                 | Agent                                          |
| R5   | Depth and real integration, journey by journey: failure states in mock, spec, contracts, engine, real source, native verification.          | Affected native flows; mock/real comparison per journey.                                               | Agent; specs stay draft until the owner agrees |
| R6   | M1 candidate: every in-scope journey real-verified with scripted peers and the live gates on installed Codex and Claude; provisional choices listed. | Combined native run; live-gate records; board complete to "real verified".                             | Agent                                          |
| R7   | M1 delivered.                                                                                                                               | Owner acceptance of journeys and visuals; installable app; independent inspection (roadmap package 8). | Owner only                                     |

R2/R3 retain the original ten-journey evidence. Under D-41, R5/R6/R7 exclude
J09 and the Session-to-Project move portion of J02; no replacement journey is
required. Existing code and fixture evidence remain preserved.

R7 cannot be reached without the owner: it needs owner acceptance and the
packaging choice. The run continues to R6 and reports the rung honestly.

# Part 1 — Method (lasting)

The permanent [journey workflow](../workflows/journey.md) owns the journey loop,
research protocol and reference/evidence rules (settled in R0).

# Part 2 — Technical structure (lasting)

The permanent [desktop application architecture](../architecture.md#desktop-application-modes)
owns modes, sources, state ownership, runtime isolation and checks (settled in R1).

# Part 3 — M1 delivery

## Starting point

Source and document inspection, 2026-11-14, dirty tree on `eb28811`. These are
findings for that tree, not acceptance.

| Area                      | State                                                                                                                                                                                                                                                                                                          |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Working tree              | About 60 changed product and test files and most of the documentation, including this plan, are uncommitted. The first parity pass is captured but not accepted; its artifacts are git-ignored.                                                                                                                |
| UI seam                   | Only `screens/engine-connection.ts` imports Tauri. `composer-`, `request-`, `setup-`, `session-list-` and `timeline-mapping` are pure mappers over generated contracts; `session-detail-state.ts` is a reusable indexed store.                                                                                 |
| Connected screen          | `SessionScreen` (700 lines) holds the source mirror, interaction state and about ten ordering refs (selection and configuration queues, generations, in-flight selection). UI-1 has no regression; the UI-2/UI-5 send/switch races are not exercised.                                                          |
| Composites                | About 134 fixture states. `AppShell` already lays out sidebar, center, right panel and status bar. Settings, Changes panel, Revert dialog, question card, queue/steer, attachments, plan card and the full status bar are fixture-only. Fixture demos use local state.                                         |
| Engine                    | Packages 1a, 1b and 2 are delivered: multi-Session store, Codex resume, Projects, first-Turn approvals. No settings storage, Git/checkpoint code, queue, question Request type, provider registry or capability type. `"default"` is the single hard-coded provider instance. Groups 3–7 have no agreed specs. |
| Providers on this machine | `codex-cli 0.167.0` (the tested version) and `claude 2.1.311` are installed. No Claude protocol investigation exists.                                                                                                                                                                                          |
| Tooling                   | No frontend test runner. `webdriverio` with the Tauri service drives the native webview; `pnpm test:native` is the long check and cannot run concurrently. The Rust fake provider and the scripted Codex peer sit behind the engine: they keep proving the real engine and are not the mock app.               |
| Research                  | Orca presentation is detailed for most rows. T3 Code behavior is only mentioned for most rows; see the board.                                                                                                                                                                                                  |

## M1 journey coverage

Original owner-approved scope, 2026-11-13: ten journeys covered 37 inventory
rows. The current M1 scope below applies D-41: J09/C3 and Session-to-Project
move are deferred, while their completed breadth evidence remains historical. Internal mechanisms such as SQLite and process ownership are represented
by their observable states in mock; they still need real implementation evidence.
Existing fixtures are reusable references, not complete connected behavior or
automatic approval of every sample capability.

| Journey                            | Inventory                              | Required experience and states                                                                                                                                                                                                                  | Design/behavior work still needed                                                                                                                                                                        |
| ---------------------------------- | -------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| J01 — Launch and providers         | P1–P4, P7, P8, X19                     | Automatic checks; Codex/Claude and instance selection; model catalog; checking, ready, missing installation, signed out, incompatible/untested version, failed refresh and retry.                                                               | Automatic launch flow; instance create/edit/remove; capability-specific availability. No in-app provider installation or sign-in.                                                                        |
| J02 — Projects and Sessions        | O2, O24, R3 Project view, X13          | Project or managed projectless launch; rename, pins, Project order, unread, delete/remove; generated title/fallback. Session-to-Project move is deferred (D-41). Missing/busy folders and failed changes are visible.            | Managed-workspace launch and missing Project menu states. Move/adoption preview, conflicts and recovery are retained for later work, not M1 gates.                     |
| J03 — Conversation and work        | O1, O3, O4, O9, O18, P15               | First/follow-up messages, streaming reply/reasoning/tools/output, tasks/plans, reported token/context usage; working, finalizing, completed, failed, interrupted and unconfirmed operation outcomes.                                            | Coherent timeline/sidebar/composer transitions, unavailable usage and checkpoint settlement. A failed tool is not automatically a failed Turn.                                                           |
| J04 — Control ongoing work         | O5, O6, O8, O11                        | Queue/delete queued message, capability-gated steer, Stop/stopping; model/options and permission/plan mode changes; drafting and navigation while work continues.                                                                               | Queue progression/pause, captured message settings, effective mode changes and rejection/uncertainty states. Queue editing/reordering is outside M1.                                                     |
| J05 — Approvals and questions      | O7                                     | Approve/deny/native cancellation; single/multiple choice, free text, optional questions; pending, submitting, resolved, cancelled, expired and delivery uncertain.                                                                              | Preserve partially entered answers across navigation; answering changes the work and receipt coherently; provider answerability after restart. Close, deny and Stop must retain their distinct meanings. |
| J06 — History and recovery         | O10, O18, S1–S4                        | Latest 2–3 Turns; top-edge older loading, retry and stable reading anchor; history without a provider; continuable/read-only Sessions; renderer reload, application restart, storage failure, lost runtime and eligible continuation countdown. | Approve the simple paging cue and reconcile its draft contract; recovery without replay. Preserve the existing distinction between live partial text and completed durable content (D-37).               |
| J07 — Attachments and editor links | O21, CL11, X21                         | Select/drop/paste, preview, prepare/extract, remove, send and inspect saved attachments; unsupported/unreadable input; open referenced file/line or show an editor error.                                                                       | Intake feedback, supported format/size boundaries and editor preference. Target formats are below; provider acceptance still requires investigation.                                                     |
| J08 — Git and changes              | C1, C2 turn diff, G1, O4               | Initial baseline and Turn/aggregate workspace diffs; empty/loading/error/large/binary files; checkpoint capture failure; no Git and Initialize Git with tracking from that point.                                                               | Baseline/attribution and capture settlement; no retrospective checkpoint claim for pre-Git Turns.                                                                                                        |
| J09 — Exact Revert, deferred | C3, beyond M1 | Completed breadth mock and research retained; no real integration required in this run (D-41). | Backlog U-16 retains backup-first restore, provider rollback and partial-failure recovery for later reassignment. |
| J10 — Settings and shell           | CL2, X15, X20 detail level, X13, P2/P4 | Detail preferences, title-model setting, editor preference, local error-log access; saving/error states; keyboard/focus, panels and narrow-window behavior.                                                                                     | M1-specific settings contents and missing daily-use controls; preserve approved anatomy and review new states in connected journeys.                                                                     |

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

| Journey | Real package(s)                              | Real today                                                       | Largest design gaps                                                                                | Research need (T3 / Orca)                                                                                     |
| ------- | -------------------------------------------- | ---------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| J01     | 3, SETUP-AUTO                                | Codex setup and manual check on one default instance; no Claude. | Signed out at launch, failed refresh/retry, instance create/edit/remove, automatic flow.           | High: P2–P4, P8, X19 only mentioned; no Claude findings. Orca partial.                                        |
| J02     | 2 (delivered), PAR-2, 7 (titles)             | Projects, pins, rename, delete, same-root promotion.             | Project menu, managed-workspace launch, title states, missing/busy folder. Move preview/conflicts deferred. | Medium: promotion and title model covered narrowly; merging into an existing Project is in neither reference. |
| J03     | 1a/1b (delivered), 5 (settlement), 7 (usage) | Messages, streaming, tools, outcomes.                            | Finalizing, unavailable usage.                                                                     | Medium: execution and stream detailed; finalization, runtime management, usage only mentioned.                |
| J04     | 4                                            | Stop only.                                                       | Paused queue, captured message settings, steer rejection/uncertainty.                              | High on T3 (queue, steer, stop, modes only mentioned); Orca detailed.                                         |
| J05     | 4 (questions); approvals delivered for Codex | Codex approvals.                                                 | Partial answers across navigation; free-text and multi-select fixtures to confirm.                 | Low for Codex; Claude approvals and questions unread.                                                         |
| J06     | 1b (delivered), ENG-2, 4 (continuation)      | Resume, restart recovery; full history load.                     | Top-edge paging composite, read-only Session presentation.                                         | Medium: paging detailed; restart recovery and continuation only mentioned.                                    |
| J07     | 7                                            | None.                                                            | Drop/paste/preview, unsupported input, editor error and preference.                                | High: T3 only mentioned; Orca file:line handling untraced.                                                    |
| J08     | 5                                            | None; no Git code.                                               | Binary file, checkpoint capture failure.                                                           | Medium: capture mechanism detailed; diff queries and Git status only mentioned.                               |
| J09     | 6, deferred beyond M1                               | None.                                                            | Everything past the confirm dialog.                                                                | Medium: ordering covered; failure-atomic recovery not; Orca none.                                             |
| J10     | 7, 8 (shell)                                 | Shell only; no settings storage.                                 | Title model, editor preference, error log, narrow shell.                                           | Medium: T3 settings only mentioned; Orca settings detailed.                                                   |

Research priority across journeys: Claude adapter behavior; recovery and
finalization; queue/steer/stop/mode semantics in T3 Code; attachments, editor
links and citations; diff queries; provider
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

J09 was built only to breadth (inspect, confirm, success, unsupported). D-41
retains that evidence and defers further work beyond M1.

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

| Reference need                          | Real implementation must establish                                                         |
| --------------------------------------- | ------------------------------------------------------------------------------------------ |
| Displayed data and relationships        | Authoritative source, identity, completeness and updates; no unexplained sample values.    |
| User action                             | Owning command, validation and actual effect, connected to its pending and outcome states. |
| Loading or ongoing work                 | Actual lifecycle and progress, including switching away and returning.                     |
| Waiting for the user                    | Actual Request and answerability; resolving it advances the right work.                    |
| Failure, cancellation or unavailability | The real cause and allowed next actions, consistent across surfaces.                       |
| Saved or restored state                 | Actual persistence and recovery where the milestone promises it.                           |

Dependency order for real work: settings storage and the provider
registry/capability boundary first; then automatic provider checks (J01, Codex
part); queue and questions (J04, J05); paged history (J06); checkpoints and
diffs (J08); settings-dependent daily flows (J10, J07, titles); Claude Code
(J01 and each in-scope journey's provider column); managed workspaces (J02).
Session-to-Project move and exact Revert (J09) are deferred beyond M1 (D-41).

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

| Slice                                   | Content                                                                                                                                                                                                  | Verification                                                                     |
| --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| E1 — Settings storage                   | Store table and migration, read/write commands, generated types. Commits the mechanism, not the meaning of individual keys.                                                                              | Migration and rollback tests on the real store.                                  |
| E2 — Provider registry and capabilities | Instances keyed by id instead of the hard-coded default; a capability type on the provider descriptor. Behavior-preserving.                                                                              | Existing engine and process suites with the fake provider.                       |
| E3 — Automatic provider checks          | Startup and settings-change triggers with explanation and retry (D-39), keeping the passive-check boundary of the Codex spec.                                                                            | Scripted Codex peer setup scenarios.                                             |
| E4 — Git capture and diff library       | Detection, baseline, capture, diff over temporary repositories. Not wired into Turn settlement until the spec settles baseline and pre-existing changes.                                                 | Real Git on temporary repositories.                                              |
| E5 — Queue and question Requests        | Queue with the agreed pause rules; question Request kinds and answers; extend the scripted peers.                                                                                                        | Fake provider and scripted peer ordering and Stop races.                         |
| E6 — Claude protocol findings           | Investigation A of the [M1 investigations](m1-investigations.md): T3 Code adapter, engine-reuse findings, official documentation and live observation of the installed CLI, then a scripted Claude peer. | Findings file marking observed versus read; no adapter claimed without evidence. |

After these, engine work follows Phase 3's dependency order. Provider facts that
documents cannot settle (wire fidelity and steer support) are observed with live
turns under the run assignment. Rollback and workspace-relocation probes are
deferred with their features under D-41.
Choices that belong to the owner (the permission mode set of D-7, baseline and
pre-existing-change treatment, attachment provider mapping, the instance and
account model) get research and a recommendation and are then implemented under
the provisional-choice rule. Exact Revert and Session-to-Project move are
explicit owner deferrals, not provisional choices or open gates.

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

**Deferred beyond M1 by D-41, 2026-11-14.** The following retains the intended
future behavior and research needs, not an assignment for this run. Existing
same-root promotion remains implemented; no new promotion gate is required for
M1. Managed projectless launch remains required independently.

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

**Closed by owner deferral beyond M1 (D-41), 2026-11-14.** The bounded assessment
identified coordinating workspace, provider history and app-store recovery as the
larger effort; storage probes alone did not establish safe application recovery.
The owner prioritizes daily-use delivery over this infrequently used feature.
Backlog U-16 retains the evidence below for a later assignment. Checkpoints and
Turn diffs remain M1 independently. Future exact Revert retains these semantics:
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
checkpoint Revert. A future reassignment must bound supported filesystem cases,
backup lifetime/access, provider rollback and recovery work. No further J09 work
is required for M1; no silent retention/pruning policy is granted.

# Part 4 — Running the work

## Delegation and write ownership

One coordinating session is the completion owner. It plans, keeps its own
attention on the mock track and on anything visual, and delegates bounded work
in parallel along these write boundaries.

| Work             | Writes                                                                                                                            | Does not write                         |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| Mock and UI      | `apps/desktop/src` except generated types; `mock.html`, Vite config; mock scenarios in the native harness; design documents.      | Crates, host, generated contracts.     |
| Engine           | `crates/`, `apps/desktop/src-tauri/`, generated contracts, engine specs and tests.                                                | UI source.                             |
| Research         | `docs/reference/` dossiers and findings.                                                                                          | Product code; the reference checkouts. |
| Completion owner | This plan, status, the journey board, backlog and commits; integrates delegated work and runs shared checks on the combined tree. | —                                      |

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

| Item                     | Value                                                                                                                                                                                                                 |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Deadline                 | None. The run continues until R6 or until nothing independent remains unblocked.                                                                                                                                      |
| Sessions                 | One coordinating session as completion owner, delegating in parallel to native subagents; independent review subagents are permitted for design review and at the end of a work package. Owner correction: do not use HB.                                     |
| Target and first outcome | Target: M1, which unattended means R6. First outcome the owner wants to see: R2, the walkable mock.                                                                                                                   |
| Research                 | Repository documents, pinned references and web research.                                                                                                                                                             |
| Commits                  | Local commits at clean boundaries, with the `engine:`, `ui:` or `docs:` prefix. No push, tag or PR.                                                                                                                   |
| Live model turns         | Unlimited, on Claude Haiku 5.5 or GPT-6 Luna at medium effort only.                                                                                                                                                   |
| Visual work              | The coordinating session reviews visuals itself, with computer use where needed, and keeps to the existing style and tokens.                                                                                          |
| Initiative               | The owner authorizes initiative within this plan; owner choices follow the provisional-choice rule.                                                                                                                   |
| New dependencies         | Not specified by the owner. Small standard development dependencies are permitted; a dependency with material weight or licensing is added only as a provisional choice recording its license, size and alternatives. |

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

| #   | Document                                                                                                  | Change                                                                                                                |
| --- | --------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| 1   | `docs/journeys.md` (new), map                                                                             | The journey board; the map names it as the owner of journey state.                                                    |
| 2   | `docs/workflows/journey.md` (new), workflow index                                                         | The journey loop, research protocol and reference/evidence rules from Part 1.                                         |
| 3   | [Glossary](../glossary.md)                                                                                | Journey, mock mode, real mode, source, mock world, scenario, capability profile, dossier, accepted reference.         |
| 4   | [AGENTS](../../AGENTS.md)                                                                                 | One core-rule line on modes and a routing row for journey work.                                                       |
| 5   | [Testing](../testing.md)                                                                                  | Mock journey evidence as its own class; the rule against replacing the engine applies to real-mode acceptance.        |
| 6   | [UI parity](../workflows/ui-parity.md), [UI composite](../workflows/ui-composite.md)                      | Reference chain, mock/real comparison, pending gap designs, real-mode scope of absent controls.                       |
| 7   | [Product](../product.md)                                                                                  | Principle 3 applies to the product; the mock world is a development environment.                                      |
| 8   | [Architecture](../architecture.md)                                                                        | Desktop application layers, sources, mode isolation, entries and clock from Part 2.                                   |
| 9   | [Roadmap](../roadmap.md)                                                                                  | Journey stages replace U1–U3; the journey/package mapping; research at the start of every milestone.                  |
| 10  | [Status](../status.md), [backlog](../backlog.md), [checkpoint](../design/ui-implementation-checkpoint.md) | One queue: UI-PARITY, ENG-2, PAR-2 and SETUP-AUTO point to their journeys; the checkpoint keeps parity evidence only. |
| 11  | Map development commands                                                                                  | The mock run and mock check commands.                                                                                 |
| 12  | Product, [inventory](../reference/t3code-inventory.md), owning specs                                      | Reconcile the agreed M1 choices (D-39) as each journey's spec is written.                                             |

## Provisional choices awaiting the owner

D-41 defers PC-03/PC-04 with Session-to-Project move. They remain below as
historical mock choices, not pending M1 owner decisions. Other choices remain open.

| ID    | Provisional choice                                                                                          | Alternatives and reason                                                                                                                                                                                 | Affected work / reversal                                                                                                                                                                                                             |
| ----- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| PC-01 | Use product checkpoint `0b2c1e7` as the working visual baseline. Fixture revision approval remains pending. | Wait for an owner-pinned revision, or use the historically suggested `7665f69`; neither has a confirmed approval identity. The checkpoint preserves the exact existing state without delaying the mock. | All journeys. [Fixture register](../design/mock-first-baseline.md). On owner selection, compare the affected states against that revision, list differences and reopen review; never rewrite the approved reference to make a match. |

| PC-02 | A cancellable mock question closes its Request and lets the simulated Turn finalize; Stop interrupts the Turn separately. | Some providers may require cancellation to terminate work or may offer no cancellation. Capability and adapter evidence must decide actual availability. | J05 breadth only. Replace the source cancellation mapping and replay the journey after provider evidence; keep the existing QuestionCard and do not imply that cancelling granted an approval. |

| PC-03 | Move conflicts offer Keep project file or Use session file, with no default. Cancel leaves the workspace alone. | Keep both with a new name or show an editable merge; these need more design and provider/file semantics. The current pair makes the agreed explicit root-merge choice walkable. | J02 mock only. Replace conflict view/options and source resolution mapping, replay move captures; real spec remains draft/unimplemented. |
| PC-04 | Refuse moving a projectless Session whose source root is still used by another Session. | Copy into the destination while retaining the shared source, or explicitly migrate all affected Sessions. Moving the shared source for one Session would strand its siblings. | J02 mock only. Resolve ownership in the real move spec; replace the refusal with an owner-selected verified policy and reopen the shared-root tests. |

| PC-05 | Mock permission choices are Read only / Workspace write / Full access; Plan is separate. Changes affect future Turns and each queued message captures its choices. Active work keeps its effective policy. | Immediate native mode updates may be possible per provider; Orca's fixture labels are not proof of identical enforcement. The mock avoids implying an active policy changed before confirmation. | J04 breadth only. Replace capability/mode mapping and timing after owner/provider evidence, replay queue/steer/mode captures and tests. No real settings/spec approval. |

| PC-06 | Provider instances have a name, driver, command and configuration directory. Once a Session references an instance, only its name can change; changing execution identity requires a new instance. Removing it preserves history and blocks continuation. | Permit edits after verifying identity/account equivalence, or add an explicit migration flow. Stable identity avoids silently redirecting saved conversations. | J01 mock only. Replace edit/removal rules and the pending form after account/resume evidence and owner choice; replay Session-binding tests. No real credential or command parsing contract is approved. |
| PC-07 | Simulated Claude untested versions use explicit acknowledgement for this app run, like the current Codex flow. Restart clears it. | Block every untested Claude version until verified. The mock exposes the existing warning interaction without claiming compatibility. | J01 breadth only. Replace the Claude policy/capability mapping and rerun warning/restart captures; the real adapter needs protocol evidence. |
| PC-08 | Failed refresh retains a labelled last-known model catalog; new Sessions require a successful check, while saved Sessions keep separately revalidated continuation. | Clear the catalog entirely. Keeping it preserves selection context while the state explicitly denies current availability. | J01 mock and provisional default-Codex integration. The real cache lasts only for this app run and never admits work. Clear cached models and update the pending settings mapping/captures if the owner prefers it; do not silently select another model or instance. |
| PC-09 | Keep running when the window closes defaults to off. Closing under that committed setting stops current work, pauses queued work and cancels automatic recovery; explicit Quit ends the mock world. | Default on, or prompt when closing with active work. D-11 leaves the default and detailed lifecycle open. Off gives the owner an explicit choice before background work is simulated. | J10 mock only; change the default/close mapping and replay both window-close journeys. Native application lifecycle requires a draft spec and real process verification. A save pending at close cannot silently restart stopped work. |
| PC-10 | General and Session view edits autosave after a short delay; only saved values affect behavior, while failed edits remain retryable. | An explicit Save/Cancel form. Autosave fits the existing settings controls, with visible saving/error feedback and the prior value retained on failure. | J10 mock only; replace the pending save presentation/source scheduling and replay failure/restart flows. Provider instance editors retain their explicit Save action. |
| PC-11 | Editor choices are System, VS Code and Cursor, with System as the provisional default. | A detected-only catalog or user-specified editor command. No installation/detection support is established by these mock choices. | J10/J07 mock only; replace the catalog and preference mapping after actual platform evidence, without silently changing a saved unavailable choice. |
| PC-12 | Open local error log shows a read-only in-app viewer with loading/error/retry. | Reveal the log in the file manager or open it in an external editor. An inline viewer makes access and failure inspectable without depending on external app behavior. | J10 mock only; replace the diagnostics action/composite with the selected native path and replay access/failure/focus checks. No actual application log is read in mock. |

| PC-13 | Any preparing or failed attachment blocks sending until it is ready or removed. | Skip failed items after confirmation, or send only prepared items. Blocking preserves the explicit selected set and makes retry/removal visible. | J07 mock only; replace admission/feedback rules after provider evidence and owner choice, then replay partial preparation and refused-send checks. Queue/steer attachments remain an explicit depth gap, not an approved exclusion. |

| PC-14 | Treat Codex's outcome-less question closure as insufficient to confirm our answer. Keep the accepted answer inspectable and delivery-uncertain after terminal settlement, even when the Turn completed. | Resolve on closure plus normal terminal, or prioritize native reads before answer controls. Neither establishes that the closure acknowledged this answer; it can predate the local write. The conservative choice preserves the existing confirmation requirement. | J05 provisional blocking subset. If verified provider evidence adds answer-specific acknowledgement, map that evidence to resolution, update adapter/native checks and replay receipt captures; never infer confirmation from timing alone. |


## Implementation review

- **State:** R1, all ten breadth journeys, R4 engine integration and R5 J01/queue/question slices reviewed; no open P1/P2 findings on those delivered slices.
  Isolated J06 stage A is checkpointed at `d7caedb`; R5-J06-R1/R2 are independently
  closed with red/green evidence for canonical header identities and truthful
  skipped-answer receipts. Eighteen focused history checks include genuine v6
  migration/rollback. This is not a production cutover or complete paging proof.
  Stage B1 has a source correction for coordinator finding R5-J06-R3: validate
  existing-v8 recovery candidates before mutation. Red/green evidence is retained;
  native Sol xhigh independently closed those reported cases. It found
  R5-J06-R4 in pending Request content/projection comparison; that correction is
  now independently closed with nine red/green cases. Page/text/control and
  accounting/read-adapter preparation have no open review finding. B2 is in
  progress; B2 R5-J06-R7 is independently closed after transactional projection.
  Staged engine coverage is complete using hash-verified earlier passes plus
  corrected remaining probes. Shared-controller R8–R11 are source-fixed and
  behavior-checked and independently closed at the headless boundary. Shared screens now compile and have a first browser mock walkthrough; ordinary-text R12 is independently closed. Screen corrections R13–R17 are independently closed at the source and controlled browser boundary; native/clipboard/parity obligations remain open. The board owns exact boundaries and retained failures.
  No production paging completion is claimed.
  R4-INT1–INT5 closed with combined engine and affected native evidence on the board.
  Independent Sol xhigh `provider_state_closure` closed R5-J01-R1/R2 on the
  default-Codex slice; selected native provider/T1/T4/T7/C1 and mock checks pass.
  Independent Sol xhigh `queue_integration_review` found no code defect or unlisted
  visual difference in the durable queue slice; its FIFO/recovery, mock and
  adjacent native checks pass. The board retains failed attempts and build identity.
  Visual comparison is partial with explicit gaps; full J01/J04 remain incomplete.
  J02 native inputs are scripted; physical pointer/select remains unverified.
  The board owns current checks; the R1 record below is historical.
- **Current J05 review:** R5-J05-R1 found answer confirmation inferred from an
  outcome-less native closure. Fixed with red/green process evidence and independently closed on the assembled
  source and native question checks; no new code or unlisted visual finding.
  PC-14 preserves uncertain delivery rather than inventing confirmation.
- **Code review:** Sol xhigh found R1-CR1 (follow-up option inheritance) and
  R1-CR2 (same-workspace admission). Both fixed and independently closed; the
  added behavior check fails when either fix is removed in memory.
- **Checks:** five controller/world checks, existing indexed-detail check,
  native mock pilot, real main/approval parity and actual-picker PJ1 pass.
  Real aggregate matches the before baseline with physical PJ2/PJ5/PJ6 gaps.
  UI types/build, lint, touched formatting, docs and whitespace pass; unchanged
  fixture-gallery formatting still prevents repository format:check passing.
- **Visual record:** [calibration](../design/mock-first-calibration.md).
  No owner acceptance or fixture approval is claimed.
- **R0 review:** independent document continuation review passed at `bc31d07`;
  the board-link correction was applied.

## Next step

**Paused by the owner. No current dispatch.** On explicit resume, apply D-41:
Session-to-Project move and exact Revert remain outside M1. Inspect engine
checkpoint `a1c1e08` and UI checkpoint `7f04f26` before continuing J06. Do not
activate the post-M1 architecture work. The next R5 work remains the bounded
large-output/diff consumer and remaining viewport/anchor evidence. Controller R8–R11 and ordinary-text transport R12 are independently closed. Shared screens compile and have a first browser mock walkthrough. R13–R17 now have independent source and controlled-browser closure. Continue bounded large-output/diff, nested resync anchors and near-budget viewport evidence, then combined engine/native verification. Current app types, targeted lint/build and 55 selected data/controller checks pass; exact clipboard contents and native parity remain unverified. The owner-requested [architecture transition](post-m1-architecture-transition.md) is planning-only and queued after M1 delivery; it does not gate this work. B2 R7 and isolated process verification are complete; keep
ordinary Markdown and evaluate volatile unsaved retention separately from saved
history bounds. Stage B1 R3/R4 and UI preparation
reviews are closed at their recorded boundaries. Both isolated preparations are
checkpointed; the [current pause handoff](../journeys.md#owner-requested-pause-after-mounted-consumer-checks)
retains their refs, evidence and incomplete integration obligations. Preserve the cold-start red/green
record while completing the remaining runtime work; do not commit unfinished
delegated work.
Compare alternatives with bounded measurements without weakening acceptance.
The [focused comparison](../reference/journey-j06-recovery-findings.md#focused-alternatives-after-resume--2026-11-14)
now selects existing normalized chunks as canonical Turn/Item storage at cutover,
after exact reconstruction and atomic rollback proof. No replacement Markdown
parser is selected. Stage B and the shared page/replay consumer are in progress.
Before the production cutover, review the combined runtime and consumer and run
the affected staged process/native evidence.

R0 complete at `bc31d07`; R1 at `141b480`; J03/J05 at `2d280fe`; J02 at `f98129f`;
J04 at `d4cfa61`; J06 at `283c5d0`; J01 at `5f63748`; J08 at `3c35c53`; J10 at
`86e2567`; J07 at `6101f2b`; J09 at `adc250b`. R2 is complete: the assembled mock
suite passed on `adc250b` (recorded at `1d5fbc7`). R3 depth research is integrated.
R4 foundations are committed at `bc81003`. The first R5 slice, `e02c173`, connects default
Codex automatic check state, transient cached catalog and actual capabilities to
the shared provider UI. R5-J01-R1/R2 are independently closed with selected native
verification. The [board](../journeys.md#r5-j01-automatic-provider-state) owns checks,
failed attempts, build identities and visual gaps. Full J01 remains incomplete.
Durable queue controls are committed at `b91292e` after native FIFO/recovery, mock,
adjacent checks and independent review. The conditional blocking Codex question source/UI passes selected scripted-native
and mock checks; R5-J05-R1 is independently closed and the slice is committed at
`c78501b`. Advance paged history (J06): reconcile the existing draft with schema v6,
queue/question receipts and ordinary bounded rendering; engine work proceeds in an
isolated checkout before the shared UI cutover. Mock latest-window reselection and
stale-read fencing pass application/native checks and independent Sol review.
The mock depth fix is committed at `9c89044`. Engine stage A and root text-range
preparation remain isolated and unconnected. Stage A is checkpointed separately
at `d7caedb`; R5-J06-R1/R2 and genuine v6 migration/rollback are verified and
independently closed. Continue the runtime/control/host stage and shared consumer,
including combined cache budgets and ordinary bounded rich-content rendering.
Broad question availability and installed-provider
mode fidelity remain unadvertised/unverified; continue remaining depth in dependency order. Preserve existing continuation
and history behavior. Instance
management/account identity and complete provider failure classification remain
J01 work; the immutable registry boundary already supports per-instance ownership.
Completion owner: coordinating Codex session.

All ten depth dossiers are available. Engine/store/process, standalone Git,
scripted Claude peer, affected real native checks and the final ten-mock run pass.
These do not establish actual Claude support or complete app-connected journeys.
Concrete settings, account identity, real-source mapping and provider wire fidelity
remain R5 work. The coordinator alone writes generated contracts and runs native
acceptance; each engine delegate has bounded isolated ownership. The bounded
installed Codex question/steer probe completed separately from native acceptance;
[observed subset and remaining unknowns](../reference/codex-controls-findings.md)
are recorded before adapter integration.
Specs stay draft and existing fixtures remain unchanged. D-41 defers J09 and
Session-to-Project move beyond M1; C3 no longer waits for an owner decision.
