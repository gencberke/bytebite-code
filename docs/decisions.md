# Decisions

Durable decisions and the reasoning behind them, newest last. Add an entry when a choice constrains future work; change an entry's status instead of deleting it.

Status is one of: `proposed` (recommended, owner has not confirmed), `accepted`, `superseded by D-n`.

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

This keeps the engine testable without a window, which is how agents verify engine work. It is not a step toward remote access (see `product.md`, non-goals): there is no network listener, no auth, no second client.

## D-4: Specs follow triage, and work proceeds in vertical slices

Status: accepted

We do not specify T3 Code end to end. Order: capability inventory, owner triage (keep / cut / later), then a spec per kept domain, each implemented and verified before the next. The first slice is a walking skeleton that proves the whole path from a harness process to pixels.

## D-5: Design tokens are adapted from Orca; screen structure is not

Status: accepted

`apps/desktop/src/styles/main.css` and `docs/design/STYLEGUIDE.md` are adapted from Orca at the pinned commit. Orca's information architecture (worktrees, terminals, tabs) is not adopted; Sphyrna's structure follows the session-first model.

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

Status: accepted

D-13 sets what the first release contains; it does not set the order. The first release is built in three milestones, listed in `roadmap.md`, so that Sphyrna is usable for daily work long before every kept capability exists:

- M1, daily use: one session with Codex or Claude Code, from first message to revert, surviving restart.
- M2, orchestration: several sessions working together (fork, subagents, delegation, session-to-session messaging) and the attention features that make several sessions manageable.
- M3, visibility and polish: capabilities that stand on their own and can be added in any order.

Each milestone ends with a working app. Moving a capability between milestones is a roadmap change, not a new decision.

Cost accepted: some M1 contracts will be extended in M2, for example a session gaining a parent.

"One session" in M1 means one complete single-session workflow, not a one-record limit: M1 includes ordinary Project and Session management (`roadmap.md`, "M1 delivery plan"). Sessions working together remain M2.

## D-17: The walking skeleton is an in-memory process-to-UI slice

Status: accepted

Owner accepted on 2026-11-11. Implement session creation from the first message, streamed output, successful completion, interruption and failure using a scripted fake provider in a separate child process. The exact scope and acceptance criteria are in `specs/walking-skeleton.md`.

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

The testing policy and reporting requirements live in `testing.md`. The first implementation package includes the test infrastructure itself, not just a testing plan. A passing build or fixture gallery cannot close a user-flow acceptance criterion.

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

Exact behavior and acceptance are in `specs/first-codex-turn.md`; protocol evidence
is in `reference/codex-first-provider-findings.md`. The owner authorized preparing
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
and running-app acceptance live in `specs/durable-history.md`; completing this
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
in `specs/durable-history.md`. This resolves the SQLite-library choice left open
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
management retain their separate planned packages in `roadmap.md`.

No implementation package is dispatched by this decision. The owner requested
an independent review of completed work and the M1 plan before further delivery.

## D-27: Reshape storage and the live stream before resume

Status: accepted

Owner approved on 2026-11-12, following the independent review
(`independent-review-2026-11-12.md`). The first durable-history store keeps the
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
introduced with resume (`specs/session-continuation.md`).

## D-28: Codex versions outside the tested list run with a visible warning

Status: accepted

Owner approved on 2026-11-12. The adapter currently refuses every Codex version
except the one it was verified against, so a routine CLI update stops the app.
Keep a list of tested versions. A version outside it is allowed only with an
explicit, visible warning before work starts; it is never accepted silently and
never reported as verified. Exact detection, wording and what still blocks
(for example a failed handshake or policy conflict) belong to the 1b spec.

## D-29: Non-blocking unsupported provider activity is shown, not fatal

Status: accepted

Owner approved on 2026-11-12. A provider request that blocks on an answer
Sphyrna cannot give still fails explicitly (`specs/first-codex-turn.md`). Activity
that does not block, such as a tool kind the adapter does not model, is shown as
a notice and the Turn continues. Command output beyond the frame bound is
truncated with a visible marker instead of failing the Turn. The spec and its
scripted acceptance change together with the implementation in 1b.

## D-30: One active Turn per workspace in M1

Status: accepted

Owner approved on 2026-11-12. Until worktrees arrive in M2 (G2), two Sessions
may share a workspace but only one Turn runs in it at a time, so checkpoint
diffs and revert have a single author. How a second submission is refused or
held is specified with the Session-management package.

## D-31: One provider runtime per Turn

Status: accepted

Owner accepted on 2026-11-13. A provider runtime is started for a Turn and
released when that Turn settles; a follow-up starts a new runtime and resumes
the provider conversation. Continuing after a restart and continuing in a
running app are then the same path, and no idle provider process stays behind.

Cost accepted: a start-up delay on every message, and provider grants that live
in the runtime, such as a session-scoped approval, may last one Turn. Such an
option keeps its place and is labelled with its real lifetime. Keeping an idle
runtime for reuse is reconsidered with conversation controls (roadmap group 4).
