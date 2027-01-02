# Decisions

Durable decisions and the reasoning behind them, newest last. Add an entry when a choice constrains future work; change an entry's status instead of deleting it.

Status is one of: `proposed` (recommended, owner has not confirmed), `accepted`, `superseded by D-n`.

For current policy start with [D-95](#d-95-bytebite-code-owns-product-decisions)
and [D-96](#d-96-preview-new-designs-and-reserve-review-for-owner-decisions). Older records explain the choices in force at the time.

## Find a decision by topic

The linked entries carry the decision, its status and any later corrections.

| For work on | Start with |
| --- | --- |
| Name, license and public preview | [ByteBite Code (D-84)](#d-84-bytebite-code-and-the-public-preview) |
| Engine, shell and storage | [Rust (D-1)](#d-1-the-engine-is-written-in-rust), [desktop shell (D-2)](#d-2-desktop-shell-is-tauri-2-ui-is-react-tailwind-4-and-shadcn), [engine boundary (D-3)](#d-3-the-engine-is-a-ui-independent-core-behind-a-typed-protocol), [SQLite (D-14)](#d-14-sqlite-for-local-durable-storage) |
| Sessions and recovery | [Provider identity (D-6)](#d-6-sessions-stay-with-their-provider), [completed messages (D-24)](#d-24-persist-completed-messages-with-truthful-recovery), [workspace ownership (D-30)](#d-30-one-active-turn-per-workspace-in-m1), [runtime lifetime (D-64)](#d-64-a-provider-runtime-outlives-its-turn), [paging (D-34)](#d-34-page-saved-history-and-detect-cold-corruption-on-access), [consolidation before M2 (D-62)](#d-62-daily-one-session-work-is-consolidated-before-m2) |
| Provider setup and work controls | [Claude integration (D-44)](#d-44-claude-code-integration-modes-and-sign-in), [queue (D-51)](#d-51-queued-work-pauses-on-stop-and-recovery), [provider login (D-52)](#d-52-a-provider-login-belongs-to-its-configuration-directory), [versions and updates (D-54)](#d-54-provider-versions-follow-t3-code), [OpenCode in Full access only (D-76)](#d-76-opencode-offers-only-full-access-and-stop-closes-its-process), [no Compact/Keep choice (D-78)](#d-78-no-compact-or-keep-choice-on-the-composer) |
| UI scope and appearance | [Deferred Project move and Revert (D-41)](#d-41-defer-session-to-project-move-and-exact-revert-beyond-m1), [workspace Changes (D-43)](#d-43-current-uncommitted-changes-and-a-quieter-composer), [design baseline (D-53)](#d-53-capys-frame-and-a-tone-based-design-system), [parity choices (D-55)](#d-55-design-parity-choices-from-the-first-native-comparison), [no Plan control (D-60)](#d-60-no-plan-control-the-models-own-task-list-sits-on-the-composer), [no per-word fade (D-61)](#d-61-replies-stream-without-a-per-word-fade), [file cards, one viewer and the soft edge (D-114)](#d-114-a-turn-ends-with-its-files-and-streamed-text-has-a-soft-edge), [transparency levels without Liquid Glass (D-66)](#d-66-retire-liquid-glass-and-keep-three-transparency-levels), [Codex icon family (D-67)](#d-67-codexs-icon-family-replaces-lucide), [filled state marks (D-104)](#d-104-state-marks-are-filled), [glass Session details (D-105)](#d-105-only-session-details-are-glass-over-the-scene), [model picker and effort (D-106)](#d-106-the-model-picker-keeps-two-steps-and-draws-effort-as-a-current), [open Session details (D-107)](#d-107-session-details-stay-open-beside-the-conversation), [Project rows (D-108)](#d-108-project-rows-lose-their-indent-and-folded-projects-say-what-waits), [edits in the chat and changes in Files (D-109)](#d-109-edits-fold-in-the-chat-and-files-shows-uncommitted-work), [no window capture (D-110)](#d-110-window-capture-leaves-the-scope), [Session details on the main frame (D-112)](#d-112-session-details-stand-on-the-main-frame), [ocean scene (D-68)](#d-68-the-ocean-scene-replaces-the-turn-sketch-behind-new-session), [New session scenes (D-98)](#d-98-new-session-offers-five-scenes), [app icon (D-87)](#d-87-the-high-contrast-hammerhead-icon), [message box (D-116)](#d-116-the-message-has-the-box-to-itself), [fixture history (D-75)](#d-75-fixtures-show-todays-design) |
| Implementation, checks and evidence | [Real-app-first (D-42)](#d-42-real-application-first-development-and-two-stage-recovery), [completion (D-48)](#d-48-agents-carry-work-to-the-end-the-owner-tries-the-app), [evidence (D-49)](#d-49-evidence-is-three-lines-in-the-issue), [Original T3 Code default (D-50, superseded)](#d-50-t3-code-is-the-default-for-unspecified-behavior), [hardening and mock retirement (D-56)](#d-56-hardening-round-choices-before-the-critique), [standing live runs (D-63)](#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission) |

## D-1: The engine is written in Rust

Status: accepted

The engine is mostly a state machine over streams of events from child processes, persisted to a local database. That work is I/O bound, so Rust is not chosen for speed. It is chosen because:

- The domain is enums and exhaustive matching over events and states, where the compiler gives agents fast, strict feedback.
- Several harness protocols use subprocesses and JSON streams. The inventory records available Rust libraries and unresolved protocol questions; integration work varies by provider.
- The engine is the part the owner wants to learn from.

Cost accepted: nothing from T3 Code can be reused as code, official agent SDKs (TypeScript, Python) are unavailable, and a usable daily tool arrives later than it would from forking T3 Code.

Revisit if: after the walking skeleton, driving a harness from Rust proves to need reimplementing large parts of an official SDK.

## D-2: Desktop shell is Tauri 2; UI is React, Tailwind 4 and shadcn

Status: accepted

Orca's design system is Tailwind 4 tokens plus shadcn primitives on React. Choosing the same UI stack lets us reuse its tokens and component conventions directly instead of recreating them. Tauri hosts a Rust engine in-process and keeps the UI a thin web view.

Cost accepted: a TypeScript toolchain alongside Cargo.

## D-3: The engine is a UI-independent core behind a typed protocol

Status: accepted

The engine crates do not depend on Tauri or on any UI type. The UI talks to the engine only through commands and an event subscription defined in the contracts crate; TypeScript types are generated from those Rust types, never written by hand.

This keeps the engine testable without a window, which is how agents verify engine work. It is not a step toward remote access (see [product.md](product.md), non-goals): there is no network listener, no auth, no second client.

## D-4: Specs follow triage, and work proceeds in vertical slices

Status: accepted

We do not specify T3 Code end to end. Order: capability inventory, owner triage (keep / cut / later), then a spec per kept domain, each implemented and verified before the next. The first slice is a walking skeleton that proves the whole path from a harness process to pixels.

## D-5: Design tokens are adapted from Orca; screen structure is not

Status: accepted

`apps/desktop/src/styles/main.css` and [STYLEGUIDE.md](design/STYLEGUIDE.md) are adapted from Orca at the pinned commit. Orca's information architecture (worktrees, terminals, tabs) is not adopted; Sphyrna's structure follows the session-first model.

2026-11-20: [D-53](#d-53-capys-frame-and-a-tone-based-design-system) adds Capy's frame and the tone-based system on top. Orca's primitives, density and UX rules remain; the token values are now Sphyrna's own.

## D-6: Sessions stay with their provider

Status: accepted

In the currently planned releases, a session does not switch between providers. The app supports changing the model and options such as reasoning effort within the session when its provider supports them. Cross-provider switching and its context handoff are deferred for possible future consideration. A fork starts on the same provider as its source session; an agent may delegate work to a child session and receive its result; a provider and model can be selected for that child session. An agent can also create an independent new session from its own session, exchange messages with it, and track its status.

## D-7: Prefer shared permission modes

Status: accepted

Present the same fixed permission modes across providers when they can be mapped to equivalent modes enforced by each provider. If a reliable mapping is not possible for a provider, expose its own supported modes instead. The modes, mappings, and enforcement details require investigation and a spec; names alone do not establish equivalence. Planning behavior is a separate concern.

## D-8: Sessions can run without Git

Status: accepted

Sessions can be opened and used in folders that are not Git repositories. Checkpoints, checkpoint-based turn diffs and revert are unavailable until the folder becomes a Git repository; tracking starts then. Detection and the initial baseline will be specified later.

## D-9: First-class provider support

Status: accepted

The first release supports both Codex and Claude Code. Every provider added to Sphyrna is a first-class integration, with no provider favored over another. Provider-specific capabilities and limitations still need to be represented accurately. After Codex and Claude Code are stable, add OpenCode and Antigravity as first-class providers. Choose the implementation order and protocols through technical investigation; generic user-configured ACP support is later (inventory P9).

## D-10: Provider setup and updates

Status: accepted

In the first release, users install providers and sign in themselves; Sphyrna detects and uses their existing installations. The first release also offers a single action to update supported installed providers and relevant dependencies. Which dependencies are included and how updates are performed require a spec. In-app installation and sign-in are deferred.

## D-11: Configurable window-close behavior

Status: accepted

A setting controls whether running sessions continue when the application window closes. The session and provider lifecycle, behavior on explicit application quit, the default setting, and the local implementation need a spec. This does not decide that a separate operating-system service is required.

## D-12: Use Turn for a user-to-agent cycle

Status: accepted

Use Turn for a user message, the agent's work in response, and the follow-up work that settles it. T3 Code calls the corresponding concept Run in its contracts.

## D-13: First release scope follows confirmed decisions

Status: accepted

The first release includes the capabilities the owner has unconditionally kept, including the explicitly kept portions of mixed inventory rows. Features marked later, and features or portions conditional on research, experiments or further discussion, are decided separately and are not automatically included. Specs will settle the details of kept behavior.

## D-14: SQLite for local durable storage

Status: accepted

Use SQLite with migrations for local durable application data. Choose the Rust library, ownership locking, maintenance and retention details in the persistence spec. Event log retention remains a separate open question; session history must remain durable.

D-24/D-25 settle the first subset's persistence boundary, library and ownership; longer-term maintenance and retention remain separate work.

## D-15: Use Session for the unit of work

Status: accepted

Use Session for the durable conversation and work history the user works in. T3 Code calls the corresponding concept Thread. In T3 Code's sources, "session" means a live provider process (ProviderSession, our Provider runtime) and "thread" means either our Session or the provider's own conversation handle (ProviderThread, our Provider conversation reference). Read T3 Code with that mapping; Sphyrna's code and docs use only the glossary terms.

## D-16: The first release is built in three milestones

Status: accepted; the historical M1 Revert endpoint below is superseded by D-41

D-13 sets what the first release contains; it does not set the order. The first release is built in three milestones, listed in [roadmap.md](roadmap.md), so that Sphyrna is usable for daily work long before every kept capability exists:

- M1, daily use: one session with Codex or Claude Code, from first message to revert, surviving restart.
- M2, orchestration: several sessions working together (fork, subagents, delegation, session-to-session messaging) and the attention features that make several sessions manageable.
- M3, visibility and polish: capabilities that stand on their own and can be added in any order.

Each milestone ends with a working app. Moving a capability between milestones is a roadmap change, not a new decision.

Cost accepted: some M1 contracts will be extended in M2, for example a session gaining a parent.

"One session" in M1 means one complete single-session workflow, not a one-record limit: M1 includes ordinary Project and Session management ([roadmap.md](roadmap.md), "M1 delivery plan"). Sessions working together remain M2.

## D-17: The walking skeleton is an in-memory process-to-UI slice

Status: accepted

Owner accepted on 2026-11-11. Implement session creation from the first message, streamed output, successful completion, interruption and failure using a scripted fake provider in a separate child process. The exact scope and acceptance criteria are in [walking-skeleton.md](archive/specs/walking-skeleton.md).

Application state lives in the engine's memory for this step. Reloading the UI reconnects to that live engine; quitting and restarting the application loses the state. SQLite integration, migrations and restart recovery remain in roadmap step 5. This is a temporary exception to the durable-session target, not a change to D-14 or the first-release requirement.

Cost accepted: the skeleton proves the command/event and process boundaries but does not prove database atomicity, durable receipts/outbox effects or crash recovery. These require their own integration work and acceptance tests later. Queueing, steering and Requests are subsequent slices.

## D-18: Tokio runs asynchronous engine work

Status: accepted

Owner accepted on 2026-11-11. Use Tokio for asynchronous engine and provider-process work. Tauri already uses Tokio, so its host can use the same runtime while the engine remains directly executable and testable without Tauri. Engine crates depend on Tokio itself, never on Tauri's runtime wrapper.

Reference: [Tauri async runtime](https://docs.rs/tauri/latest/tauri/async_runtime/index.html).

## D-19: Generate contract TypeScript with ts-rs

Status: accepted

Owner accepted on 2026-11-11. Use ts-rs to generate TypeScript declarations from Rust contract types. Generate before checking the frontend and detect stale generated output in the repo check command. Validate the serialized contract shape where it crosses the language boundary, including enum tags and integer representation; generated declarations alone do not validate runtime JSON.

This keeps type generation independent of the desktop shell. Reference: [ts-rs documentation](https://docs.rs/ts-rs/latest/ts_rs/).

## D-20: Running-app acceptance is the primary behavioral evidence

Status: accepted

Owner requested on 2026-11-11. Prioritize a small set of meaningful acceptance tests against the running application. Use real UI actions, the Tauri bridge, the engine and a separate fake provider process; replace only the external provider boundary. Static checks remain required quality gates, while narrow code tests are justified by concrete risks and regressions. Do not grow tests that merely inspect source text, repeat implementation or duplicate stronger evidence.

The testing policy and reporting requirements live in [testing.md](testing.md). The first implementation package includes the test infrastructure itself, not just a testing plan. A passing build or fixture gallery cannot close a user-flow acceptance criterion.

## D-21: Codex is the first real-provider integration

Status: accepted

Owner selected Codex first on 2026-11-11 after the walking-skeleton correction
review. Use the Codex app-server integration path over local stdio. Both Codex
and Claude Code remain first-class requirements for the first release (D-9);
this decision only fixes the initial implementation order and Codex transport.

Rationale: the [official app-server documentation](https://developers.openai.com/codex/app-server)
describes a bidirectional JSON-RPC/JSONL interface for rich application clients,
including threads, turns, streamed events and approvals. Coordination generated
the schema from the installed `codex-cli 0.167.0` and confirmed the first-turn,
streaming, completion and interrupt message shapes. This is schema/documentation
evidence, not a successful real-provider runtime test. Protocol compatibility
and supported-version handling must be established by the provider slice.
No third-party Rust SDK, full upstream crate dependency or Claude protocol is
selected by this decision.

## D-22: The first Codex slice includes file writing and approvals

Status: accepted

Owner selected file writing and the approval flow for the first real-provider
slice on 2026-11-11, rather than a read-only first Turn. The bounded plan covers
one Session and its first Turn with real file operations, streamed output,
provider approval Requests, Stop, failure and owned-process cleanup. Permission
policy and exact Request transitions must be specified before implementation.

This does not add durable history, multiple Turns/Sessions, queueing, steering,
checkpoint/revert or all provider modes to this slice. SQLite/restart recovery
remain step 5, and full Requests/mode behavior is expanded by later agreed specs.

## D-23: First Codex slice uses workspace-write and on-request

Status: accepted

Owner accepted on 2026-11-11: use Codex `workspace-write` with `on-request`.
Ordinary allowed project writes must not ask for a separate Sphyrna approval.
Provider-native approvals are shown to the user for the access/operation Codex
actually requests; do not inherit automatic approval review or broader defaults.

Keep the provider's protected-path and restricted command-network behavior. A
normal workspace write and an operation requiring extra native permission are
different cases. Never weaken managed policy or edit global configuration to
make a launch/test succeed. This is one provider-native runtime mode for the
first slice, not a claim of equivalent modes across providers under D-7.

Exact behavior and acceptance are in [first-codex-turn.md](archive/specs/first-codex-turn.md); protocol evidence
is in [codex-first-provider-findings.md](reference/codex-first-provider-findings.md). The owner authorized preparing
the spec and implementation package; dispatch is a separate coordination action.

## D-24: Persist completed messages with truthful recovery

Status: accepted

Owner accepted the first durable-history subset on 2026-11-12 and chose the
simpler completed-message boundary. Store a finished Item when the provider
confirms its completion; keep unfinished streamed text in memory. Retain active
Turn/Request/work metadata so a restarted application explains interrupted work
and unanswerable approvals without inventing completion. Preserve uncertainty
for a chosen native response whose outcome was not confirmed. No automatic
provider start, approval resend or other process-bound effect replay on recovery.

No history/event pruning in this subset. Provider resume, subsequent messages and
multiple Sessions remain separate later packages. Exact transactional boundaries
and running-app acceptance live in [durable-history.md](specs/durable-history.md); completing this
subset does not complete roadmap step 5.

D-27 later removes the stored event log; the no-pruning rule continues to cover saved history and receipts.

## D-25: Engine-owned rusqlite store with one lifetime owner

Status: accepted

Owner accepted on 2026-11-12: use rusqlite with bundled SQLite, a single database
writer in the engine, and the application's local-data directory supplied by the
host. A second application owning the same store receives an explicit error.
Use migrations and non-destructive failure: never delete or silently replace a
corrupt/newer/unusable store, and never silently fall back to in-memory history.

Pin a compatible library version (locally checked: rusqlite 0.41.1); no ORM or
connection pool is needed. Ownership and crash-consistency details are specified
in [durable-history.md](specs/durable-history.md). This resolves the SQLite-library choice left open
by D-14, not a new persistence backend or general recovery framework.

## D-26: Preserve existing history; use native resume for new Sessions

Status: accepted

Owner accepted on 2026-11-12: preserve existing first-slice history as readable,
clearly non-resumable history. Starting with the next Codex slice, new Sessions
must use durable native provider conversations to support subsequent messages
and resume after app restart. Current first-slice Codex threads are ephemeral;
saved Sphyrna Items must not be presented as an existing resumable provider
conversation or discarded to enable the new flow.

This settles compatibility direction, not implementation details or completion.
The next spec must define schema migration, the minimal new-Session entry path
alongside old history, provider conversation references, runtime lifecycle and
resume failure behavior. The completed-Item persistence boundary from D-24
remains in force. Queue/steer, automatic continuation and general Project/Session
management retain their separate planned packages in [roadmap.md](roadmap.md).

No implementation package is dispatched by this decision. The owner requested
an independent review of completed work and the M1 plan before further delivery.

## D-27: Reshape storage and the live stream before resume

Status: accepted

Owner approved on 2026-11-12, following the independent review
([independent-review-2026-11-12.md](archive/independent-review-2026-11-12.md)). The first durable-history store keeps the
whole application history in one JSON projection and writes a full copy of it as
an event on every commit; the live stream resends the whole Session on every
update. That was sufficient for one Session and one Turn and does not carry M1.

Before follow-up messages, move to schema v2 with Session/Turn/Item/Request rows
and Item-level live updates, designed once for many Sessions and Turns. Migrate
v1 without loss (D-26). Store a provider-instance reference with each Session
from the start, using a default instance until P2 exists. The package also adds
the minimal path to start and select a Session, because D-26 requires a new
Session beside old history.

Owner approved on 2026-11-13: schema v2 does not carry the stored event log or
the stored effect intents, because nothing reads them, and the migration drops
the existing ones. Session history, Requests and command receipts are kept
unchanged. This narrows D-24's "no pruning" to what is still stored: saved
history and receipts are never pruned automatically. An event log returns when a
capability needs to read one. A runtime record that a later run does read is
introduced with resume ([session-continuation.md](specs/session-continuation.md)).

## D-28: Codex versions outside the tested list run with a visible warning

Status: superseded by D-54

Owner approved on 2026-11-12. The adapter currently refuses every Codex version
except the one it was verified against, so a routine CLI update stops the app.
Keep a list of tested versions. A version outside it is allowed only with an
explicit, visible warning before work starts; it is never accepted silently and
never reported as verified. Exact detection, wording and what still blocks
(for example a failed handshake or policy conflict) belong to the 1b spec.

2026-11-20: [D-54](#d-54-provider-versions-follow-t3-code) replaces the tested
list and its warning with T3 Code's version ranges. The code follows this entry
until [GEN-136](https://linear.app/gencberke/issue/GEN-136) is delivered.

## D-29: Non-blocking unsupported provider activity is shown, not fatal

Status: accepted

Owner approved on 2026-11-12. A provider request that blocks on an answer
Sphyrna cannot give still fails explicitly ([first-codex-turn.md](archive/specs/first-codex-turn.md)). Activity
that does not block, such as a tool kind the adapter does not model, is shown as
a notice and the Turn continues. Command output beyond the frame bound is
truncated with a visible marker instead of failing the Turn. The spec and its
scripted acceptance change together with the implementation in 1b.

## D-30: One active Turn per workspace in M1

Status: accepted

Owner approved on 2026-11-12. Until worktrees arrive in M2 (G2), two Sessions
may share a workspace but only one Turn runs in it at a time, so checkpoint
diffs and revert have a single author. How a second submission is refused or
held was specified with the Session-management package.

Amended by the owner on 2026-11-24 for the pre-M2 phase: separate Sessions
may run concurrently in the same Project folder. Each Session still runs at
most one Turn at a time. Changes shows the shared working tree. When Turns
overlap, their workspace diff cannot supply a file count attributed to either
Turn. Optional worktrees remain in M2.

## D-31: One provider runtime per Turn

Status: superseded by D-64

Owner accepted on 2026-11-13. A provider runtime is started for a Turn and
released when that Turn settles; a follow-up starts a new runtime and resumes
the provider conversation. Continuing after a restart and continuing in a
running app are then the same path, and no idle provider process stays behind.

Cost accepted: a start-up delay on every message, and provider grants that live
in the runtime, such as a session-scoped approval, may last one Turn. Such an
option keeps its place and is labelled with its real lifetime. Keeping an idle
runtime for reuse is reconsidered with conversation controls (roadmap group 4).

## D-32: Approved composites are the visual contract of the connected app

Status: accepted

Amendment (2026-11-13): D-36 supersedes item 5's mandatory separate-session
organization. UI responsibility and all design/independent-review requirements
remain; one session may implement both engine and UI.

Amendment (2026-11-20): D-48 limits item 6's independent design review to a new
surface or composite. The implementer compares other visible changes. The
standard and the owner's acceptance remain.

Amendment (2026-11-14): D-40 scopes item 3 to real mode. The explicit mock mode
may simulate capabilities of the current milestone; the real app still shows no
faked or placeholder control.

Owner decided on 2026-11-13, after comparing the running app with the approved
fixtures and rejecting it: the sidebar, session card, composer and conversation
flow still differ. The owner judges the product by eye, not by code, and the
designs were made to be followed exactly.

1. For every capability the engine supports, the connected app shows the
   approved composite in the state of its fixture: the same anatomy, order,
   spacing, type, icons, copy and states. Close is not parity.
2. Screen code (`apps/desktop/src/screens/`) maps contracts to view types and
   composes composites. It holds no product markup, layout or copy of its own.
   A supported state without an approved fixture is designed and shown to the
   owner first ([ui-composite.md](workflows/ui-composite.md)), not improvised in the screen.
3. A control whose capability the engine lacks is absent, never faked and never
   a disabled placeholder. Each absence and every other deliberate difference is
   listed as an approved difference with the owner's approval; an unlisted
   difference is a defect.
4. A change to what the connected screen shows is not handed to the owner for
   testing until its parity pass is done ([ui-parity.md](workflows/ui-parity.md)). Functional
   acceptance still proves behavior only.
5. The UI track owns parity and runs as its own session, separate from the
   engine track. The engine track makes no visual choice: when a package must
   wire a screen for its acceptance, it uses existing composites unchanged and
   hands the surface to the UI track.
6. Each pass is checked by an independent design review (the design-reviewer
   role in [ui-parity.md](workflows/ui-parity.md)). The implementer's own judgment is not the
   evidence, and the owner's eye is the final acceptance.

This replaces owner-scheduled alignment passes: parity is part of done for any
change the owner can see.

## D-33: Version acknowledgement precedes message acceptance

Status: superseded by D-54

Owner approved on 2026-11-13 during 1a, 1b and Group 2 hardening. When the
provider version is untested and not acknowledged for this application run,
refuse the send before creating a Turn or message Item and keep the text in the
composer draft. This includes the first follow-up after relaunch and a version
change after setup. It clarifies D-28 and is an exception to the general rule
that a follow-up unable to start is retained as a failed Turn. History remains
readable without contacting the provider. UI presentation remains the UI track's
responsibility; engine acceptance and test evidence belong to this hardening.

2026-11-20: [D-54](#d-54-provider-versions-follow-t3-code) removes the
acknowledgement. The rule that a refused send creates no Turn and keeps the
draft stays, and applies to a version marked broken. The code follows this
entry until [GEN-136](https://linear.app/gencberke/issue/GEN-136) is delivered.

## D-34: Page saved history and detect cold corruption on access

Status: accepted (direction and error policy; implementation is not dispatched)

Amendment (2026-11-13): D-36 supersedes the model-bound/separate-session
assignment described below. Paging behavior, error policy and draft status are unchanged.

Owner chose paged history on 2026-11-13 and requested a spec, an engine–UI
contract and separate work for the engine and Claude UI. Opening a Session should
load recent history, with older history loaded as needed; large content and
resident pages must not turn that into a full-history load. Summary startup and
indexed receipt lookup are part of this direction, not a separate full-detail
lazy-loading delivery.

The owner explicitly accepted detecting a corrupt unopened historical record on
first access, instead of validating all old content at every launch. Once found,
keep the existing explicit storage-error and block-new-work/answers policy; no
silent skipping, repair, replacement or automatic pruning. D-24/D-25/D-27 and
provider-native continuation guarantees remain unchanged. This improves loading
and resident memory, not disk retention.

Proposed behavior, exact read seam and split delivery are in
[paged-history.md](specs/paged-history.md), [paged-history-contract.md](specs/paged-history-contract.md) and [paged-history-brief.md](archive/paged-history-brief.md).
Those drafts are not evidence of implementation or approval of new UI visuals.

## D-35: Repository-owned shared memory and maintained document lifecycle

Status: accepted

Owner accepted on 2026-11-13 after documentation/source investigation and a
comparison with primary agentic-repository guidance. The repository is the
shared development memory across chats and harnesses. AGENTS remains the common
entry point, CLAUDE imports it, and the documentation map routes to one owner per
fact. Current specifications describe accepted behavior; source inspection and
observed acceptance are distinct. Historical package instructions never renew
old execution, commit or model-call authority.

Substantial work has one active plan. At closure, current knowledge moves to its
owner document, residual findings to the shared backlog, and delivery/review
records to the archive. Small changes do not require a new brief. Documentation
upkeep belongs to each authorized change; structural checks supplement semantic
review. Read-only discussions/reviews do not automatically write memory.

The owner requested an Obsidian project card for personal product context and
links, without mirroring technical state. It is optional to a development agent.
The approved UI reference must be identifiable by revision and fixture/capture;
matching a newly edited fixture does not silently replace prior approval (D-32).
Reports to the owner explain before/after experience, benefit, observed checks
and remaining uncertainty; engineering details stay available in the repo.

The [documentation map](README.md), [maintenance workflow](workflows/documentation.md)
and [working agreement](working-agreement.md) carry the operating rules. This
acceptance authorizes documentation cleanup, not pending product packages.

## D-36: Model-independent responsibilities, combined completion and impact-based checks

Status: accepted

Owner approved on 2026-11-13. Engine, UI and integration are responsibilities
assigned per feature, not permanent Codex/Claude or separate-chat assignments.
One session may own all of them; multiple sessions may split or explicitly
transfer paths without competing writers. A separate coordination chat is not
required. This supersedes D-32 item 5's separate-session requirement and D-34's
model-bound work allocation, preserving technical boundaries and UI parity.

Every feature has one completion owner, normally its implementer when there is
one session. Cross-layer work closes only when the affected flow is verified in
the assembled real application, relevant integration checks pass, and visible
changes meet design parity. Separate passing slices, fixtures or static checks
cannot close the shared feature. Independent design review and owner acceptance
remain distinct even when one session implements both sides.

D-20's behavioral-evidence priority remains. Select tests and quality checks by
changed behavior, shared dependencies and concrete risk. A full suite is not
mandatory after each feature, package or handoff; justify broader runs when the
impact warrants them. Preserve agreed acceptance obligations, report evidence
limits and failures, and do not rerun unchanged suites already covered by an
aggregate. No live-model authority follows from this policy.

Operating details live in [feature ownership](working-agreement.md#feature-ownership-and-handoffs)
and [test selection](testing.md#select-checks-by-change-impact). This is a
workflow change; no pending implementation package is dispatched by it.

2026-11-13 follow-up: the owner requested a compact implementation-review record
inside each plan: reviewer/date, reviewed scope/revision, result and open findings.
Relevant later code changes mark it as needing review again while preserving
the prior evidence. The [plan convention](plans/README.md#implementation-review)
defines the record; no separate tracking system or automatic review dispatch is added.

## D-37: Project groups, Recents, approval options and launch connection

Status: accepted

Owner decided on 2026-11-13 while reviewing the first parity pairs:

1. A Project group shows no Session count; it told the owner nothing useful.
   This settles UI-6 by removing the count.
2. There is no chevron. Clicking the Project bar (tile and name) folds or unfolds
   the group. The tile starts at the edge of the section label above it, and
   Session rows in a group start where the Project name starts.
3. Sessions without a Project are listed in a **Recents** section below
   Projects, newest first.
4. Approval options are labels only, as in the design. A provider's explanation
   of each option appears under Details.
5. The launch view keeps the collapsed Connection details row. Its open state
   gets its own fixture, which the owner still has to approve. *Superseded by
   [D-55](#d-55-design-parity-choices-from-the-first-native-comparison):
   the row goes.*
6. A reply streams in as it arrives. When the Turn fails or is interrupted, the
   opened Turn keeps showing the cut-off text the owner already saw, even though
   it is not saved and a relaunch will not show it.

The fixtures were updated for these choices; the decision, not parity, is the
reason for the change.

## D-38: Explicit large-body navigation, whole-reply copy and paging drafts first

Status: superseded by the owner's clarification below. The broad draft was rejected.

Clarification, 2026-11-13: the owner meant normal upward conversation paging:
open with the latest 2–3 Turns; reaching the loaded top shows a small loading
message/spinner, then prepends the preceding Turn without moving the reading
anchor. The initial implementation default is three Turns and one older Turn per
request. The owner explicitly rejected the eight-state visual draft and did not
accept its body-part navigator, clipboard redesign/limit or expanded screens.
The spec/contract are technical drafts again; reconcile them with this simple
interaction before dispatch. The replacement draft also awaits visual review.

The following records the earlier proposal/interpretation, superseded above:

Owner approved the proposed interactions on 2026-11-13 and requested the spec,
contract and technical rendering gap be updated, with new paging-state drafts
shown before application implementation. Conversation history loads at its
scroll edges; very large individual messages/output/diffs use explicit earlier
and later content controls with truthful partial/loading/error states. Reading
old history preserves the anchor while current controls and approvals remain
reachable; returning to latest is deliberate.

Copy reply continues to mean the entire retained raw reply, including unloaded
content, with preparation progress, cancellation and honest failure. Partial
content must never produce a successful whole-copy confirmation. The host's
finite preparation budget and rendering/index details are engineering constraints
specified in the [contract](specs/paged-history-contract.md), not an approved
truncation/retention policy or a claim of measured performance.

The [spec](specs/paged-history.md) records accepted behavior. The
[paging design drafts](design/paging-states.md) are proposals for owner review,
not approved fixtures, a replacement for the prior baseline, runtime evidence or
authority to implement the application. Existing unrelated UI/parity choices
remain open under D-32. No code, schema migration, live-model run, commit or
implementation review is authorized or completed by this documentation/design task.

## D-39: M1 mock coverage and owner refinements

Status: accepted; Project adoption and the C3 gate superseded by D-41 on 2026-11-14

Owner, 2026-11-13: the [mock-first plan](archive/mock-first-m1-run.md#m1-journey-coverage)
records the agreed ten-journey M1 scope and remaining design/spec work. This is
planning authority, not product implementation or visual acceptance.

- Projectless Sessions start in app-managed per-Session workspaces without a
  folder picker; existing workspaces remain. A Session can move into a new or
  existing Project. Existing-Project adoption previews and merges its files into
  the Project root, asking about conflicts. Preserve identity/history and verify
  provider continuation in the new workspace before mutation.
- Provider checks are automatic at startup and relevant settings changes, with
  explanation/retry on failure. Missing/disputed designs are approved in mock
  journeys after implementer investigation and verification.
- Queues advance on normal completion and retain accepted messages but pause on
  Stop, failure or application restart. Queued selections are retained. Queue
  editing/reordering is outside M1. Automatic continuation remains off by default
  with the agreed countdown and must not restart deliberately stopped work.
- Attachment targets are text/code, common images, text-containing PDF and DOCX;
  OCR and spreadsheet/presentation interpretation are deferred.
- Prefer one global provider-instance/model for title generation as an independent
  operation. This supersedes X13's requirement to use the Session's own provider;
  it does not relax D-6 for the coding conversation. Preserve manual rename and
  shortened-first-message fallback. Per-provider title models are only a permitted
  contingency if a concrete constraint prevents the preferred global selection.
- Resource usage X16 moves from M3 to M2. Keep awake and Sphyrna's own slash
  commands also belong to M2; the command set still needs design.

The owner permits dropping application Revert if storage or implementation effort
is disproportionate. C3 remains a conditional M1 target pending a bounded cost
and provider/recovery assessment, not an approved removal. If retained, Revert
first backs up affected current files; backup failure changes neither files nor
conversation. The intended target is before the selected Turn, with the selected
and later Turns removed from active conversation. An agent instruction to undo
work is an ordinary Turn and does not inherit exact Revert guarantees. C1/C2
checkpoint and diff scope remain unchanged by this gate.

## D-40: Mock-first development by journey, with research first

Status: accepted

Superseded in development method and execution assignment by D-42 below.
The original decision and its recorded evidence remain historical; M1 scope
and D-41 deferrals are preserved.

Owner, 2026-11-13 (direction) and 2026-11-14 (after an independent review of the
[mock-first plan](archive/mock-first-m1-run.md), whose recommendations the owner
accepted in full). This decides how Sphyrna is developed; it dispatches nothing.

1. Each milestone is developed as connected journeys: research, a running mock
   experience, then real integration package by package through the same screens
   and composites. M1, then M2, then M3.
2. Research opens every milestone and journey: how T3 Code and Orca handle the
   milestone's inventory rows. Use this repository's research documents first,
   then the pinned `../t3code` and `../orca` checkouts, then the web where needed.
3. The mock is built in two passes. Breadth makes every journey of the milestone
   walkable; depth adds a journey's failure, cancellation and recovery states
   just before its real integration, from provider facts.
4. Mock and real are separate modes of one UI. Mock mode may simulate any
   capability of the current milestone and is visibly marked. Real mode stays
   truthful: D-32 item 3, the testing rule against replacing the engine, and
   product principle 3 apply to the real app. Composites remain the visual
   contract (D-32) and real features still close under D-36.
5. The mock runtime stays small: in memory, deterministic clock and identifiers,
   resettable, with states addressable for capture. Persisting a development run
   and a native host mode that skips the engine are deferred until needed. A
   mock run never opens the user's real store or starts a provider.
6. Where a generated contract exists, both sources use it. A capability without
   one gets a provisional source type that is replaced by the generated contract
   during real integration.
7. An accepted reference is a commit with its scenario and captures. Progress is
   tracked on one journey board rather than per surface, package or chat.
8. The lasting method and technical structure move from the plan into the
   workflow, architecture, testing, parity, product, roadmap, glossary and AGENTS
   documents when the plan takes effect; the plan then holds only the milestone
   assignment.

The owner assigned the plan as an unattended run with M1 as the target and a
walkable mock app as the first outcome to see. Its authority (sessions, commits,
live-model turns, dependencies) is stated in the plan's run assignment, not by
this entry.

## D-41: Defer Session-to-Project move and exact Revert beyond M1

Status: accepted

Owner, 2026-11-14: remove moving a Session into a Project from M1 and retain it
in the backlog. Defer exact Revert as well: it is infrequently used, and reliable
coordination of workspace, provider history and application history does not
justify delaying daily-use delivery. This closes D-39's C3 gate by deferral;
neither capability is an R5/R6 or M1 delivery requirement.

- O24 still requires managed per-Session projectless launch. Ordinary Project
  and Session organization remains in M1. New/existing-Project adoption,
  workspace relocation, merging and conflict handling are deferred. Existing
  same-root promotion and its evidence are preserved, without a new promotion
  requirement for M1 acceptance.
- C1 checkpoints and C2 Turn diffs remain in M1. Exact Revert is retained for
  later reconsideration with backup-first restore, provider rollback and
  partial-failure recovery; an agent undo prompt does not substitute for it.
- Preserve the completed ten-journey R2 mock, research and existing fixtures as
  evidence for their recorded scope. J09 and the J02 move mock are retained
  previews, not required real integration or pending M1 owner decisions.

The [backlog](backlog.md) retains both deferred capabilities. No later milestone,
implementation assignment, spec approval or visual acceptance is implied.

## D-42: Real-application-first development and two-stage recovery

Status: accepted

Owner, 2026-11-14: after examining the repeated history/integration work, replace
mandatory mock-first development with the real application built against fixture
design previews. Update the architecture proposal into two stages and clarify
library selection and consolidation into one checkout. The owner requested
concrete recovery progress; the current task covers plan/workflow alignment and
non-destructive source/evidence preservation, not an unattended product run.

1. Research remains first and proportional. Use existing findings and source,
   pinned references and official provider/library documentation as needed.
2. Reuse AppShell, visual composites/tokens and the fixture gallery. Fixtures
   describe required visual states; small real native flows establish behavior.
   Compare fixture and app directly with the existing approval/review rules.
3. Stop expanding MockWorld as a second implementation of new product behavior.
   Preserve its useful research, source, evidence and regression obligations;
   migrate useful cases when their real feature changes. Existing mock code
   retains isolation. Mock breadth/depth and acceptance are no longer gates.
4. Use the real native app, host, engine, storage and adapter for repeatable
   development, with only the external provider scripted on disposable data.
   This does not establish installed-provider compatibility or grant live calls.
5. Prefer suitable maintained libraries for generic UI work. Evaluate actual
   compatibility, design hooks, removed custom responsibility, adapter/bundle
   cost and real behavior. A shortlist is not an adoption or new-feature decision.
6. Stage A establishes a working, verified foundation and consolidates useful
   prepared source. Stage B narrows the relevant boundaries while completing M1;
   it need not wait for R7. Keep data, transitions, runtime/settlement ownership
   and accepted visual behavior intact; no general rewrite is implied.
7. Preserve dirty/untracked work and necessary ignored evidence before porting
   or retiring worktrees. Reconcile paging engine/UI first, then the overlapping
   chat candidate; classify old drafts instead of merging them wholesale.
   One daily checkout is the target. No stash/reset of another session's work.
8. Track real working flows, remaining gaps, blockers and next observable
   completion on the journey board. Separate source, native behavior, visual
   comparison and owner acceptance; test counts do not establish delivery.

The [recovery plan](archive/architecture-recovery-2026-11-15.md) replaces the old mock-first
execution assignment and post-M1-only sequencing. D-39 scope and D-41 deferrals
remain. This decision grants no fixture acceptance, spec approval, dependency
installation, live-provider use, Git publication or packaging authority. Current
ownership and execution scope are in status and the named active slice.

## D-43: Current uncommitted Changes and a quieter composer

Status: accepted

Owner, 2026-11-14: evaluate Pierre in the real provider file-change card first;
show appearance/copy preservation and actual custom-code savings. Do not build
a per-Turn diff view. The useful Changes view is the workspace's latest
uncommitted changes; detailed Git and branch management can follow later.

- M1's first Changes view is current workspace state, including changes made
  outside the provider. Provider file-change Items remain honest work receipts,
  not a substitute for a Git-derived workspace query or authorship proof.
- Per-Turn diff/rollup and checkpoint-comparison UI are not required for that
  view. Preserve the standalone checkpoint foundation and historical previews;
  do not wire captures into settlement just to implement this view. This narrows
  the earlier C1/C2/O4/G1 presentation/initial-integration scope, including the
  statement in D-41 that Turn diffs remain an M1 requirement. Exact Revert and
  Session-to-Project move remain deferred.
  *The historical previews (Turn scopes, checkpoint boundary, Revert) left the
  fixture gallery under [D-75](#d-75-fixtures-show-todays-design); the
  checkpoint's commit pins keep their pictures.*
- The future read-only query must account for staged, unstaged and nonignored
  untracked state. A staged change canceled in the working tree must not be
  reported as clean merely because a net HEAD comparison is empty. Query/UI
  details and Git eligibility/errors need a bounded connected slice; no init,
  staging, commits, branch actions or checkpoint writes are implied.
- Remove the Current work, Next turn and unavailable-steering explanation
  paragraphs above the composer and its duplicate ordinary Working activity line.
  *The working line came back in another form under
  [D-55](#d-55-design-parity-choices-from-the-first-native-comparison).*
  Keep the Turn status and actionable Stop, queue, Resume and actual
  guidance receipts. Model/options remain in the existing controls.

The first assigned implementation is the provider-card Pierre trial and composer
cleanup, not a completed current-workspace Changes source. Library selection,
native/visual evidence and the next connection boundary are in the recovery plan.

## GEN-11 and GEN-12 visual feedback — 2026-11-15

The owner said the displayed images "look okay for now" and requested fixes for
four technical review findings. The shown set was GEN-12's current Changes and
working composer (2026-11-15 native captures), loading/error fixture examples
(2026-11-15), and the provider diff card (2026-11-14 native record). This is
provisional feedback on that shown set, not approval of every pending history
state, a full GEN-30 baseline or final acceptance of the corrected behavior.
The [journey record](journeys.md#gen-11-and-gen-12-review-corrections) pins the
review corrections and evidence; no visual redesign was requested.


Owner acceptance, later on 2026-11-15: after the four fixes and their reported
checks, the owner explicitly requested GEN-11 and GEN-12 be marked Done. This
accepts the delivered behavior and scoped appearance, including the corrected
Retry placement, with the documented verification limits. It supersedes the
provisional feedback above for these two results; GEN-30's shared baseline and
unrelated designs remain separate.

## D-44: Claude Code integration, modes and sign-in

Status: accepted

Owner decisions of 2026-11-15 on [GEN-14](https://linear.app/gencberke/issue/GEN-14),
given in the coordinating session; behavior in the
[Claude Code spec](specs/claude-code.md), evidence in the
[protocol findings](reference/claude-protocol-findings.md).

- The engine drives the installed native `claude` executable directly over
  stream-JSON, with approvals and questions on the same pipe and one runtime
  per Turn. A TypeScript Agent SDK sidecar is the fallback if a release breaks
  that wire (D-1).
- Turns load the user's normal Claude Code setup (CLAUDE.md, skills, plugins,
  hooks, MCP servers); the permission mode is always set explicitly and
  verified. Checks run with customizations disabled.
- Refines D-7: the first Claude slice offers Claude's own Manual (default),
  Accept edits and Plan modes. A shared Full access mode, mapped to Claude
  `bypassPermissions` and Codex `danger-full-access`, arrives with mode
  changing ([GEN-19](https://linear.app/gencberke/issue/GEN-19)) for both
  providers once its open evidence is verified; it is dropped only if it adds
  real complexity. Middle modes stay provider-native. Auto, Don't ask and
  persistent always-allow rules are not offered in M1.
- Sphyrna uses the user's existing Claude Code sign-in for personal use and
  offers no login. Distributing Sphyrna to others waits until the owner has
  checked Anthropic's terms on claude.ai sign-in in third-party products.
- The model list is what Claude Code reports, with the resolved model id
  recorded on each Turn; no bundled manifest.
- D-33's exact-version acknowledgement applies to Claude Code in M1.

2026-11-16 extension: the owner explicitly requested all of these work modes,
including Full access, connected for both providers and authorized hidden live
verification with gpt-6-luna / medium and Claude Haiku 5.5 / medium. This does
not add Auto, Don't ask or persistent permission rules. The mode selection
applies to the next accepted message; accepted active and queued work keeps its
captured selection. Provider-native Plan semantics are recorded in the specs.

## D-45: Project file tree and composer file mentions are both M3

Status: accepted

Owner decision of 2026-11-15: retain both browsing a Project file tree
([GEN-85](https://linear.app/gencberke/issue/GEN-85)) and inserting file mentions
from the composer ([GEN-48](https://linear.app/gencberke/issue/GEN-48)) in M3.
This replaces the earlier X17 decision that placed mentions later. Detailed
reference/attachment semantics, provider input and keyboard/design behavior
still need a spec. Standalone workspace file search and richer inline-reference
machinery are not brought forward by this decision.

## D-46: Color themes and transparency move into M1

Status: accepted

Owner, 2026-11-15: bring the themes plan forward; the themes should be usable in M1.
Transparency is included, and the system's Liquid Glass material is acceptable for it.

- The Neutral, Warm and Cool token themes, each in light and dark
  ([surfaces](design/surfaces.md)), are chosen in Settings and applied by the real
  app in M1. This moves that part of X20's appearance settings from M3; tracked as
  [GEN-47](https://linear.app/gencberke/issue/GEN-47).
- The work starts after the UI system pass
  ([GEN-63](https://linear.app/gencberke/issue/GEN-63)), which the themes build on.
- Window transparency for the sidebar and the conversation comes with them. It may
  use the system's Liquid Glass material where the platform offers it; the presets
  and the contrast check in [surfaces](design/surfaces.md) still apply.
- The themes stay token themes: no palette values outside the token system and no
  accent choice yet. The motion setting, which shares GEN-47, was not named by the
  owner and keeps its M3 place until the owner decides.

## GEN-63 bolder moves — 2026-11-16

The owner looked at the UI system pass's bolder moves in the fixture gallery and
approved them as they are for now ("şuanlık böyle okydir … fixture'ları
onaylıyorum"). The shown states, rendered from `main` at `435a75e` (components as
of `78654d5` and `248334f`), dark theme unless noted:

- `app-shell` / `landing`: the empty-surface title and the shortcut keycaps.
- `new-session` / `gitProjectReady`: the New session title.
- `composer` / `idleMultilineDraft`, light theme: the composer coming forward while
  focused.
- `session-turn` / `working`, motion full: the shimmer on the working line.
- `session-menu` / `deleteWithWorktree`: the dimmed, softly blurred dialog backdrop.
- `session-search` / `palette`: the palette's keycap footer.

This approves these design moves as surface choices
([surfaces](design/surfaces.md)). It does not approve the other fixtures, pin the
[GEN-30](https://linear.app/gencberke/issue/GEN-30) baseline, or verify the
real app.

## D-47: The motion setting moves into M1

Status: accepted

Owner, 2026-11-16, answering GEN-47's open questions: the Motion setting joins M1
("m1'e girsin").

- Settings → Appearance offers Motion (System, Full, Reduced) in the real app, saved in
  the `appearance` setting and applied to the whole page. This moves X20's motion part
  from M3 and replaces D-46's "keeps its M3 place" for it; tracked in
  [GEN-47](https://linear.app/gencberke/issue/GEN-47).
- On 2026-11-20 the owner kept all three choices for
  [GEN-142](https://linear.app/gencberke/issue/GEN-142). Full is the default when
  no Motion preference is saved, including when macOS Reduce motion is on.
  System follows macOS and Reduced reduces movement in Sphyrna. Saved choices
  carry forward.
- The same answer accepts the deeper amber "working" color in Neutral light, which
  reaches 3:1.
- Dragging the window by a header is marked OK for now on the owner's word, without a
  hands-on test; [GEN-32](https://linear.app/gencberke/issue/GEN-32) keeps the window
  chrome check.

## D-48: Agents carry work to the end; the owner tries the app

Status: accepted

Updated 2026-12-25. D-96 supersedes conflicting preview and owner review rules.

Owner, 2026-11-20, once one command reported the state of the tree truthfully
([GEN-65](https://linear.app/gencberke/issue/GEN-65)). The owner uses the app and
says what is wrong; the owner does not release each task. The design standard is
unchanged: the real app must match the approved design.

- **Commit** ("Evet, kendisi atsın"). When work the owner asked for is finished and
  `pnpm check --quick` and its selected checks pass, the agent commits it to `main`
  itself in small commits that name the issue. Unfinished work is not committed.
  Push, tag and PR still wait for the owner's word. This replaces "commit only when
  asked", which had left two sessions' finished work uncommitted in one tree.
- **Test windows** ("Tek test serbest, tam koşu izinle"). Native cases open windows
  over the owner's work, and all but the work-mode suite need them visible. An
  agent runs only the cases of the flow it changed, a few at most, and says so
  first. The default full native run, a repeated run or the full `pnpm check`
  needs the owner's word, or the owner saying they are away. Read as included in
  "the flow it changed", not asked separately: the short parity capture of the
  surface a visible change touches.
- **Visible work** ("Toplu şunu dene listesi"). The agent compares the fixture/app
  pairs, puts them on the issue, moves it to In Review for the owner and continues
  with other work. The owner looks at waiting issues together while using the app.
  An independent design review is required only for a new surface or composite.
- Work with nothing visible closes when its "Done when" list and selected checks
  are met. This was already the tracking rule and is now stated outright.
- Read from these answers, not asked separately. "Visible" is a change to what
  the user sees in the app; a feature reached through the UI is visible even
  when most of its work was in the engine (the journey rule already kept such a
  feature open until its connection is accepted). While no design revision is
  approved, pairs are compared against the current fixture as a provisional
  revision, and the owner's acceptance of the pairs approves those states only.
  The commit comes before the issue's result, which names it.

The rules are in [AGENTS](../AGENTS.md), the [working agreement](working-agreement.md#git),
[tracking](workflows/tracking.md), [testing](testing.md#command-routes),
[UI parity](workflows/ui-parity.md), the [engine workflow](workflows/engine-slice.md)
and [documentation maintenance](workflows/documentation.md).

## D-49: Evidence is three lines in the issue

Status: accepted

Owner, 2026-11-20 ("İş kaydına üç satır"). Half of the commits were documents and
one evidence file had reached 2,762 lines.

- A finished task records, in its Linear issue's result: what the user can now do,
  which checks passed, and what is missing. Pictures are attached to the issue.
- The check result files already hold the commands and the source identity that
  was checked; they are named, not copied.
- [Journeys and delivery evidence](journeys.md) stays where it is as history and
  gets no new entries. The design [checkpoint](design/ui-implementation-checkpoint.md)
  keeps each surface's pinned revision and current state, without pass accounts.
- Planned, substantial work still keeps its plan and that plan's review record.
- This changes where D-42's delivery evidence is written, not how it is
  gathered.

The rules are in [AGENTS](../AGENTS.md), [tracking](workflows/tracking.md),
[documentation maintenance](workflows/documentation.md), [testing](testing.md)
and [UI parity](workflows/ui-parity.md).

## D-50: T3 Code is the default for unspecified behavior

Status: superseded by D-95

Owner, 2026-11-20 ("T3 Code gibi yapsın"). Most open issues were marked as needing
agreement with the owner first, so they could not start.

- Where a behavior is not specified, the agent reads how T3 Code behaves, writes
  that into the spec and builds it.
- The owner is asked only where the agent would depart from T3 Code, where it has
  no answer, or where a provider cannot do it.
- Appearance is unaffected: the approved design decides (D-32), not T3 Code.
- Scope is unaffected: the same day the owner chose to leave M1 as it is, with
  file and image attachments in it. D-50 changes how an issue starts, not which
  issues are in the milestone.
- Read from this answer, not asked separately: a spec written this way is
  `agreed` once no open question remains, and its `Source` line names the T3
  Code commit and paths that were read.

The rules are in [AGENTS](../AGENTS.md), the [working agreement](working-agreement.md),
the [spec workflow](workflows/spec.md), the [engine workflow](workflows/engine-slice.md),
the [journey workflow](workflows/journey.md) and [tracking](workflows/tracking.md).

## D-51: Queued work pauses on Stop and recovery

Status: accepted

Owner, 2026-11-20, [GEN-19](https://linear.app/gencberke/issue/GEN-19).
The desktop app follows T3 Code's queue controls here. It offers **Resume**
for a held queue and has no separate **Pause** button. The existing
programmatic `PauseQueue` command remains available to engine callers.

[D-39](#d-39-m1-mock-coverage-and-owner-refinements) still governs queue
ordering and recovery. Normal completion advances queued work in FIFO order.
Stop, failure and app restart hold remaining entries and their captured choices
until the user resumes the queue. The [queue spec](specs/queued-messages-draft.md)
defines the dispatch and recovery boundaries.

## D-52: A provider login belongs to its configuration directory

Status: accepted

Owner, 2026-11-20, [GEN-16](https://linear.app/gencberke/issue/GEN-16).
For continuation, the provider driver and its configuration directory identify
the login context. If the user signs out of the CLI and signs in to another
account in the same directory, an existing Session may continue there. Sphyrna
does not require a durable personal account identifier from either CLI. A
different driver or directory cannot silently resume the old conversation.
See the [provider registry](specs/provider-registry.md).


The owner delegated the legacy migration choice. At the first upgrade each
pre-existing built-in Session adopts the CLI directory resolved at that time.
New Sessions capture the directory on creation. Older releases recorded no
directory with which to check the initial adoption.

## D-53: Capy's frame and a tone-based design system

Status: accepted

Updated by [D-95](#d-95-bytebite-code-owns-product-decisions) for design authority.

Owner, 2026-11-20, in the [GEN-30](https://linear.app/gencberke/issue/GEN-30)
design walk-through, after examining the Capy desktop app as a second visual
reference ([Capy appearance study](design/capy-appearance-study.md)).

- **Frame.** Sphyrna takes Capy's frame and distribution, not only its colors:
  a darker chrome holds the sidebar, the window bar and the status bar, and one
  edgeless inset panel holds the work. *Amended, owner 2026-12-25: no bar spans
  the window. The main frame runs flush to its top, right and bottom edges and
  holds the tabs and Session actions, as the Claude and Codex apps do; Settings
  opens there in its own tab. Only the first run keeps the inset panel.* It stays monochrome and keeps its model
  picker. One Session tab strip replaces Capy's two; search and New session sit
  at the top of the sidebar; the status bar is icons only; the side panel lists
  its tools and each Session keeps its own across restarts, as T3 Code does.
- **System.** Surfaces separate by a step of tone instead of a box; lines are
  kept for the few places tone cannot separate. Four type sizes and two weights,
  radii of 8, 12 and 16 px, spacing on 4 px steps. `pnpm check:ui` enforces the
  mechanical part.
- **Rows.** A Session row keeps two lines: title, state and time; then the
  latest turn with what runs it. A plain branch is not shown, in rows or for an
  open Session, until the owner asks for it. Pinned rows omit their Project.
- **Identity.** The app's mark is the still ASCII hammerhead from Sphyrna's first
  app, also the app icon. The app is to be renamed "bytebite code" later
  ([GEN-124](https://linear.app/gencberke/issue/GEN-124)).

Why: the owner wanted the app to read as one calm product. Tone steps let the
eye find the layers without counting lines, and a small fixed set of values
lets a new screen match the others without new choices. The
[style guide](design/STYLEGUIDE.md#principles) states these as principles.

The owner approved the resulting fixtures after an independent design review.
This approves the direction and the look of its fixtures as surface choices
([surfaces](design/surfaces.md)); states the GEN-30 checklist still lists as
pending keep that status. It does not verify the real app: matching every
connected surface and pinning the baseline with the owner's acceptance of the
native pairs is [GEN-130](https://linear.app/gencberke/issue/GEN-130); the owner
accepted those pairs on 2026-11-20, which pinned the baseline. The
product summary's "look from Orca" now means Orca's primitives, density and UX
rules inside this frame.

## D-54: Provider versions follow T3 Code

Status: accepted

Owner, 2026-11-20, in the M1 assessment
([M1 closeout](archive/m1-closeout-2026-12-07.md)). Under D-28 and D-33 exactly one version
of each provider counted as tested. Any other version asked for an
acknowledgement on every app run and switched off steering and title
generation. Both providers update often, so within days of daily use the
exception had become the normal case.

- **Versions.** Sphyrna takes T3 Code's behavior. Each provider has version
  ranges. A version in the supported range, and a newer version the app does
  not know, works with every capability and with no confirmation. An older,
  unsupported version works with a warning that can be dismissed. Only a
  version marked broken is refused: before a message is accepted, with the
  draft kept and the version to install named. The acknowledgement is removed
  ([GEN-136](https://linear.app/gencberke/issue/GEN-136)). On 2026-11-20 the
  owner chose Codex 0.167.0 and Claude Code 2.1.311 as the supported floors.
  Older releases receive the warning. The shipped policy marks no release
  broken.
- **Updates.** The app shows when a newer version of an installed provider is
  available, and one action updates every provider that can be updated. Work
  continues on the old version until then, and running work is not interrupted.
  A provider the app cannot update itself shows the command to run. The app
  never updates a provider by itself
  ([GEN-80](https://linear.app/gencberke/issue/GEN-80)).
- **Where.** The update shows at the bottom left of the status bar and on the
  provider's card in Settings. T3 Code supplies the behavior; the look is
  designed and approved for Sphyrna
  ([GEN-137](https://linear.app/gencberke/issue/GEN-137)), as D-50 requires.
  On 2026-11-20 the owner chose an icon after Settings with a tooltip and
  popover. The named update action proceeds immediately. New Turns for the
  updating provider wait, and Quit waits for running updates. The installer
  checks for releases, with network access outside the engine
  ([GEN-80](https://linear.app/gencberke/issue/GEN-80)).
- **Scope.** Inventory row P6, provider update, moves from M3 into M1.
  Installing a missing provider from the app stays later work (P5).

Why: a version gate that fires on every provider release teaches the owner to
click through it, so it protects nothing while it removes Steer and titles. A
range with a refusal for known-bad versions keeps the protection where a
version is actually known to fail.

This supersedes D-28 and D-33, except the rule that a refused send creates no
Turn and keeps the draft. Still open with the owner and listed on the issues:
the floor versions, the indicator's form in an icon-only status bar, whether
new work for a provider is refused while its update runs, confirmation, Quit
during an update, and how the latest version is looked up without network code
in the engine.

## D-55: Design parity choices from the first native comparison

Status: accepted

Owner, 2026-11-20, looking at the first fixture/app pairs of the redesign
([GEN-130](https://linear.app/gencberke/issue/GEN-130)):

1. **Connection details goes.** New session shows no Connection details row,
   departing from D-37 item 5. Version and command live in Settings ›
   Providers. Choose a Project or use an app-managed workspace from the
   Project picker. The launch view keeps provider check feedback and retry
   for setup failures (GEN-140).
2. **Session actions on the tab.** A Session's actions sit behind a "···" on
   its tab, shown on hover and focus beside the close button; the sidebar
   row's menus repeat them. The window bar keeps fork and the side panel but
   no "More" menu, so Quit is ⌘Q and the app menu, which wait for provider
   work as the menu item did.
3. **Stop stays in the composer.** While a Turn works, Stop holds the send
   button's place even when a draft is written, as the fixture shows; Enter
   still queues or steers the draft. There is no separate Stop above the
   composer.
   On 2026-11-21 the owner confirmed that a lost Send or Queue response keeps
   the usual controls. Enter on the unchanged draft retries the original
   command. The toolbar continues to show its usual Send or Stop action
   ([GEN-183](https://linear.app/gencberke/issue/GEN-183)).
4. **A working line, with the ring.** A working Turn ends with a line again,
   which D-43 had removed as a duplicate: the ring that marks an agent at work
   in the sidebar, then "Working". No hourglass; with reduced motion the ring
   stands still.
   *Replaced on 2026-11-27:* the owner removed the closing line again. The
   "Working for 12s" line above the work says that a Turn works; the sidebar
   and the Session popover keep the ring.
5. **Fixtures.** The landing, which the app never shows, retires with its
   composite. `app-shell:changesOpen` shows the workspace Changes panel of D-43.

Why: each choice follows what the owner saw in the real app beside its
design; where the real app and the fixture disagreed, the owner chose per
case rather than by rule.

## D-56: Hardening round choices before the critique

Status: accepted

Owner, 2026-11-20, answering the open choices of the draft
[hardening round](archive/structure-revision.md) plan
([GEN-66](https://linear.app/gencberke/issue/GEN-66)). These choices preceded
the two plan reviews. Later that day the owner adopted the
[delivery order](archive/structure-revision.md#order-and-ownership) from the
assembled M1 review through hardening, packaging and installed-app acceptance.

1. **The mock world retires.** D-42 stopped it growing; it now goes as a second
   implementation of product behavior. Its useful tests move to the real
   source over a scripted connection, and fixtures stay as the design previews.
2. **Storage may change where measured.** Write-ahead logging with a read
   connection, and grouped commits for frequent snapshot events, may be built
   when [GEN-62](https://linear.app/gencberke/issue/GEN-62)'s numbers call for
   them. Cost accepted: after an app crash the last few milliseconds of
   snapshot events of an already interrupted Turn may be missing. Control
   events still commit alone and at once.
3. **Budgets.** Cold start 1 second, Sphyrna's own share of a send 300 ms,
   longest frame while streaming 50 ms, Stop or an answer accepted in 100 ms,
   with the lock and memory targets in the plan. They are working targets
   without a measured basis.
4. **History fixes join the round:** GEN-97, GEN-98, GEN-100 and GEN-107.
5. **An idle provider runtime may be kept, where measured.** After the plain
   comparison the owner found keeping a Session's provider process for a
   bounded time after a Turn sensible. It is built only if GEN-62 shows the
   start-up share of a send is noticeable, and then from its own spec, which
   returns to the owner with the numbers. D-31 stands until that spec is
   accepted. Costs to settle there: one idle process per open Session, no
   orphan after quit or crash, and two continuation paths to test.

Why: the owner wants M1 hardened and its code settled before M2, with no
technical option excluded in advance, and the mock world no longer serves the
real-application-first method.

Note, 2026-11-21: choice 1 is carried out. The mock world, its browser entry,
its native suite, its source ports and the mock-only branches of the controller
and Session screen were removed under
[GEN-173](https://linear.app/gencberke/issue/GEN-173). Fixtures remain the
design previews.

## D-57: Adopt the pill composer, New session canvas and Solid app icon

Status: accepted design

On 2026-11-21 the owner asked to integrate the three previews from
`composer-redesign` revision `17ba7c8` into the real app. New session uses
the Turn hammerhead in still characters above “Welcome back” and “What should
we work on?”. The app icon uses the Solid silhouette entering from the right.
[D-87](#d-87-the-high-contrast-hammerhead-icon) replaces the icon only.

The rounded message bar holds Attach and Send or Stop. Location controls
sit in a capsule below it on the left. Provider, access, model and context
controls share the capsule on the right when applicable. Existing Plan and
keyboard actions remain available. An unanswered send uses the same controls
and command identity when the unchanged draft is submitted again. The
[checkpoint](design/ui-implementation-checkpoint.md) pins the references for
comparison with the running app.

## D-58: The app ships as ByteBite Code; first release 0.1.0

Status: accepted

Owner, 2026-11-21, after the hardening round and before packaging
([GEN-124](https://linear.app/gencberke/issue/GEN-124),
[GEN-28](https://linear.app/gencberke/issue/GEN-28)).

1. **Name.** The product is called ByteBite Code, written that way. The
   hammerhead mark and app icon stay.
2. **First release.** The first installable package is version 0.1.0. It is
   built from a clean, pushed `main` and signed with the owner's own stable
   identity.
3. **A clean start.** Leftover worktrees, local branches, scratch files and
   unused tracked files go before packaging, and what the package contains is
   planned item by item in the [release plan](archive/release-0.1.0.md).

Not decided here: the bundle identifier, and how far the rename reaches beyond
what a person sees (crate and binary names, the repository, the documents).

Why: a rename after the first install would move the user's store, so the name
is settled before anything is installed.

## D-59: Readable type and one Appearance system, after Codex Desktop

Status: accepted

Owner, 2026-11-22, after a study of how Codex Desktop reaches its readability
([GEN-196](https://linear.app/gencberke/issue/GEN-196)). Codex was read from
its installed app: system face, a 14px interface size, chat at 14/21px, white
text on a #181818 dark surface, themes that bundle accent, background, text and
contrast, and one translucent-sidebar switch.

1. **Type** ([GEN-197](https://linear.app/gencberke/issue/GEN-197)). The system
   face (SF Pro) replaces Geist as the default; Geist stays a choice. The
   interface size is 14px, so sidebar rows and the conversation share one size;
   prose runs at line height 1.5. Dark-mode reading text sits close to white.
   Appearance offers the face, an interface size (10–16px; amended from 13–16px,
   owner 2026-12-25) and a code size
   (12–14px); every text size derives from them. This replaces D-53's fixed
   four sizes with a base-relative scale.
2. **Composer** ([GEN-198](https://linear.app/gencberke/issue/GEN-198)). The
   pill keeps its shape but is lower; the controls below it lose their capsule
   and sit as plain icon and text, and keep their labels when there is room.
   This revises D-57's capsules.
3. **Transparency and Settings**
   ([GEN-199](https://linear.app/gencberke/issue/GEN-199)). One choice for the
   whole app: Off, Translucent or Liquid Glass, replacing the per-surface
   switches, Amount and Material. Settings opens as a smaller window over the
   app with the app blurred behind it and previews every change live; the rule
   that Settings stays opaque is withdrawn. *Amended, owner 2026-12-25: Settings
   is a tab in the main frame instead of a window over the app.* Large areas use the native window
   material; CSS blur stays on small surfaces.
4. **Themes** ([GEN-200](https://linear.app/gencberke/issue/GEN-200)). A theme
   sets background tone, text and a restrained accent for light and dark:
   Neutral (default), Warm, Cool, Midnight, Forest and Graphite, with a
   Standard/High contrast choice. A slight tone step between the chrome and the
   conversation panel stays and follows one rule in every theme.
5. **Navigation** ([GEN-201](https://linear.app/gencberke/issue/GEN-201)). Back
   and forward buttons beside the sidebar toggle, with ⌘[ and ⌘].

Not changed: the status-bar readouts stay out of M1 (resource use and Keep awake
in M2, the usage dashboard in M3); reading provider usage limits is engine work
of its own, modeled on T3 Code.

Why: the owner found the app harder to read than Codex. Size, face and text
color explain most of the difference, and one Appearance model removes settings
that could not be previewed.

## D-60: No Plan control; the model's own task list sits on the composer

**Amended by the owner 2026-12-17 ([GEN-306](https://linear.app/gencberke/issue/GEN-306)).**
This replaces the December 16 activity-based checklist and the original
prohibition on adding task instructions.

Status: accepted

Owner, 2026-11-22 ([GEN-211](https://linear.app/gencberke/issue/GEN-211)).

1. **No Plan button.** The composer has no Plan toggle, no ⇧⌘P shortcut and no
   `/plan` command. Models already make a short plan of their own for
   multi-step work, so a mode switch adds a choice without adding much.
2. **The task list is the plan.** The running Turn's TurnTasks (Claude Code's
   TodoWrite, Codex's `turn/plan/updated`, other harnesses' equivalents later)
   show in a slim tray on top of the pill composer. Folded, it shows progress
   and the current step; open, it lists every step. No written plan document
   is asked for.
3. **Plan stays in the engine.** Contracts, `interactionMode`, Codex
   `collaborationMode` and Claude's plan permission mode are unchanged and
   unexposed. A Session saved in Plan shows Plan as its permission, and
   choosing any permission sends the default interaction mode with it, which
   leaves Plan.
4. **Ask for real steps.** Give all four providers a brief
   [task reporting instruction](specs/turn-progress.md#asking-for-progress).
   Use the agent's own steps and completion reports. Tool counts, elapsed
   time and Turn lifecycle events cannot stand in for tasks.

This revises D-57's "existing Plan and keyboard actions remain available"; the
provider-native Plan semantics under D-44 still hold where a Session is in Plan.

Why: the owner wants the model's own small roadmap in view while it works, not
a separate mode to remember to switch on.

## D-61: Replies stream without a per-word fade

Status: accepted; the native app adds a soft edge that the steps draw ([D-114](#d-114-a-turn-ends-with-its-files-and-streamed-text-has-a-soft-edge))

Owner, 2026-11-22 ([GEN-193](https://linear.app/gencberke/issue/GEN-193)).

A streaming reply no longer fades its newly arrived text in. The paced reveal
stays: text still advances in steps of about 48 ms rather than in the bursts it
arrives in, and Reduced motion, a hidden window and a reply uncovered after
Settings still show the text at once. Incremental block rendering, settlement,
literal text and Copy are unchanged.

Why: each newly arrived run was an inline span with a 300 ms opacity
transition, and WebKit cannot composite inline spans, so it repainted text on
every frame while a reply streamed. On one release build streaming for 10 s,
turning only that transition off took host, WebContent and WebKit GPU CPU from
40.6% to 16.1% of one core and energy from about 1.97 J to 1.04 J. It was the
largest remaining streaming cost.

## D-62: Daily one-session work is consolidated before M2

Status: accepted

Owner, 2026-11-24, after reviewing the draft
[consolidation plan](archive/pre-m2-chat-runtime-panel-2026-12-07.md). The phase starts now
and M1 acceptance ([GEN-29](https://linear.app/gencberke/issue/GEN-29)) follows
it, because the timeline it accepts would otherwise change afterwards.
Packaging ([GEN-28](https://linear.app/gencberke/issue/GEN-28)) continues
separately.

1. **A provider runtime may outlive its Turn.** Work a provider leaves running
   after a Turn, such as a dev server, stays alive, and the runtime that owns
   it is read while idle. The provider interface is redesigned for that. This
   is the direction for replacing
   [D-31](#d-31-one-provider-runtime-per-turn); D-31 describes the built
   behavior until the runtime spec is accepted.
2. **The provider may continue by itself.** When background work finishes, the
   provider may act on it without a new user message. The Session shows that it
   is waiting for a background command or a subagent while it does. Following
   provider background work ([GEN-71](https://linear.app/gencberke/issue/GEN-71))
   moves from M2 into this phase.
3. **Model, effort and permission changes apply to a live runtime** wherever
   the provider's own clients can change them, instead of requiring a new
   runtime.
4. **The right panel becomes tabs:** Changes, Files and Background tasks. Files
   is a Project file tree with an in-panel file viewer, which moves the tree
   ([GEN-85](https://linear.app/gencberke/issue/GEN-85)) from M3 into this
   phase; composer file mentions stay in M3
   ([D-45](#d-45-project-file-tree-and-composer-file-mentions-are-both-m3)).
5. **A file link in chat opens in the Files tab** at its line, with one action
   to open the external editor. A setting restores opening the editor directly.
6. **A Session inspector popover** is part of the phase.
7. **The timeline follows two more of the 2026-11-23 proposals:** the
   left-aligned "Worked for" Turn line with the Turn's changes folded into one
   line, and tables on the canvas instead of in a well. New fixtures are drawn
   for them and become the approved baseline when the owner accepts them.

Left open, each waiting for evidence rather than for a choice: whether the
client history layer is simplified, how long a quiet runtime is kept, and
whether one background task can be stopped on its own.

Amended by the owner on 2026-11-24, on seeing the drawings: background tasks
get no strip above the composer and, for now, no tab in the right panel (point
4). The Session popover lists them with their Stop, the sidebar marks the
Session, and the conversation carries their row and a line when one ends. The
right panel's tabs are what is open: Changes, Files and one tab per opened
file, after the Codex desktop app, which the owner named as the reference for
the panel and the popover. He accepted the drawn set (`7c427ac`) for now, to be
revised later if needed.

Why: the owner wants one-session work to be a pleasure to use before several
Sessions are built on top of it, and wants it researched thoroughly rather than
trimmed.

## D-63: Live runs with Claude Haiku 5.5 and GPT-6 Luna at medium need no further permission

Status: accepted

Owner, 2026-11-24. An agent may run real provider Turns with Claude Haiku 5.5
at medium effort and GPT-6 Luna at medium effort whenever its work calls for
one, for research and for live checks, without asking each time. The
authorization is standing and has no count limit.

Any other model or effort still needs the owner's word. Live runs stay out of
the default checks, and this does not change when native test windows may open
over the owner's work ([D-48](#d-48-agents-carry-work-to-the-end-the-owner-tries-the-app)).

## D-64: A provider runtime outlives its Turn

Status: accepted

Carries out [D-62](#d-62-daily-one-session-work-is-consolidated-before-m2),
in which the owner decided on 2026-11-24 that a runtime may outlive its Turn,
and replaces [D-31](#d-31-one-provider-runtime-per-turn). The
[runtime spec](specs/provider-runtime-lifetime.md) holds the rules. Points 1,
2 and 4 are built for one runtime per Session (`6a89daa`); point 3 follows T3
Code under D-50 and is not built yet.

1. A provider runtime stays after its Turn and takes the Session's next Turn.
   It is closed when it has been quiet for a set time, when too many quiet
   runtimes exist, when it no longer matches what a new launch would use, when
   its Session is deleted, and on Quit.
2. A runtime whose Session has a running background task or a pending Request
   is never closed for being idle.
3. One Codex runtime serves the Sessions of a provider instance; a Claude Code
   runtime serves one Session.
4. Restarting and following up are no longer one path: a follow-up may use the
   live runtime or resume on a new one, and both are tested.

Costs: idle memory (about 150 MiB for the Codex runtime and about 275 MiB for
each Claude Code runtime, measured on 2026-11-24), a second continuation path,
and owned-runtime records that live as long as their process. Gain: about 2.5
seconds per message for Codex and about half a second for Claude Code, and
work the agent started survives its Turn.

Decided by the owner on 2026-11-24: a quiet runtime is kept 30 minutes, and at
most 5 quiet Claude Code runtimes are kept, the least recently used closing
first.

Decided by the owner on 2026-11-24 for background tasks and continuation:
Stop interrupts the active Turn. Background tasks keep running until they end
or the user stops them individually. If Claude has already begun a continuation
while another Session is working in the same workspace, the app lets it run
and shows it as active. The same-day amendment to D-30 extends shared-folder
concurrency to user-started Turns as well.

## D-65: Switch and create local branches from the composer

Status: accepted

The owner asked on 2026-11-25 ([GEN-263](https://linear.app/gencberke/issue/GEN-263))
for the branch label under the composer to open a branch list in New session
and in an open Session, and chose the first slice: switch to a local branch,
or create a new branch from HEAD and switch to it. This moves part of
inventory G1 ("branch management") from Later to Keep. The
[branch switching spec](specs/branch-switching.md) holds the rules; T3 Code is
the default for the rest (D-50).

1. In New session the switch happens when the first message is sent, not on
   pick; a refusal keeps the draft unsent.
2. Other Sessions working in the same folder (D-30) do not block a switch: the
   app names them and asks first.
3. The Session's own working Turn does block it.
4. Remote branches, pull request checkout and worktrees stay later (GEN-74).

## D-66: Retire Liquid Glass and keep three transparency levels

Status: accepted

Owner, 2026-11-25, amending D-59 item 3 after quiet-desktop and active-motion GPU
ablation measurements on Apple M2 (`artifacts/measure-matrix/2026-11-25T13-07-58.546Z`).

1. **Retire Liquid Glass (`NSGlassEffectView`).** Full-window Liquid Glass held
   38–48.5% median device GPU at rest and 46–51% while working or streaming even
   with its working animations suppressed and with CSS `backdrop-filter` removed,
   while `NSVisualEffectView` (`Effect::Sidebar`) returned to 0–1% GPU at rest,
   9% while streaming, and 13% during active working animations in Full motion.
2. **Transparency levels: Off, 40%, 60%, 80%.** Settings offers `Off`, `40%`
   (`medium`), `60%` (`high`) and `80%` (`max`) over the single native sidebar
   material (`Effect::Sidebar`). Owner, 2026-11-25: the first `20%` (`low`)
   level showed too little to be useful and was replaced by `80%`; a saved
   `low` decodes to `medium`. Levels change only CSS surface opacity tokens
   (`--translucent-sidebar`, `--translucent-conversation`, `--translucent-composer`),
   keeping the conversation panel more opaque than the chrome for contrast and
   keeping the native window backing intact when stepping between levels.
   *Amended, owner 2026-12-25: offer `20%` (`low`) again, and add `30%`
   (`mediumLow`).* The first one went in the same change that corrected the conversation's
   layer (`857020dd`). Until then the conversation let about 2% of the desktop
   through at 20%; it now lets 12% through. A saved `low` keeps its meaning.
   30% sits between that and 40% for a busy desktop, and lets 18% through.
   *Proposed 2026-12-25, pending owner review: add `10%` (`min`).* Windows shows the
   desktop without blur, so sharp text behind the window still competes at 20%.
   The conversation lets 6% through.
   *Proposed 2026-12-26, pending owner review: on Windows only, offer `20%`, `40%`,
   `60%` and `80%`, each letting through a quarter of the amount it names.* Without
   blur even 10% was too much there. The chrome lets 5%, 10%, 15% and 20% through and
   the conversation 3%, 6%, 9% and 12%. A saved `min` shows as `20%` and a saved
   `mediumLow` as `40%`; the stored value stays. macOS is unchanged.
   *Accepted 2026-12-27.* Offer the Windows levels on Linux. The owner retained
   the optional upper levels despite the lower contrast against bright windows.
   Where the compositor blurs the desktop (KWin on Wayland) a level lets about five
   eighths of its named amount through; elsewhere a quarter, as on Windows.
3. **Migration.** Saved `translucent` and `liquidGlass` values decode to `medium`
   (40%), matching the prior tuned opacity without regressing readability.

Why: lightweight, low-GPU daily use outweighs the Liquid Glass visual effect, and
CSS alpha levels over `NSVisualEffectView` preserve transparency customization at
zero extra GPU cost.

## D-67: Codex's icon family replaces Lucide

Status: accepted

Amended by [D-104](#d-104-state-marks-are-filled) for state marks.

Owner, 2026-11-25 (GEN-265), after comparing every icon of the app with Codex's.

1. **Source.** The app's icons are the glyphs of Codex's public icon set,
   `@openai/apps-sdk-ui` 0.2.2 (MIT). The installed Codex app carries every
   glyph of that set. The glyphs are copied into `components/ui/icons.tsx`, the
   one place components import icons from; the package itself is not a
   dependency, because it brings its own component library with it. Codex's
   icons outside the public set are not used.
2. **Mapping by role.** Each role keeps one icon across the app, such as New
   session, a tool line's kind, a session state or a menu action. Two things
   that shared an icon by accident now differ: forking a session uses `BranchAlt`,
   and a linked worktree uses Lucide's `FolderGit2` everywhere, in the sidebar
   row too. Refresh is one icon (`ArrowRotateCw`), and Mark as read and Mark as
   unread share one envelope. The access modes are Ask `HandRaised`, Edits
   `EditPencil`, Auto `ShieldCheck` and Full access `ExclamationMarkCircle`, as
   Codex marks full access. An approval request and a session waiting for
   approval use `ShieldKey`. Creating a branch and initializing Git use
   `Branch`. A speedometer marks the resource readout and a funnel the
   sidebar's view filter. An unavailable attachment keeps its kind's icon,
   since its dashed edge and title already say it is unavailable.
3. **Kept from Lucide.** The loading ring inside `Spinner`, line wrap, keep
   awake and the linked worktree have no counterpart and stay Lucide icons
   behind the same module.
4. **Size.** The control and role scale is unchanged. Measured inside the same
   box, the new glyphs are within a pixel of Lucide's at 16px, except the
   checkmark and the plain chevrons; `CheckLg` and the `Md` chevrons are used
   for those. The Stop square inside the round send button takes the arrow's
   20px box.

Why: the owner prefers Codex's icons, and one family taken from one place keeps
the app consistent while tokens, primitives and the system typeface stay as
they are.

## D-68: The ocean scene replaces the Turn sketch behind New session

Status: accepted

Owner, 2026-11-26, from the look pass's fixtures (GEN-272); amends D-57's New
session canvas. Plan: [ByteBite's ASCII identity](plans/ascii-character-family.md).

1. **The scene.** New session's background is the ocean seen from above, drawn
   in characters on one canvas (`components/brand/scene-backdrop.tsx`): water
   light in `--ocean-water` at the `medium` density, and the crew and ByteBite
   swimming in the monochrome ink. It replaces the glow, the dot grid and the
   Turn sketch; ByteBite swims where the sketch stood. The canvas is for the
   scene alone.
2. **Quiet around the work.** The scene keeps a quiet zone around the greeting
   and the composer, measured from their layout, so nothing swims under text.
3. **Moving at 8 frames a second.** The scene starts from one of a few
   composed moments per visit and moves at 8 frames a second, the owner's go
   on 2026-11-26 after the release measurement (plan, step 3: +3.7% of one
   core over the still scene, idle). It follows the Motion setting and rests
   on its last frame while motion is reduced, the window is hidden or
   unfocused, or the canvas is off screen. It is the one decorative motion
   the style guide allows.
4. **Color.** The water's light, `--ocean-water`, is used by the scene alone
   and follows the color theme (owner, 2026-11-26): the text color in Neutral,
   Warm and Graphite; blue in Cool and Midnight; green in Forest. The hued
   themes are a second identity exception to "color is for state".
5. **Fallback.** Where WebGL 2 is missing or its context cannot be restored,
   the D-57 glow and dot grid show instead.

Why: the owner wanted ByteBite's world behind the empty session rather than a
picture of it. A still scene costs one draw per resize or theme change;
moving at 8 frames a second was measured small enough to keep.

## D-69: Track delivery packages in Linear

Status: accepted

Owner, 2026-11-28. Per-change issues made the board harder to follow and
consumed workspace capacity. Keep M2 and M3 in Backlog as delivery packages.
Use the package checklist for small work and sub-issues for work that needs
independent tracking. Keep earlier M1 delivery and acceptance records
retrievable. An optional personal journal is for dated recollection and is
consulted when a dated observation is relevant.

The [Linear issue policy](workflows/tracking.md#where-work-belongs) owns intake and consolidation.
[Task tracking](workflows/tracking.md), real-app evidence and visible acceptance
apply to package delivery.

## D-70: Antigravity starts before the remaining M2 packages

Status: accepted; OpenCode's unscheduled state superseded by D-71 on 2026-12-06

Owner, 2026-11-30. M1 acceptance closed on 2026-11-29, so D-9's condition for
adding Antigravity is met. The Antigravity provider
([GEN-287](https://linear.app/gencberke/issue/GEN-287)) is built before the
remaining M2 packages. It uses the Agent Client Protocol through a
provider-neutral ACP client in its own crate, which OpenCode can reuse; the
installed OpenCode 2.4.2 also offers `opencode acp`, not yet probed.
Antigravity's own `auto` mode is not offered in the first slice, as with
Claude's Auto (D-44). OpenCode stays unscheduled until the owner asks for it.
The [Antigravity spec](specs/antigravity.md) owns the behavior.

## D-71: M2 scope and choices settled at its start

Status: accepted

Owner, 2026-12-06, while planning M2 with the agent. The
[roadmap](roadmap.md#m2-delivery-order) holds the resulting order.

1. **Child work on another provider shows in the same chat.** An agent can
   hand work to a child running on any supported provider and model, and the
   user follows that child in the parent's conversation. It must be at least as
   efficient and as reliable as the provider's own subagents. The agent
   proposed, and the owner did not object to, four measures: only the brief
   leaves the parent's context and only the result enters it; several children
   run at once; a child's approval shows in the parent's chat; no result is
   lost or delivered twice across a restart, and Stop reaches the children.
   This sharpens delegation (O14); it adds no new inventory row.
2. **An agent may address any Session.** No creator-only limit, as in T3 Code.
   A Session an agent starts cannot have a wider permission level than the
   agent's own; that is T3 Code's rule (D-50), not an owner choice.
3. **The app does not restrict which worktree a user removes with a Session.**
   Removal stays the user's explicit choice when deleting the Session. The
   agent's reading, stated to the owner the same day: the app says when
   uncommitted changes would be lost instead of refusing.
4. **Keep awake starts Off.**
5. **Idle compaction is tried on Codex, Claude Code and Antigravity**, not on
   Claude Code alone. ([D-97](#d-97-idle-sessions-compact-while-the-user-is-away) adds OpenCode.)
6. **The slash menu offers the provider's own commands, not only Skills.** The
   list comes from the running provider so it stays current. The app adds no
   commands of its own for now, which moves R8 out of M2, and there is no Plan
   command (D-60 stands).
7. **Antigravity is in scope for every M2 capability.** OpenCode joins M2 if it
   adds little complexity; D-70's "unscheduled" no longer holds
   ([GEN-302](https://linear.app/gencberke/issue/GEN-302)). D-74 makes
   OpenCode's place in M2 firm.
8. **The macOS logout trade-off is accepted.** While the app shuts down after
   a Quit, a macOS logout or restart is cancelled once
   ([window close](specs/window-close-and-quit.md)).
9. **Antigravity usage limits may be shown.** The owner considers it fine for a
   personal app; it belongs to the later usage and Settings revision
   ([GEN-299](https://linear.app/gencberke/issue/GEN-299)).

Left open here and settled the same day by D-72: how an agent reaches the
app. The owner disliked MCP as an inefficient kind of tool, so the interface
was chosen after its cost was measured
([GEN-300](https://linear.app/gencberke/issue/GEN-300)).

## D-72: Agents reach the app through one local endpoint for every provider

Status: accepted

Owner, 2026-12-06, after the measurements for
[GEN-300](https://linear.app/gencberke/issue/GEN-300). The agent had proposed
a different door per provider: Claude Code over its own stdio channel, Codex
through dynamic tools, and a stdio bridge for the rest. The owner prefers one
place to manage, as T3 Code has, over a mechanism per provider that could each
break in its own way. This settles the open question D-71 left.

The app serves one set of operations from one local MCP endpoint on the
loopback interface. Every provider connects to that endpoint and presents a
credential bound to its Session. The only per-provider part is how the address
and credential are handed over when the conversation opens. The
[findings](reference/m2-agent-interface-findings.md) show Claude Code, Codex,
Antigravity and OpenCode all connecting to such an endpoint, and what each
needs: Codex a pre-approval setting for the server's tools, Claude Code a
raised tool timeout for calls longer than 60 seconds, and Antigravity calls
shorter than three minutes. The channel-based routes stay recorded there as
alternatives, not as the plan.

## D-73: Live Antigravity runs use Gemini 4 Hydrogen at medium

Status: accepted

Owner, 2026-12-06, asked which model the M2 research may use on Antigravity.
An agent may run real Antigravity Turns with Gemini 4 Hydrogen at medium for
research and live checks, as [D-63](#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission)
allows for Claude Haiku 5.5 and GPT-6 Luna. Any other Antigravity model or
effort still needs the owner's word.

## D-74: OpenCode is in M2 over ACP, asking in Manual

Status: accepted; asking in Manual superseded by D-76

Owner, 2026-12-06, answering the three questions of the
[OpenCode spec](specs/opencode.md#owner-decisions): "tamam hepsi kabul. m2'ye
opencode'u da dahil ediyoruz." OpenCode is an M2 provider without D-71's
condition ([GEN-302](https://linear.app/gencberke/issue/GEN-302)). The app
drives it through `opencode acp` on the shared ACP client rather than T3
Code's HTTP API of `opencode serve` (a departure from D-50). In Manual the app
passes ask-before-edit and ask-before-command rules to the process it launches
through `OPENCODE_CONFIG_CONTENT` and writes nothing to the user's settings.
Model ids come from `opencode models`, and a model offers effort only after a
first Session has reported its values.

## D-75: Fixtures show today's design

Status: accepted

Updated 2026-12-25. D-96 supersedes conflicting preview and owner review rules.

Owner, 2026-12-07 ([GEN-307](https://linear.app/gencberke/issue/GEN-307)): a
fixture that shows an older design of something the app has today misleads
comparison and review, so every fixture shows today's design. A part that
another fixture embeds comes from one shared demo composed as the screens do,
and when a revision replaces a design its old fixtures move onto it or retire
in the same change ([UI composite](workflows/ui-composite.md), step 6). The
owner approved retiring the superseded fixtures: the pill composer and its New
session, the 2026-11-23 fullness proposal, the side panel's tool list, the
Turn changes card, the historical Turn, boundary and Revert previews kept by
D-43, the rejected brand drawings for New session and the empty Projects
section, and states that became duplicates. Designs for work not built yet
stay, marked as planned. The checkpoint's commit pins keep every retired
picture.

## D-76: OpenCode offers only Full access, and Stop closes its process

**Amended 2026-12-16 by the owner ([GEN-306](https://linear.app/gencberke/issue/GEN-306)).**
OpenCode also offers Manual. Full access still answers permission requests
automatically. Questions still wait for user input. The process and child
Stop decision stands. See [runtime modes](specs/opencode.md#runtime-modes).

Status: accepted

Owner, 2026-12-07 ([GEN-302](https://linear.app/gencberke/issue/GEN-302)),
after the build showed what Manual cost: "For OpenCode one permission mode is
enough; if it is Full access let it be full", and "Our app need not show Plan
mode." This replaces D-74's asking in Manual (the spec's owner decision 2) and
the decisions built on it.

- OpenCode offers one runtime mode, Full access, and no Plan. The app launches
  `opencode acp` without `OPENCODE_CONFIG_CONTENT`, reads none of the user's
  rules and keeps one runtime reuse key; OpenCode's own policy and the user's
  rules apply, and the adapter answers a request that still arrives with
  Allow once. Questions still wait for the user. A Session or draft stored in
  a mode its provider no longer offers continues in the provider's default
  modes, so an OpenCode Session saved in Manual, Accept edits or Plan
  continues in Full access. Delegating to OpenCode from a narrower Session is
  refused as widening, as for any provider.
- Stop reaches OpenCode's children. OpenCode's own cancel ends the prompt but
  not a child, so a Stop while children work closes the `opencode acp`
  process; the children settle Interrupted and the next Turn reopens the
  conversation with `session/load`. The owner chose this over leaving the
  children running.
- A child still working after its Turn is carried by a background task of
  kind `agent`, so neither the 30-minute quiet limit nor the cap on quiet
  runtimes closes its runtime. Stopping that task closes the process the same
  way.
- The OpenCode mark is dimmed: the owner found it heavy beside the others.

## D-77: Delegated tasks keep their own tools, one level and the Session's own views

Status: accepted

Owner, 2026-12-07 ([GEN-69](https://linear.app/gencberke/issue/GEN-69)),
answering the six questions of the
[delegation spec](specs/session-delegation.md):

- The tools that follow and cancel a delegated task stay apart from the
  Session tools, as in T3 Code.
- A delegated child cannot delegate at first: one level.
- A child is shown inside its parent Session, in the Session details and the
  right panel; it is not listed outside the Session. A later hover preview on
  a sidebar row may mention it.
- Archiving a parent whose child still works offers three choices: archive
  when it ends, stop it and archive, or cancel.
- A child that ends or fails sends no notification, because its result
  reaches the parent; a child waiting for an approval or an answer notifies
  and opens the parent.
- A child cut by an unexpected restart is seen inside the Session, with no
  separate alert.

The limit of eight running tasks in one tree is the lead's default, not an
owner choice. The spec holds what is built and what is missing.

Owner, 2026-12-08, answering the spec's question 7: a parent's agent may
give the permission its child asks for. The lead's rule, built: it allows
an approval once (never a lasting or wider grant) only while its own Turn
is at full access outside Plan, never more than it could do itself; in a
narrower mode the Request stays the user's.

## D-78: No Compact or Keep choice on the composer

Status: accepted; its notice variant and default trigger are superseded by [D-97](#d-97-idle-sessions-compact-while-the-user-is-away)

Owner, 2026-12-08 ([GEN-73](https://linear.app/gencberke/issue/GEN-73)): the
composer offers no Compact/Keep choice before a Send. T3 Code shows one beside
Send on a stale Claude Session and renames Send "Compact and send"; this
departs from it because "a stale conversation gets compacted by idle
compaction either way, so a per-send control is not needed."

- Send's label and tooltip do not change on a stale Session.
- The [compaction spec](specs/idle-compaction.md) has no Keep state and
  `SendMessage` no `compactFirst`; with the setting on When you return, a
  stale Session over the floor always compacts before the message.
- The user learns why the message waits from what already shows: the message
  queued behind the running compaction in the queue tray, and the notice
  "Context compacted before sending". No new surface is added.
- The user who wants the full history keeps it with the setting "Compact idle
  sessions" set to Never. (Send now on the queued message, which skipped one
  compaction, was removed on the owner's decision of 2026-12-08: a running
  compaction finishes, and the message waits for it.)
- The pending `composer/compact-choice` fixture is removed. The owner also
  chose variant A of the compaction notice (`session-timeline/compaction-notice:noticeA`).

## D-79: A child's events are pushed into the parent's working Turn

Status: accepted

Owner, 2026-12-08 ([GEN-69](https://linear.app/gencberke/issue/GEN-69)):
communication with a delegated child on another provider must be at least
as efficient and performant as Claude Code's or Codex's with their own
subagents (the bar of D-71, restated as the goal of this flow). A result
that waits for the parent's Turn to end does not meet it. The
[subagent flow findings](reference/m2-subagent-flow-findings.md) hold the
evidence, the design and its slices; the owner accepted their
recommendations the same day:

- **Pushed mid-Turn on every provider.** A child's result reaches a working
  parent at its next step without cancelling a running tool: Codex
  `turn/steer`, OpenCode `_session/steering`, Claude Code a `next` frame,
  Antigravity a second `session/prompt`, each verified live. The order is
  read (`task_wait`), pushed, pointed at in the app's next tool reply, then
  the queued delivery Turn.
- **How it looks.** To the model a marked message that is not the user's;
  in the chat the child's line for each event (started, asked, answered,
  ended) inside the Turn working at that moment, with no message bubble.
- **A child's Request is pushed the same way**, replacing the answer of
  2026-12-08 that its notice is never steered.
- **The wait's length is per provider**, up to about four minutes,
  replacing D-72's 50 s everywhere.
- **One fixed line precedes a child's brief**, telling it that another
  agent reads its final message as the report. The brief itself still
  reaches the child exactly as sent.
- **Claude Code's pushed message stays marked synthetic**, and a child's
  question is worded so that answering it is the agent's own task.
- **Once.** Never twice in one Turn; after a crash between a push and the
  provider's answer the result is repeated once, labelled as a possible
  repeat.

The [session delegation spec](specs/session-delegation.md) is revised slice
by slice as these are built; until then its provider table understates what
Claude Code, Antigravity and OpenCode accept.

Refined the same day, after the owner asked that a push never break into
what the agent is doing and that it match each provider's own subagent
result, and proposed that an agent know where it runs:

- **Codex takes the push by `thread/inject_items`**, as its own
  `<subagent_notification>`, not `turn/steer`, which was measured to cut
  the response being written.
- **The place of a result follows the agent's own choice**: `delegate`
  with `wait` returns it in the call; a child left in the background is
  pushed; a long pushed result is shortened, and whole when asked for.
- **What an agent is told about its role** replaces the fixed line before
  a child's brief: a short text per role, given with the endpoint's
  `initialize` answer and, on Antigravity, with its system prompt. The
  user's steer on Claude Code and OpenCode stayed off until
  [D-83](#d-83-the-users-steer-is-offered-on-every-provider).
- **The push is built on all four providers** as of that day, Antigravity
  last: its second prompt is refused while a Request is open, and the
  entry then waits for the delivery Turn. The spec's provider table holds
  them. The capability that offers the user's steer was off on Antigravity
  as well, until D-83.
- **A child's Request is pushed** as decided, with the Request itself in
  the notice so the agent answers in one call. A push does not count as
  read: `task_wait` still returns the Request, since an agent that waits
  before it reads the push would otherwise hold its own child.
- **What the chat shows of a child's events** (owner, 2026-12-08, variant C
  of three): a line only for what the parent's agent received, in the work
  where it received it: a child's report on one line and its end line. A
  Request leaves no line beside the child's row and its card. This replaces
  "the child's line for each event" above.
- **The further steps accepted with the findings are built** on the engine:
  a message to one's own child whose task ended starts a new task there
  with the child's context kept, and a running child's message to its
  parent rides the push as the app's own text naming the task.
- **A child may always message its parent** (owner, 2026-12-08): the
  permission ceiling on `send_message` does not hold for a delegated
  child's message to the parent that delegated it, whatever their levels.

## D-80: Stabilize M2 before starting M3

Status: accepted

Owner, 2026-12-12. Revisit existing designs with the owner and address
reliability and performance of the assembled M2 experience before adding
M3 capabilities. Start with the development documentation and working
agreements. The [roadmap](roadmap.md#stabilization-before-m3) defines the
boundary. Individual backlog items, new designs and release actions still
need their own scope.

Owner, 2026-12-19. Keep the large-output memory target
([GEN-35](https://linear.app/gencberke/issue/GEN-35)) and Settings dismissal
target ([GEN-225](https://linear.app/gencberke/issue/GEN-225)) open for
follow-up. Neither is a prerequisite for starting M3.

## D-81: Delegate in small batches and review the whole experience

Status: accepted

Owner, 2026-12-12. The lead can organize help within assigned scope. Keep
roles stable and model choice flexible. Prefer direct work for simple fixes
and small batches to large groups. Product Design owns the journey. QA
investigates reliability, performance and avoidable subscription usage.
Use [independent checks](working-agreement.md#roles-and-delegation) for
critical risks and audit the assembled app and fixtures before M3.

Each durable rule has one home. Specs describe intended behavior and its
decision status. Code, test evidence and Linear answer separate delivery
questions. See [spec maintenance](workflows/spec.md).

## D-82: Keep tasks with their Turn and requests with the composer

2026-12-13 · Owner, [GEN-310](https://linear.app/gencberke/issue/GEN-310).
The composer keeps the model name as space narrows. Questions, approvals and
queued messages use one tray. Live tasks follow the latest message and saved
tasks fold with the work. The [checkpoint](design/ui-implementation-checkpoint.md)
pins these and the related panel, archive, Usage and Activity choices. Settings
remains open. These decisions supersede the earlier task dock and card age
rules in those states.

## D-83: The user's steer is offered on every provider

2026-12-14 · Owner, [GEN-320](https://linear.app/gencberke/issue/GEN-320).
The user's own steer from the composer is supported on Claude Code,
Antigravity and OpenCode as on Codex. This ends the hold of 2026-12-08
recorded under [D-79](#d-79-a-childs-events-are-pushed-into-the-parents-working-turn)
and the scope note of [GEN-292](https://linear.app/gencberke/issue/GEN-292).
Each adapter already took the app's own input into a working Turn by its
provider's route (a `next` frame, a second prompt, `_session/steering`); the
`steering` capability now offers that route to the user as well. A Turn in
Plan, a compaction, a message with attachments and an OpenCode agent that
advertises no steering still queue, and the row says why
([Steer an active Turn](specs/session-continuation.md#steer-an-active-turn)).
Where a provider or state has no native route, or one steer still waits to
be read, a steer queue of the app's own is a possible second step with its
own scope ([GEN-322](https://linear.app/gencberke/issue/GEN-322)).

## D-84: ByteBite Code and the public preview

Status: accepted

2026-12-15 · Owner, [GEN-325](https://linear.app/gencberke/issue/GEN-325).
Extending [D-58](#d-58-the-app-ships-as-bytebite-code-first-release-010),
use ByteBite Code in the app and documentation, `bytebite-code` in package
and executable names, and `BYTEBITE_CODE` in test environment variables.
Keep existing application identifiers and storage keys so upgrades retain
user data. Historical records and captured migration fixtures keep their
original names.

Use the existing repository and the MIT license for the project's own
work. Keep the repository private until the Windows port is ready and the
owner approves publication. Review the history, local paths, agent permissions
and [Claude Code distribution decision](#d-44-claude-code-integration-modes-and-sign-in)
before changing visibility.

## D-85: Group Settings by task and keep Provider updates in reach

Status: accepted, amended by [D-100](#d-100-settings-uses-one-control-per-kind-and-a-page-per-area)

2026-12-15 · Owner, [GEN-299](https://linear.app/gencberke/issue/GEN-299)
and [GEN-323](https://linear.app/gencberke/issue/GEN-323). Use B at
`5c90b93d`, with the current page's sections below the page list. Give
Sessions, Transcript and Archive their own pages. Prefer menus for choices
and switches for binary settings. See [Settings](design/surfaces.md).

Extend D-54 by keeping Provider updates beside Settings even when no update
is known. A dot signals availability. Refresh requests release information
once, including when automatic checks are off. Only an explicit update action
may run an installer. Providers should help people install a missing CLI and
check it again.

On 2026-12-15 the owner accepted the connected Settings B, Providers setup
and Provider updates designs shown at `c9f2e78e`.

## D-86: Windows is a separate phase on the same codebase

Status: accepted

Owner, 2026-12-13. Windows support is a separate phase beside M1 to M3.
The [Windows plan](plans/windows-phase.md) records the original proposal.
Windows and macOS share one codebase and the phase leaves the
[stabilization order](roadmap.md#stabilization-before-m3) intact.

Owner, 2026-12-26. Maintain three desktop platforms together from that
codebase. Include Linux alongside macOS and Windows in design, change
review and verification planning. Follow [platform maintenance](workflows/platform-maintenance.md)
and track [package and upgrade evidence](platforms.md) separately per target.

## D-87: The high-contrast hammerhead icon

Status: accepted

2026-12-17 · Owner, [GEN-339](https://linear.app/gencberke/issue/GEN-339).
Use Akıntı, option 2 (high contrast), in place of the Solid icon from D-57.
The hammerhead turns toward the viewer under broken surface light. The bright
head and fins keep the animal legible at Dock size. The fine character texture
echoes the ocean in New session. This choice covers the icon artwork only.
The Turn sketch and the ocean scene keep their own drawing system.

## D-88: The first run opens beside the ocean scene

Status: accepted

2026-12-22 · Owner, [GEN-355](https://linear.app/gencberke/issue/GEN-355).
The first run shows New session's ocean scene (D-68) in place of the still
hammerhead. Of two layouts drawn at `0c951e25`, the owner chose B: the steps in
a column on the left, the ocean open on the right through all of them. The
[surface](design/surfaces.md#first-run) holds the details. The owner
accepted the built screens at `baf6cffe` the same day.

## D-89: Keep recent project recaps visible while asking questions

Status: superseded by D-101

2026-12-22 · Owner, [GEN-356](https://linear.app/gencberke/issue/GEN-356).
The owner accepted the first Dashboard design.
Project cards stay above one clearable chat so a reply never replaces the
overview. Session status and usage remain together below. Acceptance covers
the preview only.

## D-90: Let the owner schedule recaps and address one Session

Status: superseded by D-101

2026-12-22 · Owner, [GEN-356](https://linear.app/gencberke/issue/GEN-356).
Settings controls automatic Dashboard refresh and its interval. Offer 5, 10,
20 or 30 minutes, 1, 3 or 5 hours and daily. When the owner explicitly chooses
a target Session and asks to write and send, the model may generate and
deliver one message without further confirmation.

## D-91: Keep explanatory visuals local to the reply

Status: accepted

2026-12-22 · Owner, [GEN-357](https://linear.app/gencberke/issue/GEN-357).
The owner chose limited local HTML interactions, disclosures, tabs, charts
and safe calculations. Avoid a browser download. Load diagram and formula
dependencies on demand and measure them. Use rich presentation only when
it makes the answer easier to understand. The [reply contract](specs/visual-replies.md)
records the format, boundaries and asset cost. The owner also approved lazy
highlight.js after the native syntax trial and made the [conversation quality
principles](product.md#everyday-conversation-quality) a standing standard.
Visual acceptance is separate.

## D-92: Run linked HTML pages in the reply

Status: accepted

2026-12-23 · Owner, [GEN-363](https://linear.app/gencberke/issue/GEN-363).
Extends [D-91](#d-91-keep-explanatory-visuals-local-to-the-reply), which left
executable pages out. An agent's link to a self-contained workspace page shows
it live in the conversation. The owner rejected a first version that opened it
only in a separate window: everything should be visible in the chat. It must
also be cheap in performance, efficiency, resource use and model quota, so there
is no new tool, second model request or browser download, and a page runs only
near the visible part of the conversation. The
[contract](specs/visual-replies.md#linked-pages) records the isolation and why
only macOS offers it.

## D-93: Choose a Dashboard layout in Settings

Status: superseded by D-94, then D-101

2026-12-23 · Owner, [GEN-356](https://linear.app/gencberke/issue/GEN-356).
Keep all three arrangements from the interactive comparison. A user can
prioritize pending decisions or reserve more space for reading and chat
without losing the overview as an option. Expose the layout and Focus in
Settings → Dashboard. App acceptance is separate.

## D-94: Use two chat-first Dashboard layouts

Status: superseded by D-101

2026-12-23 · Owner, [GEN-356](https://linear.app/gencberke/issue/GEN-356).
Supersedes [D-93](#d-93-choose-a-dashboard-layout-in-settings). The owner
found the three layouts laborious and repetitive and wanted the conversation
in front. Overview joins Balanced and Priorities. Reading & chat keeps one full
recap beside the chat. A separate Focus mode is gone because a recap opens
inside the conversation. Usage stays visible and folds in both layouts, since
hiding it behind a button lost the sense of a dashboard.
App acceptance is separate.

## D-95: ByteBite Code owns product decisions

Status: accepted

Owner, 2026-12-25, [GEN-379](https://linear.app/gencberke/issue/GEN-379).
The [product](product.md) and [decision boundaries](working-agreement.md#owner-decisions-and-agent-decisions)
guide new choices. T3 Code is a research source. Behavior already adopted
under D-50 stands until explicitly changed. Use ByteBite Code's own style
guide and approved surfaces. D-53's visual choices stand without requiring
upstream design research. Preserve the history of adapted work.

The main session owns integration. Assign help by task without a fixed
role or model roster. Keep [independent design and QA](working-agreement.md#when-to-delegate)
for the risks in D-81.

## D-96: Preview new designs and reserve review for owner decisions

Status: accepted

Owner, 2026-12-25, [GEN-379](https://linear.app/gencberke/issue/GEN-379).
Preview new visual directions before integration. Keep approved references
and useful reusable states. Temporary proposals can retire after review and
dependency checks. Existing design corrections close on matching app proof
and the applicable independent checks. Only outstanding owner choices go
to [review](workflows/tracking.md#issues-with-visible-ui). Beta can precede
final acceptance. Stable review covers only the named candidate and listed
decisions. Existing safety, independent review and test rules still apply.

## D-97: Idle Sessions compact while the user is away

Status: accepted

Owner, 2026-12-25, [GEN-73](https://linear.app/gencberke/issue/GEN-73):
compacting when the user returns still makes them wait, so an idle Session
must compact while they are away, before its prompt cache expires. The
compaction notice also needed a better look.

The owner chose all four providers: Claude Code, Codex, Antigravity and
OpenCode. The lead's choices: this is the default; the [moments](specs/idle-compaction.md#prompt-cache-lifetimes)
follow each provider's reported or measured cache lifetime. When you return
stays as a choice and as the fallback after a missed moment. The cost is one
compaction for an idle Session over 200,000 tokens even if the user never
returns to it. The owner accepted that cost over a rule that guesses who
returns, and set the moments: 50 idle minutes on Claude Code, 20 on the others. The notice takes the divider already used inside a Turn; its
visual acceptance is separate.

## D-98: New session offers five scenes

Status: accepted; the owner accepted the redrawn scenes on 2026-12-26

Owner, 2026-12-25, extending D-68: friends liked the ocean, so Appearance
offers more scenes in the same drawing style, and later lets users add their own.

1. **The scenes.** Settings → Scene → New session scene: Ocean (the
   default, unchanged), Orbit, Koi pond, Meadow and Migration. First run keeps
   the ocean (D-88). D-68's quiet zone, frame rate, rest rules, color and
   fallback hold for every scene.
2. **A scene is data.** One engine (`components/brand/scene-*.ts`) draws a JSON
   file from `components/brand/scenes/`: shapes, a cast with courses, and one of
   the engine's fields. Nothing in a file runs, and the reader names what is
   wrong in one. A new kind of field is app code.
3. **Tones.** A shape may shade parts of itself, such as stripes, a visor or
   a planet's bands, because shading by depth alone made new figures read as blobs.
   A soft figure has no outline. The owner found the first drawings childish
   (2026-12-26), so the scenes show nature and real machines in true
   proportions: no mascots, faces or toys.
4. **Scenes of the user's own.** Appearance copies a prompt that carries the
   whole format and an example, for any coding agent. The agent writes a JSON
   file into `scenes/` in the application's data folder. The app reads the
   folder at start, when New session or Settings appears and when the window
   gets focus; each good file joins the list and each wrong one is explained
   there. The host passes on at most 50 ordinary files of up to 256 KB each,
   from that folder alone, and the renderer checks them. The choice is saved by
   file name. The ocean stands in while the file is missing or wrong.
5. **Choices (owner, 2026-12-26).** Settings → Scene also offers None, which
   leaves New session plain and starts no canvas; Scene movement (Still, Slow,
   Normal, Lively), which changes the pace and not the 8 frames a second; and
   Scene strength (Subtle, Standard, Bold). Reduced motion still wins.
   Behind text (owner, 2026-12-27) sets how much of the ink stays where text
   passes over the scene, on New session and in sessions: Clear, the default,
   keeps none, Faded 30% and Visible 60%.
6. **In sessions, off by default (owner, 2026-12-26).** Show in sessions plays
   the scene in the empty room beside a conversation at its usual strength. It
   fades out toward the text column and, with Behind text at Clear, nothing is
   drawn behind the text. It
   moves in the pane in use alone, rests while something covers it or the pane
   leaves it no room, and carries on when another Session is selected. This
   extends D-68's one decorative motion to conversations for readers who ask
   for it.

Cost in sessions, measured on 2026-12-26 at `d119916d` (release build, Orbit,
dark, 1700×950 window; medians of four runs, scrolling of two). CPU is host plus
WebContent; the WebKit GPU process is not sampled, and GPU and power are the
whole computer's.

| State | No scene | Still | Moving |
| --- | --- | --- | --- |
| Agent working, no text yet | 30 ms/s | 35 ms/s | 61 ms/s |
| Reply streaming | 205 ms/s | 206 ms/s | 225 ms/s |
| Reply finished | 19 ms/s | 15 ms/s | 51 ms/s |
| Scrolling 2,000 items | 489 ms/s | not measured | 505 ms/s |
| GPU while streaming | 5% | 25% | 29% |
| Power while streaming | 4.2 W | 5.0 W | 5.2 W |
| WebContent peak while streaming | 199 MB | 245 MB | 359 MB |

These figures are for Clear. Faded and Visible also draw the middle of the
conversation, on one full-width canvas under the text; their cost is not yet
measured.

Moving costs 2 to 3% of one core, inside D-68's 5% budget. No scrolling frame
passed 33 ms with or without it. The added memory and GPU use are why Show in
sessions stays off by default.

Why data rather than plug-in code: a drawing needs no code, and code from a
friend's agent inside the app would.

**A sixth scene, Worm Road (requested and accepted by the owner, 2026-12-26; the great
ship, added after that, awaits acceptance).** An original desert seen from the side at pixel-art scale. Wrapped herders
ride striped worms that burrow, leap and plough along the surface. Now and then
visitors land with a melon picker and are shooed off. Once a round the shadow of a vast
ship covers the whole road and everyone runs; two small visitors step out, look around
and leave, and everyone walks home. One round lasts about eight minutes with quiet
stretches, and both edges have events of their own, so a conversation shows them too.
At the owner's request it is playful, unlike the scenes in point 3.

It is a painted scene: app code (`components/brand/worm-road/`) that fills the
character cells itself, because a field and a cast of up to 24 figures cannot describe
dozens of small people and events. The engine keeps D-68's quiet zone, frame rate, rest
rules, color and fallback for it. Scenes of the user's own stay data files.

It is painted on the CPU, so it costs more than a scene file. In the app's own window
WebContent used 6.1% of one core behind New session against Orbit's 4.1%, and 7.8%
beside a conversation against 4.3% (2026-12-26, development build, dark, 1280×850, ten
seconds each). With the host that is 8 to 9% against Orbit's 6%, over D-68's 5% budget;
measure both in a release build before shipping it.

## D-99: Side chats inherit permissions and are discarded on close

Status: accepted

Owner, 2026-12-26, [GEN-374](https://linear.app/gencberke/issue/GEN-374).
A [side chat](specs/side-chat.md) is quick to open and throw away. It
inherits the main Session's permissions and can edit files and run commands
in the same workspace where those permissions allow. Closing the chat
discards its conversation without keeping a history list. Offer a short
chance to undo the close, around ten seconds. Discarding a conversation
does not undo file edits or commands.

## D-100: Settings uses one control per kind and a page per area

Status: accepted

Owner, 2026-12-26. Amends [D-85](#d-85-group-settings-by-task-and-keep-provider-updates-in-reach):
the current page's section links under the page list are gone. The owner asked
for a plainer Settings whose buttons, switches and lists sit where a reader
expects them, with one kind of control per group where possible, and for
separate pages ahead of new areas such as remote access.

- The page list has three named groups: App, Work and Agents. Scene leaves
  Appearance for a page of its own. A new area joins as a page.
- A choice is always the same menu button at one width, a binary setting a
  switch, an action an outline button, all at the row's right edge. A setting
  whose neighbours are choices is a choice too, even with two values. Two
  exceptions: Dashboard's layout and the scene are picked from their drawings, and a provider's own
  repairs (Sign in, Install guide, Check again, Update) sit under its status text.
- Expandable section headings under the current page were considered and left
  out: a page short enough to scan does not need its own table of contents, and
  a list that grows and shrinks moves the pages below the pointer.

The owner accepted the drawings on 2027-01-01. See [Settings](design/surfaces.md).

## D-101: Remove Dashboard

Status: accepted

Owner, 2026-12-28. Dashboard is an unnecessary surface and leaves the app
entirely: the page, its chat, recaps, notes and direct delivery, its Settings
page and shortcut, and the provider requests behind it. Sessions, Usage and
Extensions stay. Supersedes [D-89](#d-89-keep-recent-project-recaps-visible-while-asking-questions),
[D-90](#d-90-let-the-owner-schedule-recaps-and-address-one-session),
[D-93](#d-93-choose-a-dashboard-layout-in-settings) and
[D-94](#d-94-use-two-chat-first-dashboard-layouts), and drops the Dashboard
layout exception in [D-100](#d-100-settings-uses-one-control-per-kind-and-a-page-per-area).

## D-102: Three colors, and text by area

Status: accepted

Owner, 2026-12-28. Appearance offers more detailed coloring and separate text
settings for the sidebar and the conversation, over a live picture of the app.

- A theme is an accent, a background and a text color for each mode. Every
  other tone derives from them, and the scenes follow. The user can change each
  color; light and dark keep their own, and choosing a theme gives back the
  colors of the mode on screen. Text or an accent that is hard to see on its
  background gets a warning, not a block.
- The sidebar can have a color of its own in each mode (owner, 2026-12-28).
  Until it does, it follows the background. Its text, icons and states turn
  light or dark to read on it, and likewise in the conversation when a dark
  background is chosen for light mode.
- Ember and Orchid join the six themes. The tint steps of D-59 are gone, so a
  theme and the user's own colors go through one path.
- Contrast is an amount from 0 to 100. The saved High is 100 and Standard is 50.
- The interface, the conversation with its composer, and code each have a face
  and a size. A value saved before keeps its look: the conversation takes the
  interface's until it has its own.

Amends [D-59](#d-59-readable-type-and-one-appearance-system-after-codex-desktop).

## D-103: Session cards are a choice

Status: accepted

Owner, 2026-12-28. How an Activity card is laid out is a setting, on a new
Settings → Sidebar page that also takes the view choice from General. Every
layout keeps the Project's icon, which will later be the user's to change.

- Latest reply (three lines) is the default; Details first, Title first and
  Compact are the others.
- The harness mark sits before the title or at the bottom right. There, every
  line starts at the card's edge, so long titles keep more of their words.
- The Session details and the sidebar while it peeks are floating cards, and
  the scene goes on behind them. The window's frame stays flush: the owner
  tried a fully floating frame and declined it. A faint handle on the left edge
  marks a hidden sidebar.
- The window bar shows the computer of a Session that runs elsewhere, in place
  of Fork session.

## D-104: State marks are filled

Status: accepted

Owner, 2026-12-31. The design is locked and built in the native app; the Tauri app keeps the earlier one. The owner compared
today's icons, filled states alone, and filled states with filled navigation,
Projects and status bar.

- A filled icon means a state. Every other icon stays in line and keeps
  Codex's glyphs ([D-67](#d-67-codexs-icon-family-replaces-lucide)).
- Filled: done, needs an answer, needs approval, paused, error and limited, in
  Session rows, Activity cards and tabs. A provider's ready, warning and error
  marks follow in Settings and in the status bar's update result.
- Unchanged: the working, background and failed rings, the dashed mark for an
  unconfirmed delivery, and idle, which shows nothing. Marks inside the
  conversation, such as tasks and tool lines, stay in line.
- Colors, sizes and accessible names stay as they are. The drawings are from
  Keyline Icons (MIT). Hugeicons' filled styles were ruled out because their
  license does not allow the files in a public repository.

Why: color already marks state alone, so weight now says the same thing. Filled
navigation competed with the states for attention, and two-tone icons faded at
16px. The [checkpoint](design/ui-implementation-checkpoint.md#surface-references)
pins the approved preview.

## D-105: Only Session details are glass over the scene

Status: superseded by [D-112](#d-112-session-details-stand-on-the-main-frame) for Session details; the sidebar and menus stay as decided here

Owner, 2026-12-31. The design is locked and built in the native app; the Tauri app keeps the earlier one. The owner compared a
brighter glass on Session details and the sidebar with a quieter one on Session
details alone.

- The Session details card keeps the panel's tone at 64% opacity (78% today)
  over the same 12px blur, with a thin light along its top edge. In dark, its
  secondary text is a step stronger.
- Nothing brightens the scene behind it, and no wide sheen lies over it.
- The sidebar does not become glass, pinned or temporary. The window's
  Transparency setting ([D-66](#d-66-retire-liquid-glass-and-keep-three-transparency-levels))
  is unchanged, and menus stay opaque.
- Reduced transparency makes the card opaque.

Why: the sidebar recedes because it is darker than the conversation. Glass made
it lighter, so it drew attention from the text, and on the app's dark gray the
added light read as fog. Windows, Linux and the GPU cost over a moving scene have
not been checked. The [checkpoint](design/ui-implementation-checkpoint.md#surface-references)
pins the approved preview.

## D-106: The model picker keeps two steps and draws effort as a current

Status: accepted

Owner, 2026-12-31 (GEN-414). The design is locked and built in the native app; the Tauri app keeps the earlier one. The owner
compared tabs, one list that holds the effort, and today's two steps.

- The picker opens on the model's effort. The model's name opens the list, and
  choosing a model leads to its effort. The list holds every provider's models.
- The provider column always stands outside the card's left edge beside the model
  list, and filters stack (owner, 2027-01-02; it first hid behind a small tab).
- Effort is a current of characters in the accent color, on the app's slider. It
  widens from one line to five and splashes against a wall at the chosen level.
  Every level is a dot, and there is no handle.
- Persistent is the last stop, marked ∞, because Codex reports it as an effort
  value. Ultracode and Fast are switches, shown as words with a plus or a check.
  Their cost is in the tooltip. Changing the model turns all three off.

Why: changing effort alone needs only a small card, and no row moves under the
pointer. A pufferfish and a hammerhead as the handle hid the stops.

Owner, 2027-01-01: a model can be hidden on the Providers page. A hidden model
leaves the picker, and agents cannot start Sessions with it. New models show by
themselves. Ultracode, Fast and Persistent start off in every new Session.

- The Providers page says how many models each provider shows and leads to that
  provider's own page. There each source lists its models by name with a checkbox,
  in columns, with search and All, Shown or Hidden.
- Long lists start with their sources folded. Show all and Hide all act only on the
  models listed at that moment.

- A source the user hid completely also hides its new models.
- In a started Session the list shows only that Session's provider.
- The picker's filters stay as the user left them when it opens again.
- Claude's Fast mode is left out.

A switch per model and a drawing that grouped versions by family were rejected. The
[checkpoint](design/ui-implementation-checkpoint.md#surface-references) pins the
approved preview.

## D-107: Session details stay open beside the conversation

Status: accepted

Owner, 2026-12-31 (GEN-413). The design is locked and built in the native app; the Tauri app keeps the earlier one.

- A click in the conversation no longer closes the card; its button or Escape
  does. It opens close to the right edge, so the conversation keeps more width.
- In a narrow window the card lies over the conversation.
- Its facts stand in named sections with one row shape, and an empty section is
  hidden. Outputs, servers and connectors are left out, because no reliable
  source per Session was found.

Why: the app already makes room for the card, so a side panel tab would add
nothing and would hide Changes. The surface follows
[D-105](#d-105-only-session-details-are-glass-over-the-scene), which this preview
does not draw. The [checkpoint](design/ui-implementation-checkpoint.md#surface-references)
pins it.

## D-108: Project rows lose their indent and folded Projects say what waits

Status: accepted

Owner, 2026-12-31 (GEN-412). The design is locked and built in the native app; the Tauri app keeps the earlier one.

- A Session under a Project starts at the folder's edge. The Project name is
  medium weight in the secondary color. Rows show no time.
- A folded Project shows how many Sessions wait on the user and its most
  pressing state. Folded Projects in a row stand together.
- The first five Sessions are chosen by last activity and keep their creation
  order. Show more lines up with the titles.

Why: titles gain the indent's width, and folding no longer hides work that waits.
The [checkpoint](design/ui-implementation-checkpoint.md#surface-references) pins
the approved preview.

## D-109: Edits fold in the chat and Files shows uncommitted work

Status: accepted

Owner, 2027-01-01 (GEN-417). The design is locked and built in the native app; the Tauri app keeps the earlier one. It replaces D-43's separate Changes view.

- A file edit folds into the run's sentence like other tool calls, with its line
  counts. It opens to its own lines. The box of changed files under a reply goes.
- Files marks uncommitted files and can narrow to them, including edits made outside
  the app. An open file marks its changed lines. The Changes panel goes.
- Files shows a file by its type: code, Markdown, PDF, table or image.
- Line comments move to Files unless that adds much complexity. Then ask again.
- The per-Turn change capture goes once nothing reads it.

Why: a change is read where it happened or in the file itself, so a third place that
tracks it is not needed. The
[checkpoint](design/ui-implementation-checkpoint.md#surface-references) pins the
approved previews.

## D-110: Window capture leaves the scope

Status: accepted

Owner, 2027-01-01 (GEN-83, GEN-345). The app will not capture other windows. Files,
paste and drop stay the ways to attach an image. No capture was ever connected.

## D-111: Each Project chooses how its Sessions are sorted

Status: accepted

Owner, 2027-01-01. A Project's "···" and right-click menus hold Sort sessions: Date
created, Last activity or Name. The choice belongs to that Project and is saved.
Date created stays the default, so activity moves no row until the user asks for it.
D-108 still chooses five Sessions by last activity. They are then
shown in the Project's own order.

Why: a long-lived Project is easier to scan by recent work or by name, while others
are better left still.

## D-112: Session details stand on the main frame

Status: accepted

Owner, 2027-01-01, after using the native app. The glass card of
[D-105](#d-105-only-session-details-are-glass-over-the-scene) read as a separate
surface, most of all in a translucent window.

- Beside the conversation the details have no fill, edge or shadow of their own.
  They stand on the main frame, so they follow every Transparency level.
- The conversation moves left only into free space and never gets narrower for
  them, so the side panel can be sized freely while they are open.
- A conversation scene is as quiet behind them as behind the text.
- In a pane too narrow for both they lie over the conversation, on an opaque card.
- New tab in the side panel offers Files, Subagents and Side chat, centered. The
  Changes row goes, because Files holds the uncommitted work
  ([D-109](#d-109-edits-fold-in-the-chat-and-files-shows-uncommitted-work)).
- Rows and buttons in the native app keep the arrow cursor. Only links and the
  picture's zoom change it.

No preview was drawn. The owner judges the result in the next package.

## D-113: Side panel files open in one preview tab

Status: accepted

Owner, 2027-01-02, from the drawn proposal. Every opened file used to leave a tab, so
the strip filled up and was hard to manage.

- A file opens in one preview tab, also from a conversation link. The next file takes
  its place until the user keeps it.
- Files, Subagents and Side chat are icons at the left, so the strip is for files.
- The number of open files is always in sight and opens a list with search and close.
- A tab's menu closes the other files, those to its right, or all of them.

The native app has it; the Tauri app keeps the earlier strip. A file that was not kept
loses its tab and its reading position to the next one. Narrower tabs were tried and
dropped, because names stopped being readable.
[Workspace files](specs/workspace-files.md#preview-tab-and-open-files) owns the rules and
the [checkpoint](design/ui-implementation-checkpoint.md#surface-references) pins the
pictures.

## D-114: A Turn ends with its files, and streamed text has a soft edge

Status: accepted

Owner, 2027-01-02, from drawn previews ([GEN-410](https://linear.app/gencberke/issue/GEN-410)).
The line being read should keep its place while a reply is written, when it ends and
when it is opened again.

- What explains stays where it was written. Files that the reply hands over stand in
  a row at its end, with previews for the first twelve cards and no duplicate links.
- A card grows over the window, and Escape returns to it. **Open in side panel** moves
  the same view beside the conversation, so a video plays on while a prompt is written.
- Everything that grows wears the dress of an opened picture: the scrim, its name and
  details in the middle of the top and round buttons. There is no title bar.
- New words come in faint and take their ink from the steps that follow. The steps of
  D-61 draw it. Only text that pauses needs up to three frames of its own, so the cost
  that D-61 removed does not return.
- The reply's closing links name the files, as they work the same for each provider.
  The measured files of D-109 fill in until agents hand over links reliably.

The native app has it; the Tauri app keeps its cards and plain text.
[Turn changes](specs/turn-changes.md#commands-and-events) owns the cards and
[workspace files](specs/workspace-files.md#local-previews-and-focus-gen-397) the viewer.

## D-115: One icon beside search switches the sidebar view

Status: accepted

Owner, 2027-01-01, after comparing tabs, a menu and two icons. It replaces the
Projects and Activity buttons above the list.

- Three shortening lines, after Codex, sit beside search. A press switches between
  Projects and Activity. The icon stays pressed while Activity shows.
- A right-click opens the view, the filters and the groups. The down arrow opens the
  same menu. Computer is a filter like the others, so Clear filters removes it too.
- The icon counts the filters in use, because they hide Sessions.
- The Projects heading returns and holds Add project.

Why: two words above the list read as headings, and the row they took is now the
list's. The view is changed seldom enough to need no permanent labels.

## D-116: The message has the box to itself

Status: accepted

Owner, 2027-01-02, after nine drawn shapes. It replaces the card that held the
draft above a row of controls (GEN-310) in the native app.

- The box holds Attach, the draft and Send on one line, and grows upward with the
  draft. It is 48px high with a 16px radius.
- What applies to the message stands under the box without one of its own: the
  permission at the start, the model with its effort and the context ring at the end.
- A remote Session also names its computer there. A local one says nothing, and the
  Project and branch stay in Session details.
- Send is a faint arrow until there is something to send, then a filled circle.

Why: the card took 115px of the conversation with nothing written. The box and its
line take 82px, and a long draft no longer moves the settings.

The native app has it; the Tauri app keeps its card.
