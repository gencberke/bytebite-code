# Architecture

Status: current implementation boundaries and target architecture. Exact behavior is settled per domain in [specs](specs/README.md); terms are defined in [glossary](glossary.md). Prior acceptance evidence is recorded in [testing](testing.md); this documentation update is not a fresh run.

Step 3 and the first Codex Turn are accepted under their specs (D-17 to D-23). The first bounded durable-history subset is implemented and accepted under [durable-history.md](specs/durable-history.md) (D-24/D-25). Session foundation and native Codex continuation are implemented; Project management is implemented and accepted in Group 2. Turn checkpoints measure each Turn's changed files ([changed files per Turn](specs/turn-changes.md)); Revert from a checkpoint remains a target. Acceptance state is recorded in their briefs. Workspace file changes persist independently of app history.

## Desktop application

Features are developed in the real application, with fixture design previews as
the visual reference (decision D-42). The foundation was rebuilt and consolidated
into one checkout in November 2026; the
[archived recovery plan](archive/architecture-recovery-2026-11-15.md) keeps that
record. Responsibilities are narrowed feature by feature as work touches each boundary;
the open changes are listed under
[planned structure changes](#planned-structure-changes). No broad refactor is
claimed.

The source has `SessionController`, `SessionControlState` and
`SessionHistoryState` under `src/app`, a `SessionSource` under `src/app-source`,
and the real composition root. `SessionScreen` composes shared composites including `AppShell`;
`real-source` owns Tauri connection and platform calls. Reuse the real
connection, shared composites and tokens.

Under `apps/desktop/src`, `app/` holds the controller, the feature flows and
their view stores; `app-source/` the source ports they call; `real-source/` the
Tauri implementation of those ports; `screens/` the mapping from contracts to
view types and the composition of panes; `components/` the composites with their
fixtures, and `components/ui/` the primitives; `lib/` small product-free code
(class names, clock, motion preference, shortcuts, deferred chunks);
`generated/` the Rust-generated contracts. Settings, Usage and the first run load
in their own chunks so the window's first paint does not wait for them.

Real development and acceptance use the native UI, host, engine and SQLite, with
only the external provider scripted when deterministic behavior is needed.
Fixture previews establish presentation, not connected behavior.

`index.html` and `fixtures.html` are separate Vite entries. The mock world is
retired (D-56): the browser mock entry, its native suite, `src/mock` and the
controller's and screen's mock-only branches were removed under
[GEN-173](https://linear.app/gencberke/issue/GEN-173). Source ports in
`app-source/` describe only what the real source implements. No per-capability
simulation fallback enters the real app. Historical mock evidence never proves
real persistence, connection races or process cleanup.

The engine owns authoritative domain state; the UI owns derived read caches and
interaction state. Commands report admission separately from completion, and
transport uncertainty remains distinct from rejection. Current control state is
independent of the visible historical page; reading a cached window must not
perform selection. Durable contracts remain Rust-generated. Platform operations
stay behind their boundary. Preserve ordering, recovery and data guarantees in
the affected specs while narrowing responsibilities around the one real
connection. Create the source outside screens so navigation and remounts do not
restart work; controllers retain selection, send ordering and drafts. Derived
caches never invent outcomes. Expose supported engine capabilities in the real UI. Record
missing capabilities in engine needs and track work through the
[issue policy](workflows/tracking.md#where-work-belongs).

### Parts and what they own

| Part                         | Owns                                                                                                          |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Application root             | Source construction, connection, disposal and application lifetime                                            |
| AppShell                     | Sidebar/center/right-panel layout and navigation presentation                                                 |
| Feature state/actions        | Conversation/history, composer/attachments, settings/providers, changes; each subscribes to the data it needs |
| Visual composite and fixture | Shared markup/tokens and fixed-data design states                                                             |
| Real source/host             | Generated-contract transport; no invented product outcomes                                                    |
| Engine                       | Authoritative transitions, durable state, runtime/workspace ownership                                         |

Reuse the current AppShell, fixture gallery, composites, pure presentation
mapping, source ports and the application-lifetime connection. Narrow
`SessionController` and screen responsibilities where an actual feature needs
it; do not build a second empty shell or a generic plugin framework. Moving
files or keeping broad access to a parent state is not ownership separation.

### Libraries for generic interface work

Look for a suitable maintained library before writing generic interface
machinery. Prefer headless APIs or documented theming hooks that preserve the
visual contract, and reuse Radix, cmdk and react-markdown where they already
fit. Popularity alone does not adopt a library, and none is banned. The engine
stays authoritative: a UI library must not introduce a competing durable queue,
provider lifetime or outcome store.

| Need                                  | State                                                                                  | Notes                                                                                                                                                                                                                                                                                            |
| ------------------------------------- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Diffs and code presentation           | [Pierre Diffs](https://diffs.com/) 1.6.4 adopted (Apache-2.0)                          | Renders file-change cards, the Changes panel and complete workspace file text. Copy, history data and paging stay in the app.                                                                                                                                                                    |
| Chat viewport, follow and prepend     | Own `SessionView`; assistant-ui rejected                                               | The trial could not preserve the reader's position ([record](archive/assistant-ui-trial.md)). One owner of scroll and anchor behavior.                                                                                                                                                           |
| Long lists                            | [TanStack Virtual](https://tanstack.com/virtual/latest/docs/introduction), candidate   | Only where real viewport work needs it. A virtual DOM does not bound stored or read data.                                                                                                                                                                                                        |
| File tree                             | Fixed-height windowing in `FileTree`                                                   | Reuses the existing ARIA tree and row layout. Headless Tree, TanStack Virtual and Pierre Trees remain uninstalled. Native WebKit focus, large-folder behavior and performance checks are pending ([findings](reference/runtime-lifetime-and-right-panel-findings.md#file-tree-and-file-viewer)). |
| File viewer                           | Pierre Diffs 1.6.4 `CodeView` (Apache-2.0)                                             | Virtualized, read-only highlighting for complete text. Large files use bounded plain-text windows. Native WebKit scroll and wrap behavior, performance and bundle impact are pending verification.                                                                                               |
| Resizable panels                      | [react-resizable-panels](https://react-resizable-panels.vercel.app/), candidate        | Only if it removes meaningful maintenance.                                                                                                                                                                                                                                                       |
| Streaming Markdown                    | react-markdown in use; [Streamdown](https://streamdown.ai/docs) if a named gap remains | Preserve Markdown, file links, copy and design semantics.                                                                                                                                                                                                                                        |
| Component previews and pattern checks | React Cosmos and the UI SDK test helper, development only                              | See [UI tooling](workflows/ui-tooling.md). Radix remains the runtime.                                                                                                                                                                                                                            |

Record each evaluation where the decision lands (this table, and
[decisions](decisions.md) when it changes product behavior or adds material
weight): exact version and license; maintenance and React/native-WebKit
compatibility; which custom code disappears and what adapter is added; fit with
canonical engine data, partial history and required states; theming hooks and
bundle impact; one representative native success and one failure or large-input
case; and the decision to adopt, reject or defer, with its reason. Record failed
behavior rather than weakening the comparison to adopt a library.

### Invariants to preserve

Any change to engine or host structure keeps these:

- Durable state and its receipt commit atomically. Commands are idempotent,
  publication follows commit, and sequence/epoch/revision fences hold. A failed
  projection rolls back, and a failed transaction has no effects. An accepted
  command is not completed work.
- Runtime, response permits, shutdown/recovery and workspace ownership stay
  truthful. A missing cache entry proves neither deletion nor a terminal outcome.
- Unfinished content stays readable until relaunch (D-24): no silent eviction,
  persistence or truncation. Saved history and receipts are never pruned
  automatically. Normal Markdown, whole-reply copy and supported large-output
  and diff behavior are preserved.
- Provider I/O stays outside decision and SQL work; Tauri and UI types stay out
  of the engine.

Extract engine decisions one concrete command family at a time: give the
decision only the inputs it needs and have it return proposed changes, receipt
and effects, while admission revalidation, serialization, the writer and
transition ordering stay where they are. Do not combine a feature with a
concurrency rewrite, WAL/readers, an event bus or outbox framework, new OS
ports, remote infrastructure or a later milestone's features. Structural work
continues when the next feature needs it; unneeded restructuring does not gate M1.

### Queue decision boundary

GEN-60 extracts enqueue, remove, pause, resume and queued-head preparation into
`sphyrna-queue`; editing a waiting entry (GEN-293) decides there too. It
receives queue/Turn/catalog values and caller-generated IDs and time, returning queue-only changes, a Result receipt outcome and a Kick
intention. It receives neither a Session state object nor the engine/store/provider.
The crate depends only on contracts; its own `no_std` + `alloc` code cannot
import std I/O. Contracts still use std, so this is not a no_std dependency graph.

The engine resolves Session identity, chooses the applicable catalog, hydrates
latest Turn state and revalidates admission after provider I/O. It maps proposals
onto the existing receipt/entity transaction and starts effects only after a
successful commit. Runtime cleanup, version/workspace checks, queue cancellation
and Stop/answer permits remain in the engine, in the same order. Position-limit
refusal also preserves its existing publication path.

The pilot's shape is worth repeating when another concrete command family needs
it. Start with its actual inputs and owned proposals; do not add a shared decision
framework or extract unrelated rules in advance. The [J04 findings](reference/journey-j04-work-control-findings.md#gen-60-queue-decision-comparison)
record the T3 comparison; [verification](journeys.md#gen-60-queue-decision-boundary)
records the checked source and limits.

### Planned structure changes

The architecture plan of 2026-11-14 found the structure problems below. It was
first scheduled after M1, then replaced by decision D-42: rebuild the
foundation, then narrow each boundary as the first step of the feature that
needs it. The foundation is done. The table includes the implemented boundaries
and links to earlier work under [GEN-55](https://linear.app/gencberke/issue/GEN-55).
Track new structure work with the delivery package that needs it.

| Change                                          | Today                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Issue                                                 | Do it before                                                   |
| ----------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------- | -------------------------------------------------------------- |
| Check import boundaries in lint                 | Done. `eslint.config.mjs` rejects the UI import boundaries (components reach neither Tauri, contracts, stores, source ports, the real source nor screens; stores and controllers in `app/` reach no components, apart from the composition root `main.tsx`); Rust dependency boundaries are checked separately by `pnpm check:rust-boundaries`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | [GEN-56](https://linear.app/gencberke/issue/GEN-56)   | Any time; cheapest first                                       |
| Settings and providers own their state          | Done. Settings and diagnostics subscribe through their own sources. Appearance, side panels and the settings form are views of one settings store, which reads once at startup and on resync and applies each settings event once. The timeline follows committed display choices. Provider presentation subscribes directly and admission reads the provider source synchronously. Installer progress publishes through the provider source.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | [GEN-57](https://linear.app/gencberke/issue/GEN-57)   | Provider management, General settings                          |
| Composer owns draft, send and attachments       | Done. The composer flow (`app/composer-flow.ts`) owns drafts, send feedback and attachment intake. Selection and the ordering of first-message receipts remain in the controller until GEN-175.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | [GEN-58](https://linear.app/gencberke/issue/GEN-58)   | Attachments                                                    |
| Provider interface without test providers       | Done. `sphyrna-provider` holds only the interface; the fake provider and the scripted Claude peer live in `sphyrna-provider-test-support`, the scripted Codex peer is a binary of `sphyrna-codex`; Codex and Claude use `sphyrna-runtime` for owned processes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | [GEN-59](https://linear.app/gencberke/issue/GEN-59)   | Claude Code                                                    |
| Queue rules decide from explicit inputs (pilot) | Done. Queue commands and queued-head preparation produce owned proposals in `sphyrna-queue`; the engine retains admission, commit and execution                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | [GEN-60](https://linear.app/gencberke/issue/GEN-60)   | Steer and queue editing                                        |
| Run one engine test; map changes to checks      | Done for the runner: it selects a Cargo suite or one exact test, rejects ambiguous/empty selections and preserves staging/cleanup. Nothing maps a change to its checks automatically; the [testing policy](testing.md#select-checks-by-change-impact) selects them                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | [GEN-61](https://linear.app/gencberke/issue/GEN-61)   | Any time                                                       |
| Measure before optimizing                       | The release baseline and paired streaming measurements are recorded. Use the [measurement guide](testing-native.md#measurement-runs) for the build and workload details. The issue tracks remaining measurement and budget decisions                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | [GEN-62](https://linear.app/gencberke/issue/GEN-62)   | After the first hardening fixes and before performance changes |
| Narrow UI stores and a smaller Session screen   | Done in code; the frame-dependent native Session cases and UI parity are pending. One settings store feeds appearance, side panels and settings; the controller stays the one owner of selection, configure and history ordering and publishes narrow views (`sidebar`, `frame`, `selectedSession`, `composerView` over `app/view-store.ts`) that the Session screen's sidebar, tab strip, open Session, composer and side panel each subscribe to. `screens/session-screen.tsx` holds the frame's state and composes panes from their own screen modules: the open Session with its timeline and dock, the composer, the launch draft, the sidebar and tabs, the Changes panel, attachment inspection and the Session commands. User-visible copy lives in the wording modules of the components that render it (`*-wording.ts`, `composer-availability.ts`); screens pass the facts. Lint rejects copy, state and effects in `screens/` apart from an allow-list of ten screen files with their reasons in `eslint.config.mjs`, and `app/` importing `components/` | [GEN-175](https://linear.app/gencberke/issue/GEN-175) | M2 orchestration work that adds per-Session UI                 |

The [original proposal](archive/architecture-transition-proposal-2026-11-14.md)
preserves the reasoning, risks and measurement workloads. Turn checkpoints feed
the changed-files line ([GEN-251](https://linear.app/gencberke/issue/GEN-251));
restoring from them belongs to [exact Revert](https://linear.app/gencberke/issue/GEN-42).

[GEN-66](https://linear.app/gencberke/issue/GEN-66) records earlier sizing
against the reviewed M1 source. Acceptance of the installed app is tracked in
[GEN-29](https://linear.app/gencberke/issue/GEN-29). The [M2 packages](https://linear.app/gencberke/document/m2-orchestration-0be2626c13ba)
record the scope of Session coordination, worktrees and window-close lifetime. The [hardening plan](archive/structure-revision.md)
records the agreed scope before packaging. [D-56](decisions.md#d-56-hardening-round-choices-before-the-critique)
sets the conditions for storage experiments and a separate runtime-reuse spec.
The round keeps one ordered writer and excludes a general event bus, a new UI
state library and a repository-trait framework.

## Current durable-history boundary

The paging engine and the shared history interface are assembled in this
checkout. Schema v8 made normalized Turn/Item headers and text parts canonical
and removed duplicate legacy payload tables transactionally. Schema v9 added
stored message attachments. Schema v10 adds Session-owned background tasks,
their lifecycle and bounded output. Schema v11 records the Turn origin and keeps older Turns user-origin. Schema v12 adds the Session archive state; older Sessions read as unarchived. Schemas v13 to v15 add worktree bindings, a child's link to its subagent Item and agent request receipts; v16 adds delegated tasks, indexed by parent and child Session ([session delegation](specs/session-delegation.md#state-the-store-holds)). Sessions, original Requests, command receipts, settings,
Projects and owned-runtime records remain durable. The owning
[paging specification](specs/paged-history.md) describes the accepted baseline
and its verification limits. Selected first-flow evidence is on the
[journey record](journeys.md#a2-first-assembled-native-history-and-message-flow).

Startup reads summaries, Projects/settings and indexed recovery candidates. It
does not hydrate completed bodies or preload all receipts. Current control and
pending Requests are read independently of history; Turn/Item/Request/file pages
and revision-bound UTF-8 text use bounded reads with epoch/sequence fences. The
real host exposes those operations rather than a full selected-Session read.
Full reconstruction remains explicit test/diagnostic functionality, absent from
the ordinary desktop dependency. Large individual output/diff consumers and the
complete paging/native/visual matrix still have open integration obligations.

One engine lock serializes the SQLite writer. Changed canonical entities, indexes,
receipt and sequence are written in one transaction; event projections are
validated before commit. Apply/publication and provider effects follow the
existing ordered boundary. A projection/write failure cannot publish a partial
accepted transition. Live fragments and unfinished content remain volatile; only
authoritative Item completion persists completed bodies. D-37 keeps interrupted
content readable until relaunch. Saved history/receipts are not automatically
pruned. Source structure alone makes no native performance claim.

The UI has one application-lifetime connection plus bounded control/page/text
stores. Navigation/resync fences stale reads; offscreen cache retention does not
determine whether work or a Request is actionable. The current controller still
mirrors other domains; broader feature ownership extraction is later recovery
work, not completed by this assembly.

The host still supplies the application-local store; test overrides exist only
in acceptance builds. rusqlite 0.41.1, bundled SQLite, single-owner inode lock,
DELETE journaling, FULL synchronous writes and the 250 ms busy timeout remain.
Migration failure/newer or corrupt stores preserve existing data and expose an
error. These are process-crash guarantees, not a new hardware power-loss claim.
A2 exercised disposable stores; the owner's store/workspaces were not used.

Explicit Quit awaits owned runtimes. Startup recovery interrupts active work and
expires dead-process Requests without replay. Completed history remains readable
without provider availability. Sessions retain provider-native conversation
references for follow-up. After orphan cleanup, eligible interrupted Turns can receive
a fresh continuation, manually or through the opt-in countdown. Earlier Items and
Requests are never replayed. [Session lifecycle](specs/session-lifecycle.md),
[durable history](specs/durable-history.md) and [continuation](specs/session-continuation.md)
retain their surviving guarantees; the paging extension changes the read boundary.

Runtime registry callbacks commit the exact launchd label before registration,
then the validated coalition and boot-session UUID before the private launcher
executes a provider. It receives its environment and prepares the child first.
Once the launcher signals readiness, the host grants execution with one
nonblocking socket write under the engine state lock. Quit or a storage fault
that wins this ordering prevents a new grant. `sphyrna-runtime` supplies this
boundary to both Codex and Claude for setup probes, inspection and Turn runtimes.
The gated launcher and the older launcher require different executable fields in
their bootstrap messages. A mixed host and launcher pair rejects the message
before starting the child. The shared
`bytebite-code-launcher` preserves the existing recovery-token format.
Cleanup removes a record only after confirmed coalition/job cleanup; failure
keeps it and blocks new work. A provider can give its jobs an exit grace (Claude
does, [GEN-298](https://linear.app/gencberke/issue/GEN-298)): async cleanup then
waits a bounded time for the root to exit after its input closed, sends SIGTERM
to the job and waits again before the kill sweep; a probe's job, which reads
no input, goes straight to SIGTERM. Drop after a cancellation sends such a job
SIGTERM and its wait before the sweep; other jobs are killed at once. An async
cleanup whose caller is cancelled mid-way still finishes before the caller's
task does. A failed async cleanup retries on a blocking
thread even when its caller is canceled before taking the result. Launch
reaping runs outside the engine lock, so history is readable immediately.
Until reaping succeeds, setup and sends are
refused with a reason. The user can retry afterward.
The boot UUID prevents selecting a reused coalition after reboot. Cleanup retains its process scans; scanning on every message or at a fixed 200 ms interval is no longer used. The current ownership mechanism uses macOS private APIs; packaging remains open.

The engine owns a shared Codex process slot per provider instance as well as
the Session's attachment. It waits for a stale or idle process to finish
cleanup before reserving a replacement. The adapter owns a single bounded
process reader and writer and routes frames and control writes by native
thread and attachment generation. Detaching a conversation retires only
its route. The owned job and registry record cover the entire process,
including the time it has no attachments. Claude's attachment owns its
dedicated process. See [runtime lifetime](specs/provider-runtime-lifetime.md).

Before accepting a message, a Turn-bound provider checks its executable version
outside the engine lock, before starting its runtime. The engine then rechecks the
command receipt, current state and setup generation under the lock before
committing. A version marked broken refuses the command before a Turn or message
Item is created, preserving the composer draft. Older releases warn and can still
start work (D-54). Preparation is retained by that bound provider for execution.
A later draft inspection cannot replace its executable. Missing-provider failures
still settle an accepted Turn as specified. A Turn's late version report cannot
overwrite a newer setup generation. Opening history alone performs no version probe.

No folder outside the application data directory is read under the engine
state lock, since a stalled mount would hold every other command (GEN-157).
A command that resolves a chosen folder (draft target, Project, first message,
provider profile) or checks a profile folder reads it first with the lock
released; under the lock it names the same folders again and rereads, at most
three times, if they changed meanwhile, then refuses the command. A repeated
command id, a closing app or a failed store is answered before any folder is read. Checks, sign-in,
titles, usage limits and update probes started by the engine read their folders
inside their jobs, which stay registered so updates and shutdown can stop them,
and apply the answer only while their generation still holds. The store, attachments
and managed workspaces live in the application data directory with the store.

## Project organization and selection

Projects are indexed by app identity with a unique canonical root and stored
manual position. Session summaries carry membership, title, pin and unread.
Migration from v3 creates the Project table atomically; old Sessions remain
folder-only and keep their history, receipts and provider references. No Project
is inferred from a workspace. Promotion and Project removal update all affected
summaries in one transaction. Session deletion removes its Items, Requests, Turns
and associated receipts before removing the Session, then stores the deletion
receipt. An active Turn prevents deletion. The delete command closes a settled
Session’s attachment and waits for confirmed cleanup before committing. Legacy receipts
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
8. **A turn settles after required follow-up work.** Checkpoint settlement remains a later policy; D-43's current uncommitted Changes reads Git independently of Turn completion and provider receipts. Historical checkpoint comparisons use captured trees when that capability is connected. Sessions without Git remain usable (D-8).
9. **Restart is a designed path.** After a process loss, effects bound to the dead process (start, steer, interrupt, respond) are not replayed; in-flight turns are closed out and requests that can no longer be answered live are marked so.

## Communication paths

Development sessions coordinate through [handoffs](working-agreement.md#feature-ownership-and-handoffs).
Inside ByteBite, follow the caller and the direction of the request.

| Caller → recipient              | Transport and responsibility                                                                                                                                                                                            | Behavior owner                                                                                                                                                                             |
| ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Desktop → host → engine         | Tauri commands carry Rust-defined contracts. The engine validates and commits changes. The UI reconciles snapshots, sequenced events and bounded history reads.                                                         | [UI and engine seam](#ui-and-engine-seam), [history contract](specs/paged-history-contract.md)                                                                                             |
| Engine → provider adapter → CLI | The engine selects by capability. Codex uses its app-server, Claude Code uses stream-JSON, Antigravity and OpenCode use the shared Agent Client Protocol (ACP) client. Adapters translate replies into provider events. | [Codex](specs/codex.md), [Claude Code](specs/claude-code.md), [Antigravity](specs/antigravity.md), [OpenCode](specs/opencode.md)                                                           |
| Agent in a Session → ByteBite   | A local HTTP Model Context Protocol (MCP) endpoint accepts tool calls. The engine checks the calling Session's credential, origin and allowed action. The provider transport above still carries the Turn.              | [Endpoint](specs/session-delegation.md#agent-endpoint), [permissions](specs/session-delegation.md#permissions-and-ceilings)                                                                |
| Parent → child → parent         | A provider can report native child work. ByteBite delegation instead starts a child Session with a task record. Independent Sessions can exchange messages without acquiring that parent-child relationship.            | [Native children](specs/provider-subagents.md), [delegated tasks](specs/session-delegation.md#delegated-task-lifecycle), [messages](specs/session-delegation.md#messages-between-sessions) |

For a missing child result, trace the stored task, [delivery](specs/session-delegation.md#result-delivery),
provider observation and parent timeline separately. A visible child row alone
does not prove the parent's agent received the result. Check the exact revision
for retry behavior and distinguish Stop, Quit and process loss.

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

The Tauri shell is a thin host: it forwards commands to the engine and engine events to the web view. The engine can run and be tested without it. Window lifetime belongs to the host: closing the last window hides it or enters the shutdown path by the saved close preference ([window close and Quit](specs/window-close-and-quit.md), D-11). Explicit Quit follows [durable-history.md](specs/durable-history.md) and awaits runtime cleanup before closing.

## Crates

Start with the fewest that keep the boundaries enforceable. Split further only when a crate holds two things that change for different reasons.

| Crate                           | Holds                                                                                                                                                                                                                                                                                                                                                                  | May depend on                                                                                                                            |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `sphyrna-contracts`             | Ids, entities, commands, events, snapshots. Serializable. Source for generated TypeScript types.                                                                                                                                                                                                                                                                       | nothing of ours                                                                                                                          |
| `sphyrna-provider`              | The adapter trait, capabilities and adapter event vocabulary.                                                                                                                                                                                                                                                                                                          | contracts                                                                                                                                |
| `sphyrna-provider-test-support` | Scripted/fake provider and protocol fixtures for tests and acceptance builds.                                                                                                                                                                                                                                                                                          | contracts, provider                                                                                                                      |
| `sphyrna-engine`                | Session state, entity transactions, provider effects, recovery, SQLite and Session-authorized workspace reads; what agents ask through the agent endpoint and delegated tasks; checkpoint settlement is later work.                                                                                                                                                    | contracts, queue, provider, checkpoint, runtime (the agent endpoint's connection origin lookup and the resource readout's process reads) |
| `sphyrna-queue`                 | Input-only queue command and queued-head proposals; no engine, SQL or provider access.                                                                                                                                                                                                                                                                                 | contracts                                                                                                                                |
| `sphyrna-checkpoint`            | Git capture: the standalone capture foundation, per-Turn checkpoints and their comparison, branch list, switch and create, checkout inspection, and bounded read-only current-workspace and workspace-tree reads.                                                                                                                                                      | contracts, owned-process (Windows)                                                                                                       |
| `sphyrna-runtime`               | macOS launchd jobs, private transport, coalition cleanup (async callers run it on a blocking thread) and probe exit status; the provider executable search, the bounded setup probe and the bounded JSONL line transport each adapter words in its own messages.                                                                                                       | provider, owned-process (Windows)                                                                                                        |
| `sphyrna-owned-process`         | On Windows, the one constructor for the processes the app starts for its own work: command line, environment block, Job Object, pipes and `NUL`, creation suspended inside the job with only the listed handles, resume, ending the job and a bounded wait. It holds no policy: what may run, when, and with which environment stays with the caller. Empty elsewhere. | nothing of ours                                                                                                                          |
| `sphyrna-agent-endpoint`        | The agent endpoint (GEN-300): the loopback MCP listener, its request checks, the protocol and the definitions of its eleven tools, with GEN-301's and GEN-69's. It hands each credential and call to a handler the host connects to the engine, and knows nothing about Sessions.                                                                                      | contracts                                                                                                                                |
| `sphyrna-acp`                   | Agent Client Protocol client: JSON-RPC over an owned agent process, sessions, settings, session updates, permission requests and form elicitations, and what the ACP adapters share above the wire (prompt blocks, streamed replies, tool call items, Request bookkeeping). It names no agent.                                                                         | contracts, provider, runtime                                                                                                             |
| adapter crates                  | `sphyrna-codex`, `sphyrna-claude`, `sphyrna-antigravity` and `sphyrna-opencode`: provider protocol and policy translation. The Antigravity and OpenCode adapters also use `sphyrna-acp` (GEN-302).                                                                                                                                                                     | contracts, provider, runtime                                                                                                             |
| `apps/desktop/src-tauri`        | The binary: wires adapters into the engine and exposes it to the web view.                                                                                                                                                                                                                                                                                             | everything above                                                                                                                         |

Production dependencies preserve these boundaries: the engine never depends on an adapter crate or Tauri, adapters never depend on the engine, and the engine and the agent endpoint never depend on each other. A driver's headless integration tests may link the engine as a dev dependency; it is absent from the production dependency graph. Adapter protocol details are in each adapter crate's README. The production host registers the built-in Codex, Claude, Antigravity and OpenCode adapters and supplies the
factory for named profiles, which exist for Codex and Claude. The engine owns profile revisions and binds each Session to
its provider instance and native configuration directory. The runtime passes the selected
profile's home to each child and uses the same resolved executable search path for
provider discovery and launch. See [provider registry](specs/provider-registry.md) and
[provider checks](specs/provider-checks.md).

The mechanical check `pnpm check:rust-boundaries` walks declared normal/build
workspace dependency paths, including optional and target-specific declarations;
only dev edges are exempt. It rejects engine/queue-to-adapter/Tauri/desktop and
adapter-to-engine/queue paths. It checks external dependency names at each
workspace edge, without inspecting external package internals. GEN-64 owns the
checker; the [testing policy](testing.md#focused-engine-commands) owns commands
and limits.

### Engine module map

All engine state is one `State` behind one lock in `lib.rs`. Its fields are
grouped as store, shared data, per-Session data, live handles and fences.
A Session's live resources (attachment, steer and answer permits, title job,
restart offer) have one owner, `SessionLive`. Deletion reservations, admissions and
engine-wide jobs and shared runtimes stay in `State`. Sessions sharing a workspace run independently.
Every saved or published change goes through `Engine::transition`,
`Engine::publish` or, for an unsaved projection such as usage limits,
`Engine::publish_projection` in `lib.rs`; a module proposes changes and never writes
SQLite rows or the sequence itself, except the store modules named below.
Modules import what they use explicitly; only unit-test modules import the
parent wholesale. "Reads" and "writes" name `State` fields used directly.

| Module                                                         | Owns                                                                                                                                                                                                                                                                                                                                                                                                                                    | Reads                                                                                              | Writes directly                                                                                    |
| -------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `lib.rs`                                                       | `State`, the lock, the command function, running the version check and its fences, `transition`/`publish`, effects, shutdown and its ordering, stopping all live work                                                                                                                                                                                                                                                                   | everything                                                                                         | everything                                                                                         |
| `agent_credentials`                                            | Agent endpoint credentials: issuing one when an attachment opens, the token-hash index behind its own lock, the origin check against the runtime's root process and the processes below it (`sphyrna-runtime`'s `connection_owner`), the first origin refusal per credential for the local error log, revocation when the attachment's registration drops and when Quit begins                                                          | nothing; its own index                                                                             | its own index                                                                                      |
| `agent_calls`                                                  | The endpoint's gate (`Engine::accept_agent_credential`, the origin lookup on a blocking thread) and `Engine::agent_call`, the one entry for every answer: the attachment-generation check under the lock on a blocking thread, `capabilities`, `read_session`, `wait` and `stop_session` (the user's Stop command), and handing the other tools to their modules. `wait` holds only an event subscription and a timer between its reads | sessions, runtimes, provider checks, closing, store                                                | nothing                                                                                            |
| `agent_session_start`                                          | `start_session`: its own admission with explicit inputs, inheriting and never widening the caller's settings, the version check off the lock, and the Session, first Turn, creator and receipt committed only while the caller's Turn still works; `delegate` starts its child through it                                                                                                                                               | providers, provider checks                                                                         | nothing; proposes changes                                                                          |
| `agent_messages`                                               | `send_message`: steered, started or queued in one hold of the lock with the ceiling and receipt, the sender recorded on the Item or queued entry; a message from a parent to its settled child starts a new delegated task                                                                                                                                                                                                              | sessions, running tasks, recovery state, deletion reservations, closing, the updating gate, store  | nothing; proposes changes                                                                          |
| `agent_delegate`                                               | `delegate`: the delegation limits and the task, child Session, first Turn, child entry and receipt in one transaction                                                                                                                                                                                                                                                                                                                   | delegation limits, and what `agent_session_start` reads                                            | nothing; proposes changes                                                                          |
| `agent_tasks`, `agent_task_requests`                           | `task_status` and `task_cancel` for the caller's own tasks, reading a result acknowledging its delivery; `task_answer` answering a child's Request through the user's answer path, allowing an approval only at full access outside Plan                                                                                                                                                                                                | sessions, store                                                                                    | nothing; proposes changes                                                                          |
| `agent_task_wait`                                              | `task_wait` and a waiting `delegate`: an event subscription and a timer between reads, capped at the caller's provider's call length; the open waits and the child Requests each parent's agent was told of                                                                                                                                                                                                                             | store, open task waits                                                                             | open task waits, reported Requests                                                                 |
| `agent_pending`, `agent_introduction`                          | What else waits for the caller's agent, named in each reply, and the text that tells an agent where it runs                                                                                                                                                                                                                                                                                                                             | sessions, running tasks, reported Requests                                                         | nothing                                                                                            |
| `delegated_tasks`                                              | The delegated task record, the running tasks in memory, settlement from the child's last Turn, result delivery in the parent's queue, disposal, and archiving a parent once its tasks end                                                                                                                                                                                                                                               | sessions, running tasks, deletion reservations, providers, store                                   | the delivery hold and archive-after-tasks; running tasks follow its commits in `transition`        |
| `delegated_children`, `child_request_notices`, `delivery_push` | A delegated child in its parent: the entry's live progress and the child's Requests counted on the parent; the notice telling the parent's agent its child asks; pushing a result or notice into the parent's working Turn as a steer                                                                                                                                                                                                   | sessions, running tasks, open task waits, reported Requests, deletion reservations, closing, store | nothing; unsaved progress through `transition`, queue changes and steers proposed                  |
| `subagents`                                                    | A provider's own subagents as `subagent` Items under the launching Turn, with a live index from the adapter's child reference per runtime generation (GEN-68); delegated children reuse the entry                                                                                                                                                                                                                                       | sessions, store, closing                                                                           | the Session's live child index                                                                     |
| `admission`                                                    | Whether new work may start: each obstacle's words and what a first message, follow-up, restart continuation, limit continuation, queue head or an agent's start does with it (refuse, keep a failed Turn, pause or wait)                                                                                                                                                                                                                | draft, fences, recovery state, the updating gate                                                   | nothing                                                                                            |
| `session_state`                                                | One Session's loaded detail and its Turn/Item/Request indexes                                                                                                                                                                                                                                                                                                                                                                           | its own Session                                                                                    | its own Session                                                                                    |
| `session_live`                                                 | A Session's live resources and stopping that Session's live work (`SessionLive::stop`), used by stop-all and shutdown                                                                                                                                                                                                                                                                                                                   | live handles                                                                                       | live handles                                                                                       |
| `continuation`                                                 | Building a follow-up Turn (`SendMessage`, continue)                                                                                                                                                                                                                                                                                                                                                                                     | sessions, deletion reservations, recovery state                                                    | nothing; proposes changes                                                                          |
| `queue`                                                        | Queue commands, the queue kick and finding queue-only obstacles for its head                                                                                                                                                                                                                                                                                                                                                            | sessions, runtimes, providers, recovery state                                                      | queue kicks                                                                                        |
| `turn_start`                                                   | Building a new Turn, its user message and the provider start, shared by a first message, a follow-up and a queue head                                                                                                                                                                                                                                                                                                                   | providers                                                                                          | nothing; returns the Turn, Item and start effect                                                   |
| `steering`                                                     | Steer commands and settling a steer                                                                                                                                                                                                                                                                                                                                                                                                     | sessions, Session runtimes and steer permits                                                       | Session steer permits                                                                              |
| `question`                                                     | Answering approval Requests and questions                                                                                                                                                                                                                                                                                                                                                                                               | sessions, runtimes                                                                                 | nothing; proposes changes                                                                          |
| `restart_continuation`                                         | Restart offers, their countdown and automatic continuation                                                                                                                                                                                                                                                                                                                                                                              | sessions, settings, providers, closing                                                             | Session restart offers, restart readiness                                                          |
| `session_title`                                                | Generated Session titles and their jobs                                                                                                                                                                                                                                                                                                                                                                                                 | sessions, settings, providers                                                                      | Session title jobs, finishing title jobs                                                           |
| `organization`                                                 | Projects, Session order, pin and deletion after attachment cleanup                                                                                                                                                                                                                                                                                                                                                                      | sessions, projects, runtimes, recovery state                                                       | deletion reservations                                                                              |
| `session_archive`                                              | Archive and restore, and the inactivity sweep that archives quiet Sessions (GEN-45)                                                                                                                                                                                                                                                                                                                                                     | sessions, settings, order, selection, closing, store                                               | the archive sweep                                                                                  |
| `draft`                                                        | The draft target, model choice and draft inspection                                                                                                                                                                                                                                                                                                                                                                                     | draft, projects, providers, provider checks                                                        | draft generation, draft model/effort                                                               |
| `model_memory`                                                 | The model and effort last chosen per provider instance and model, recalled for a new draft or follow-up                                                                                                                                                                                                                                                                                                                                 | settings                                                                                           | nothing; proposes the saved setting                                                                |
| `reported_model_options`                                       | Efforts and labels a Session reported for models its catalog lists without them (OpenCode, GEN-302), saved per instance, merged into each check and shown at once                                                                                                                                                                                                                                                                       | settings, provider checks, draft                                                                   | listed models per instance                                                                         |
| `branches`                                                     | Branch list, switch and create for an open Session's or the draft's workspace (D-65): Git runs outside the lock and the binding is checked again; a switching worktree root is claimed so no Turn starts under it                                                                                                                                                                                                                       | sessions, draft, epoch                                                                             | branch switches                                                                                    |
| `default_runtime_mode`                                         | The runtime mode a new draft starts in, from the per-provider setting, moving an untouched draft when it changes, and moving a loaded Session's stored modes its provider no longer offers to its default (D-76)                                                                                                                                                                                                                        | draft, providers, settings                                                                         | nothing; proposes changes                                                                          |
| `provider_checks`                                              | Provider checks, startup checks, version observation                                                                                                                                                                                                                                                                                                                                                                                    | providers, checks, draft, fences, recovery state                                                   | check jobs, check fences, startup waiter                                                           |
| `provider_maintenance`                                         | Provider update notices, probes, installs and the updating gate                                                                                                                                                                                                                                                                                                                                                                         | providers, checks, maintenance, settings                                                           | maintenance, check jobs and fences                                                                 |
| `provider_profiles`                                            | Named provider profiles and their binding revisions                                                                                                                                                                                                                                                                                                                                                                                     | providers, fences                                                                                  | check fences, draft generation                                                                     |
| `provider_sign_in`                                             | Running a provider's own sign-in for an instance, its cancel and the recheck after it                                                                                                                                                                                                                                                                                                                                                   | providers, checks, maintenance, recovery state, closing                                            | sign-in runs                                                                                       |
| `provider_registry`                                            | Provider instances, adapters and profile bindings                                                                                                                                                                                                                                                                                                                                                                                       | its own registry                                                                                   | its own registry                                                                                   |
| `usage_limits`                                                 | Provider plan usage limits: reads after checks and on request, the refresh interval, merging Turn updates                                                                                                                                                                                                                                                                                                                               | providers, checks, maintenance, closing                                                            | its own entries, reads and interval                                                                |
| `resource_usage`                                               | Owned jobs by coalition and the work they serve (a Session's runtime, a shared runtime, the rest), and the sampler that runs only while the readout is watched: the plan is copied under the lock, processes are read on a blocking thread, samples are published under the lock                                                                                                                                                        | Sessions, runtimes, provider checks, closing                                                       | its jobs, watch, generation and sampler                                                            |
| `usage_history`, `usage_pricing`                               | The read-only usage history query: listing, caching, deduplicating, bucketing and pricing provider session history                                                                                                                                                                                                                                                                                                                      | providers                                                                                          | its transcript cache                                                                               |
| `provider_runtime`                                             | Attaching and replacing runtimes, supervising Turn execution and process loss, applying idle expiry and the quiet cap                                                                                                                                                                                                                                                                                                                   | Sessions, runtimes, provider launch identity                                                       | Session runtimes, finishing jobs                                                                   |
| `provider_continuation`                                        | Admission of Claude-initiated Turns and preparation of Codex task continuations                                                                                                                                                                                                                                                                                                                                                         | Session tasks, attachment generation, Turn and queue state                                         | active Turn and attachment after durable admission                                                 |
| `shared_runtime`                                               | Per-instance process reservation, replacement, idle expiry and Quit                                                                                                                                                                                                                                                                                                                                                                     | provider launch identity, shared runtimes, Session attachments                                     | shared runtimes and their finishing jobs                                                           |
| `background_tasks`                                             | Session-scoped task reads and Stop decisions, provider task updates, bounded output and attachment pins                                                                                                                                                                                                                                                                                                                                 | Session attachment generation, stored tasks                                                        | attachment task controls, final-output and queue holds                                             |
| `provider_ingest`                                              | Fencing Turn events by Session, runtime generation and active Turn, then turning them into entity changes                                                                                                                                                                                                                                                                                                                               | sessions, Session runtimes, providers                                                              | Session runtimes (usage, Turn start and settlement) and answer permits, via `transition` otherwise |
| `attachments`, `attachment_content`                            | Attachment intake, storage rows and prepared content                                                                                                                                                                                                                                                                                                                                                                                    | sessions, providers, closing                                                                       | its own rows inside the commit                                                                     |
| `turn_changes`                                                 | Per-Turn checkpoint windows, ordered under the lock, with capture and comparison on bounded workers                                                                                                                                                                                                                                                                                                                                     | sessions, runtimes, deletion reservations, closing, store                                          | its own windows                                                                                    |
| `managed_workspace`                                            | Engine-created workspace folders for first messages                                                                                                                                                                                                                                                                                                                                                                                     | draft, providers                                                                                   | nothing                                                                                            |
| `directory_identity`                                           | Whether a saved directory is unchanged and what a chosen folder resolves to; never called under the lock                                                                                                                                                                                                                                                                                                                                | nothing                                                                                            | nothing                                                                                            |
| `folder_reads`                                                 | Naming a command's folder reads, making them before the lock and checking under it that they still apply                                                                                                                                                                                                                                                                                                                                | draft, projects, providers                                                                         | nothing                                                                                            |
| `live_work`                                                    | Whether stopping the engine now would interrupt live work, asked before a window close that would quit                                                                                                                                                                                                                                                                                                                                  | admissions, sessions and their tasks                                                               | nothing                                                                                            |
| `live_fragments`                                               | Splitting live text fragments into published pieces                                                                                                                                                                                                                                                                                                                                                                                     | nothing                                                                                            | nothing                                                                                            |
| `live_output`                                                  | A running command's bounded output tail, kept in a UTF-8-aligned ring                                                                                                                                                                                                                                                                                                                                                                   | nothing                                                                                            | nothing                                                                                            |
| `history_store`                                                | The SQLite connection, schema, migrations, commits and receipts                                                                                                                                                                                                                                                                                                                                                                         | the store                                                                                          | SQLite                                                                                             |
| `background_task_store`                                        | Durable task records, per-Session and per-Item lookups and recovery of unfinished tasks                                                                                                                                                                                                                                                                                                                                                 | the store                                                                                          | SQLite through commit or recovery                                                                  |
| `history_index`, `history_canonical`, `history_recovery`       | Indexed paged-history rows, legacy conversion, startup recovery                                                                                                                                                                                                                                                                                                                                                                         | the store                                                                                          | SQLite inside a commit or at startup                                                               |
| `history_projection`                                           | The event batch prepared inside a commit                                                                                                                                                                                                                                                                                                                                                                                                | sessions, sequence, epoch                                                                          | sessions (applies changes)                                                                         |
| `history_read`, `history_live`                                 | Bounded history pages, merged with unsaved live work                                                                                                                                                                                                                                                                                                                                                                                    | store, sessions, runtimes, sequence, epoch                                                         | nothing                                                                                            |
| `session_preview`, `workspace_changes`, `editor`               | Session preview text, workspace change reads, opening an editor                                                                                                                                                                                                                                                                                                                                                                         | sessions, settings, store                                                                          | nothing                                                                                            |
| `workspace_files`                                              | Bounded read-only workspace tree and file reads for the side panel, outside the lock, with each Session's first folder identity                                                                                                                                                                                                                                                                                                         | sessions, epoch                                                                                    | nothing; its own read permits and identities                                                       |
| `local_errors`                                                 | The classified local error log                                                                                                                                                                                                                                                                                                                                                                                                          | nothing                                                                                            | its own log file                                                                                   |
| `measurement`, `measurement_store`                             | Measurement builds only (`measure` feature)                                                                                                                                                                                                                                                                                                                                                                                             | lock timing                                                                                        | its own output                                                                                     |
| `bin/sphyrna-measure-store`                                    | Builds generated stores for the measurement workloads                                                                                                                                                                                                                                                                                                                                                                                   | measurement store generator                                                                        | generated store files                                                                              |

### Other crate module maps

One line per source module, read from its code. Each crate's `lib.rs` holds
its public entry and the modules listed after it.

**`sphyrna-contracts`** (types shared by engine and UI; TypeScript is generated from them)

| Module                                 | Owns                                                                                                                       |
| -------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `lib.rs`                               | Ids, entities, commands, events, snapshots, the stored `Session` record and `SessionSummary`, `DraftState`; `typescript()` |
| `agent_calls`                          | What an agent asks through the agent endpoint and its answers; sent to agents, not generated into TypeScript               |
| `appearance`, `session_view`, `editor` | Saved preference values and their settings keys                                                                            |
| `attachments`                          | Message attachment kinds, inputs and prepared content                                                                      |
| `background_task`                      | Background task records, their header and output reads                                                                     |
| `branches`                             | The branch picker's list and switch requests and outcomes                                                                  |
| `session_archive`                      | A Session's archive state, its reason and the inactivity period                                                            |
| `history`                              | Bounded read-only projections of saved Session history                                                                     |
| `turn_progress`                        | Turn tasks and provider-reported usage                                                                                     |
| `usage_limits`                         | Provider plan usage windows and their snapshot entry                                                                       |
| `keep_awake`, `resource_usage`         | Keep awake's mode and the host's status; resource samples, their rows and coverage                                         |
| `usage_history`                        | The usage history query and its token, cost and source totals                                                              |
| `workspace_changes`                    | The workspace Changes snapshot and file changes                                                                            |
| `workspace_files`                      | Workspace folder pages and file reads for the side panel                                                                   |
| `local_errors`                         | The local error log snapshot                                                                                               |
| `bin/generate-contracts`               | Writes or checks `apps/desktop/src/generated/contracts.ts`                                                                 |

**`sphyrna-provider`** (the provider interface, no implementations)

| Module            | Owns                                                                                                                                                                                                                                                                                                                                           |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `lib.rs`          | The `Provider` and `RuntimeRegistry` traits, controls and the usage-limits read                                                                                                                                                                                                                                                                |
| `execution`       | Runtime and attachment generations, shared-host contract, Turn execution, idle loss and independent close                                                                                                                                                                                                                                      |
| `agent_endpoint`  | The agent endpoint grant a launch carries (address, credential and the introduction for a provider that does not read the server's), the server and tool names an adapter matches an approval against, the root process its credential is accepted from or its withdrawal, and the credential scrubbing every adapter applies to provider text |
| `protocol`        | `ProviderEvent` and the outcomes a provider reports                                                                                                                                                                                                                                                                                            |
| `background_task` | Background task controls (Stop, output reads), their channel and the events adapters report                                                                                                                                                                                                                                                    |
| `sign_in`         | Running a provider's own sign-in in an instance's configuration directory                                                                                                                                                                                                                                                                      |
| `compatibility`   | Version policy: compatibility floor and known-broken ranges                                                                                                                                                                                                                                                                                    |
| `maintenance`     | An adapter-proven install target and the installer interface                                                                                                                                                                                                                                                                                   |
| `title`           | The shared title request, prompt, schema and limits                                                                                                                                                                                                                                                                                            |
| `attached_input`  | The text block every adapter sends for an attached document                                                                                                                                                                                                                                                                                    |
| `usage_history`   | A provider's session history source, its line parser and usage records                                                                                                                                                                                                                                                                         |

**`sphyrna-runtime`** (owned provider processes and their discovery)

| Module                       | Owns                                                                                                                                                                                                   |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `lib.rs`                     | macOS runtime ownership through a private launchd job; owned spawns, probes and cleanup                                                                                                                |
| `executable_search`          | Where to look for a provider CLI                                                                                                                                                                       |
| `shell_path`                 | Background discovery of the login shell's PATH                                                                                                                                                         |
| `probe`                      | Running an owned, bounded noninteractive probe                                                                                                                                                         |
| `jsonl_transport`            | Reading and writing bounded JSON lines, including stdout draining for live runtimes with no Turn                                                                                                       |
| `stderr_tail`                | A bounded tail of a process's stderr, with agent endpoint credentials removed                                                                                                                          |
| `connection_owner`           | Whether a named process, or one below it in a bounded walk, holds a loopback TCP connection, for the agent endpoint's origin check                                                                     |
| `process_usage`              | One pass over this user's processes reading CPU time and physical footprint of those in owned coalitions, the app's own processes, an owned record's coalition and the power state that paces sampling |
| `provider_installation`      | Which installer owns a provider's executable                                                                                                                                                           |
| `sign_in`                    | Running a sign-in command as an owned job until it exits, is canceled or times out                                                                                                                     |
| `bin/bytebite-code-launcher` | The launcher binary for owned jobs                                                                                                                                                                     |

**`sphyrna-codex`** (the Codex adapter, `CodexProvider`)

| Module                                                   | Owns                                                                                                      |
| -------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| `lib.rs`                                                 | `CodexProvider`: executable choice, version check, provider messages                                      |
| `turn_run`                                               | Conversation attachment and Turn startup, control loop, terminal report and baseline for a reused runtime |
| `turn_connection`                                        | Ordered attachment I/O, background task controls and pre-prompt settings confirmation                     |
| `shared_host`                                            | App-server connection and attachment routes, RPC ownership, unload and process-loss fanout                |
| `runtime`                                                | The app-server process, its JSON-RPC and logging sink                                                     |
| `approval`, `mcp_approval`, `question`                   | Turning native approval, MCP elicitation and question requests into Requests and answers                  |
| `steering`                                               | Sending steers and settling their responses                                                               |
| `tool_activity`                                          | MCP and web tool work items                                                                               |
| `command_action`, `command_output_tail`                  | What a shell command did (read, list, search) and its retained output tail                                |
| `background_task`                                        | Codex background terminals, their controls and polling                                                    |
| `turn_progress`                                          | Task progress and Turn usage                                                                              |
| `title`, `title_configuration`                           | Generated titles and whether Codex's config allows isolated titles                                        |
| `model_name`                                             | A model's display name from a catalog slug                                                                |
| `compatibility`                                          | Codex's version policy                                                                                    |
| `usage_limits`                                           | Reading plan usage limits and the account update notification                                             |
| `usage_history`                                          | Token use from Codex rollouts under `sessions`                                                            |
| `attached_input`                                         | Codex's content for attachments                                                                           |
| `measurement`                                            | Measurement builds only: the app-server start line                                                        |
| `bin/sphyrna-scripted-codex` (with `bin/scripted_codex`) | A scripted Codex peer for tests                                                                           |

**`sphyrna-claude`** (the Claude Code adapter, `ClaudeProvider`)

| Module                    | Owns                                                                    |
| ------------------------- | ----------------------------------------------------------------------- |
| `lib.rs`                  | `ClaudeProvider` and its Turn handling                                  |
| `runtime`                 | The Claude CLI process                                                  |
| `stream`                  | Correlating streamed assistant messages and snapshots                   |
| `prompt_result`           | Which `result` frame settles this Turn                                  |
| `turn_settings`           | Resolving the selected model and applying live settings before a prompt |
| `tool_action`             | A tool use's Item title and action                                      |
| `background_task`         | Claude background tasks, their controls and notifications               |
| `model_name`              | A model's display name with its resolved version                        |
| `request`, `mcp_approval` | Pending approvals, MCP elicitations and questions, and their answers    |
| `turn_progress`           | Task progress and Turn usage                                            |
| `title`                   | Generated titles                                                        |
| `compatibility`           | Claude Code's version policy                                            |
| `usage_limits`            | Reading plan usage limits and the streamed rate-limit event             |
| `usage_history`           | Token use from Claude Code transcripts under `projects`                 |
| `attached_input`          | Claude's content blocks for attachments                                 |

**`sphyrna-agent-endpoint`** (the agent endpoint; no Sessions)

| Module           | Owns                                                                                                                                                   |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `lib.rs`         | `AgentCallHandler`, the one place each request's credential and call go, with the introduction sent on `initialize` and what else waits for the caller |
| `listener`       | `AgentEndpoint`: binding `127.0.0.1` on an OS-chosen port, serving, and closing with every open connection                                             |
| `request_checks` | `Host`, `Origin`, path, method and body-size refusals, the bearer credential and the `401`                                                             |
| `mcp_protocol`   | JSON-RPC: `initialize`, `ping`, `tools/list`, `tools/call`, notifications, and the definitions of the eleven tools                                     |

**`sphyrna-acp`** (the Agent Client Protocol client; no agent's names)

| Module           | Owns                                                                                                                                                                                                                                          |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `connection`     | `Connection`: the owned agent process and its root process, JSON-RPC requests, replies, notifications and agent requests with their ids kept as sent, agent endpoint credentials scrubbed from every frame read, idle output and process exit |
| `session`        | `initialize`, opening and loading a session with its HTTP MCP servers (`HttpMcpServer`), acknowledged settings, the prompt and its cancel                                                                                                     |
| `session_update` | Reading `session/update` notifications and keeping each tool call whole across partial changes                                                                                                                                                |
| `permission`     | Reading `session/request_permission` and building its responses                                                                                                                                                                               |
| `elicitation`    | Reading a form `elicitation/create` request into its fields and building its responses                                                                                                                                                        |
| `cancel_request` | Reading the request id an agent's `$/cancel_request` withdraws                                                                                                                                                                                |
| `request`        | Approvals, choice questions and forms as Requests, their cards and their native answers; each adapter names its agent and its own-words field (`RequestWording`)                                                                              |
| `tool_item`      | Tool calls as command, file change and tool work                                                                                                                                                                                              |
| `edit_patch`     | A patch between an edit's old and new text                                                                                                                                                                                                    |
| `streams`        | Reply and reasoning chunks as streamed items                                                                                                                                                                                                  |
| `prompt_blocks`  | Prompt content blocks for text and attachments                                                                                                                                                                                                |

**`sphyrna-antigravity`** (the Antigravity adapter, `AntigravityProvider`)

| Module            | Owns                                                                                                      |
| ----------------- | --------------------------------------------------------------------------------------------------------- |
| `lib.rs`          | `AntigravityProvider`, its checks, and the attached runtime with its conversation and settings            |
| `turn`            | One prompt: streamed replies and reasoning, tool calls, tasks, usage, Requests and Stop                   |
| `request`         | Antigravity's approvals and permission-method questions, and its form wording, on the shared Request code |
| `catalog`         | The model catalog from `agy models`                                                                       |
| `permission_mode` | The app's permission modes and Antigravity's `mode` setting                                               |
| `compatibility`   | Antigravity's version policy                                                                              |

**`sphyrna-opencode`** (the OpenCode adapter, `OpenCodeProvider`)

| Module            | Owns                                                                                                                                                                                                           |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `lib.rs`          | `OpenCodeProvider`, its executable search, checks, descriptor, work-mode catalog and runtime reuse key, and the attached runtime with its conversation, settings and the app's agent endpoint server (slice 7) |
| `turn`            | One prompt: streamed replies and reasoning, tool calls with their diffs, context and Turn usage, Requests, withdrawn requests, denials and Stop                                                                |
| `model_options`   | What a Session reports about the model it set: its efforts and every model's display name (slice 5)                                                                                                            |
| `request`         | Approvals answered with Allow once and OpenCode's form wording, on the shared Request code                                                                                                                     |
| `subagent`        | OpenCode's child sessions: their entries and work, their `agent` background tasks, and ending them all when Stop closes the process (D-76)                                                                     |
| `permission_mode` | Full access, the one mode OpenCode offers, and OpenCode's `build` agent (D-76)                                                                                                                                 |
| `catalog`         | The model catalog from `opencode --standalone models`                                                                                                                                                          |
| `command_catalog` | The slash menu's list: read from a conversation opened with no prompt and then removed, and passed on as a runtime's conversation reports it (slice 6)                                                         |
| `compatibility`   | OpenCode's version policy and reading `opencode --version`                                                                                                                                                     |

**`sphyrna-provider-test-support`** (test providers)

| Module                             | Owns                                                                                      |
| ---------------------------------- | ----------------------------------------------------------------------------------------- |
| `lib.rs`                           | `PeerCommand`, the commands sent to a scripted peer                                       |
| `agent_endpoint`                   | A scripted peer's real HTTP MCP call to the agent endpoint with the header it was given   |
| `process`                          | `ProcessProvider`, a provider that runs a peer process                                    |
| `liveness`                         | Shared process-liveness probes for test assertions                                        |
| `bin/sphyrna-fake-provider`        | The scripted fake provider                                                                |
| `bin/sphyrna-scripted-claude`      | A scripted Claude peer for tests                                                          |
| `bin/sphyrna-scripted-antigravity` | A scripted Antigravity peer for tests: `--version`, `models` and the ACP server           |
| `bin/sphyrna-scripted-opencode`    | A scripted OpenCode peer for tests: `--version`, `--standalone models` and the ACP server |

**`sphyrna-checkpoint`** (Git snapshots, Turn checkpoints, branches and workspace reads)

| Module                                           | Owns                                                                                                            |
| ------------------------------------------------ | --------------------------------------------------------------------------------------------------------------- |
| `lib.rs`                                         | Repository detection, checkpoints, baselines and restoring a handle from its hidden ref                         |
| `capture`, `workspace`, `workspace_scan`         | Capturing a checkpoint: hashing entries and finding special files Git omits                                     |
| `object_store`                                   | Publishing staged objects and a unique ref without following symlinks                                           |
| `git_process`                                    | Git subprocesses for capture                                                                                    |
| `repository_identity`                            | Binding worktree and Git directories before any operation                                                       |
| `path_spelling`                                  | A selected path's spelling on disk                                                                              |
| `working_changes`                                | Current Git state for workspace Changes                                                                         |
| `git_read`, `read_context`                       | Bounded read-only Git subprocesses with a private configuration                                                 |
| `working_file`                                   | Reading untracked entries without following symlinks                                                            |
| `turn_checkpoint`, `turn_capture`, `turn_budget` | Per-Turn checkpoints in app-owned scratch storage, their capture from a private index and their shared deadline |
| `branches`                                       | Local branch list, switch and create; never stashes, forces or touches remotes                                  |
| `checkout`                                       | Fast checkout inspection (branch, detached HEAD, linked worktree) from `.git` metadata without a subprocess     |
| `workspace_tree`                                 | Descriptor-relative access to a saved workspace for the Files tree and viewer                                   |

**`sphyrna-queue`** has one module, `lib.rs`: queue proposals from explicit
values; the engine owns observation, commit and execution.

**`apps/desktop/src-tauri/src`** (the Tauri host)

| Module                | Owns                                                                                                                                                                                                                              |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `agent_endpoint`      | Binding the agent endpoint as the engine starts, its gate and answers through `Engine::accept_agent_credential` and `Engine::agent_call`, closing it when Quit begins, and logging a failed bind or serve                         |
| `main.rs`             | Starting the engine, the Tauri commands the renderer calls, and quit with its stop limit                                                                                                                                          |
| `named_provider`      | Creating a Codex or Claude provider from a provider profile                                                                                                                                                                       |
| `background_worker`   | Running blocking command work; a failed worker returns the command's fixed text, never panic or cancellation text                                                                                                                 |
| `attachment_commands` | Picking, dropping and preparing attachment files                                                                                                                                                                                  |
| `external_link`       | Opening a web link in the system browser (`open_external_link`); anything but http or https is refused                                                                                                                            |
| `editor`              | Finding and launching the chosen editor                                                                                                                                                                                           |
| `window_appearance`   | Native light or dark and the window material                                                                                                                                                                                      |
| `window_close`        | Closing the last window, reopening and explicit Quit by the saved close preference, asking first when the close would stop live work                                                                                              |
| `keep_awake`          | Keep awake: the one macOS sleep assertion by the saved mode and the working Sessions, followed on its own engine subscription on one blocking thread, released at Quit; `read_keep_awake` and `keep-awake-changed` for the window |
| `renderer_events`     | Forwarding engine events to the WebView, batching consecutive appends into one message                                                                                                                                            |
| `measurement`         | Measurement builds only: aggregates for the WebView                                                                                                                                                                               |
| `acceptance`          | Acceptance builds only (no-ops otherwise): scripted providers, the isolated data directory, control files, the renderer pause, the Quit command, WebDriver, hidden windows and WebContent attribution                             |

## UI and engine seam

UI and engine boundaries hold whether one session or several build them. Record
the current writer in the [Linear package](workflows/tracking.md#working-an-issue)
and technical path boundaries in its active plan when applicable (D-36).

- **Contracts belong to the engine.** Ids, entities, commands and events are Rust types in the contracts crate. Their TypeScript types are generated (D-3) and never edited in the UI.
- **View types belong to the UI.** Each feature's `<feature>-view.ts` describes what a composite shows, for example a formatted time or a delivery state. View types are not engine state and do not have to match contracts one to one.
- **One mapping per feature.** When a screen is wired to the engine, one module per feature maps contracts to view types. Composites never import contract types or engine stores; screens hold the wiring ([STYLEGUIDE.md](design/STYLEGUIDE.md), "Layers").
- **States must agree.** A state a view type shows, such as an expired Request or a failed send, comes from the glossary or spec. Fixture placeholders remain provisional while the spec settles them. Keep the view aligned in the same change and put residual work where the [issue policy](workflows/tracking.md#where-work-belongs) directs it.
- **Samples are not contracts.** Fixture samples show what the UI can display. They are not evidence of engine behavior.
- **Current workspace reads are independent.** `read_workspace_changes` resolves the folder from Session identity, performs bounded Git I/O outside the engine lock and verifies the binding again. The real feature cache keeps each Session's last list, fences stale selections/epochs and refreshes on open, manual request, a Session switch, window focus and terminal Turn updates. Per-Turn counts come from Turn checkpoints ([changed files per Turn](specs/turn-changes.md)), not from this read. See [workspace Changes](specs/workspace-changes.md).
- **Background task reads are independent.** The background tasks source subscribes to Session task updates and owns the roster, historical header lookups and watched output. Session control carries the checkout and queue wait flags. See [background task reads](specs/provider-runtime-lifetime.md#slice-5-engine-and-host).
- **What the UI needs** from the engine, surface by surface, is listed in [engine-needs.md](design/engine-needs.md). Check a spec or contract against it.

## Simplifications against T3 Code

Each is a proposal the owner can reverse.

- **Desktop bridge.** The UI uses no network protocol to contact the engine. Commands go over Tauri's command bridge and events over its event channel. We keep the snapshot-plus-sequence subscription, because it is what lets the UI recover from a reload without a special case.
- **No clients, environments or wire versions.** One UI, one machine, always the same build as the engine.
- **Session hierarchy.** A Session holds Turns and Items. Native children and delegated tasks share presentation but have distinct lifecycles.
- **Entity updates and content fragments.** Metadata/completion updates carry one entity; text and command-output updates carry only appended fragments. No live event carries a whole Session.

## Orchestration across sessions

T3 Code has three separate mechanisms. Switching providers inside a session is deferred; the other two have separate inventory decisions:

1. **Switch with handoff**: changing providers inside a session and handing context to the new provider is deferred. Model and option changes within the same provider are kept when supported.
2. **Fork** ([draft](specs/session-fork.md), deferred past M2): start a new session from a point in another on the same provider, with the ability to transfer the result back.
3. **Delegated tasks**: an agent uses an app-provided tool to start a child session with a selected provider and model and receive its result. The tools come from the agent endpoint, one local MCP server for every provider (D-72, [agent endpoint](specs/session-delegation.md#agent-endpoint)).

## Open questions

Checkpoint detection and initial baselines for folders that become Git repositories
remain open. [Session worktrees](specs/session-worktrees.md) shipped in M2. Automatic isolation for delegated children remains separate. Claude protocol decisions are agreed (D-44)
and the Claude adapter runs through the provider boundary in the production
host ([GEN-15](https://linear.app/gencberke/issue/GEN-15)).

## Paged history

The owner selected paged history over a separate full-detail lazy-loading stage
on 2026-11-13. D-34 also accepts detecting cold corruption on first access while
retaining the existing storage-error policy. D-38's correction clarifies simple
upward conversation loading after the broad visual draft was rejected. The
recorded delivery included the schema v8 store, indexed read commands and
a top-edge loader. The owner accepted the result in scope on 2026-11-15
([GEN-11](https://linear.app/gencberke/issue/GEN-11)).

The domain behavior lives in [paged-history.md](specs/paged-history.md), the exact read/event seam
in [the contract](specs/paged-history-contract.md), and engine/UI/integration responsibilities in
[the historical brief](archive/paged-history-brief.md). Summary startup and indexed command-receipt lookup are
included in that package. Turn overviews, nested work/receipt pages and versioned
text chunks prevent a long Session, one large Turn or one output from forcing a
full history load; authoritative live controls remain independent of the viewport.

The active visual proposal is only a small top-edge loading indicator followed
by the preceding Turn, preserving the viewport anchor. The semantic render-index,
manual body-navigation and clipboard-job expansion is withdrawn. Reconcile the
remaining internal read/render proposal with ordinary content presentation; the
[replacement draft](design/paging-states.md) describes the built states.

Preserve the single writer, atomic migration/receipts, completed-content-only
persistence and owned-runtime recovery. Reads need real index bounds and live
sequence fences; clipping a full decoded Session or retaining every visited page
would not satisfy the design. Active provider-work memory and the full list of
Session summaries are measured separately from cold historical content.

The earlier two-stage brainstorm is superseded by this one integrated paging
proposal. No retention/deletion policy, provider context compaction or dependency
replacement has been introduced. Acceptance and read/memory measurements are
specified in the package; the measured results are in the journey record's
foundation completion entry.
