> Historical snapshot preserved on 2026-12-12. Original links, assignments,
> permissions and observations refer to their original checkout and date.
> Start with [current status](../status.md) and the [map](../README.md).

# Hardening the assembled M1 app before M2

Status: active

The owner agreed the scope and order on 2026-11-20 after the M1 closeout
review and [two reviews of this plan](#the-critique-and-what-it-changed).
The round starts from the assembled, reviewed M1 implementation. It makes
daily use more reliable and prepares the code for M2. Packaging and formal
acceptance of the installed app follow the round. The owner assigns
implementation separately. The sizing is preserved in this plan and in
[GEN-66](https://linear.app/gencberke/issue/GEN-66). Follow
[GEN-245](https://linear.app/gencberke/issue/GEN-245) for pre-M2 hardening and
[GEN-29](https://linear.app/gencberke/issue/GEN-29) for installed acceptance.
[GEN-55](https://linear.app/gencberke/issue/GEN-55) indexes earlier structure
work. Measurement and the cross-Session check are in
[GEN-62](https://linear.app/gencberke/issue/GEN-62) and
[GEN-187](https://linear.app/gencberke/issue/GEN-187).

The earlier contents of this file, a research scan at `5ae29b7`, are in Git
history at `c8183ce`. What still holds is folded in below.

Use the [architecture summary](../architecture.md#planned-structure-changes)
for the current boundaries, [order and ownership](#order-and-ownership) for
the agreed sequence and [implementation review](#implementation-review) for
the recorded outcomes. The source observations below describe the start of the
round. Current assignments and remaining work are in Linear.

## What the owner asked for

- M1 hardened: reliable and fast in single-Session daily use.
- The architecture clean. Clean means one place per rule and visible ownership,
  not more layers. No technical option is excluded in advance.
- M2 built on the same base. The first M2 capabilities the owner wants are
  parallel independent Sessions, delegation to a child Session, Sessions that
  message each other, and a child on another provider than its parent.
- Packaging waits until after this round.

## What the source shows

Starting assessment, scanned read-only on 2026-11-20 at `c8183ce`; the fixes that landed afterwards,
up to `8f408ec`, are reflected where they changed a statement. The critique
reread the source at `1e55528`. Items marked "lead" were rechecked by the lead
session. Speed observations in this assessment predate the
[recorded baseline](https://linear.app/gencberke/issue/GEN-62).

### Known defects

Found by the critique. The lead session confirmed each code path and reran
nothing.

| Defect | Where | Issue |
| --- | --- | --- |
| A message whose reply was lost is sent again under a new command id, so it is queued twice. The engine recognises a repeat only by its id. Settings already retry with the same id | `apps/desktop/src/app/composer-flow.ts:249`, `crates/sphyrna-engine/src/lib.rs:1333` | [GEN-150](https://linear.app/gencberke/issue/GEN-150) |
| Selecting a Session while the connection renews counts the renewal as finished. A question that reaches that Session meanwhile shows no card until the reader leaves and returns | `apps/desktop/src/app/session-controller.ts:101`, `520` | [GEN-151](https://linear.app/gencberke/issue/GEN-151) |
| A failed write blocks sidebar navigation, uncached history and saved attachments. Periodic provider installation discovery can still start while the fault is active | `apps/desktop/src/app/session-controller.ts:510`, `crates/sphyrna-engine/src/lib.rs:1376`, `history_live.rs:73`, `attachments.rs:205`, `provider_maintenance.rs:255` | [GEN-152](https://linear.app/gencberke/issue/GEN-152) |
| Three native migration cases expect schema 8; the app writes 9 | `crates/sphyrna-engine/src/attachments.rs:24`, `tests/native/session-foundation.mjs:99` | [GEN-153](https://linear.app/gencberke/issue/GEN-153) |

At `315af52` the follow-up review reproduced the background check with the
Rust engine, a temporary SQLite store and a scripted provider. After SQLite
refused a receipt write, the reviewer advanced the test clock past the discovery
cache lifetime. Discoveries rose from one to two while the storage fault was
still present. The installer ran zero times.

### Engine

| Observation | Where |
| --- | --- |
| One lock guards all engine state (37 fields) and the only SQLite connection | `crates/sphyrna-engine/src/lib.rs:82`, `284` (lead) |
| Every commit is a rollback-journal transaction with a full sync, inside the lock | `history_store.rs:267-270` (lead) |
| A durable provider event costs one lookup before the transaction, the transaction, and a reread for publishing, all inside the lock. Part of that reread checks what will be published before the commit is final. Live text fragments use no SQL | `lib.rs:926-971`, `1112-1143`, `1207`, `history_store.rs:394` (lead) |
| History page reads run their SQL inside the same lock | `history_live.rs:68` (lead) |
| File-system calls (`canonicalize`, `is_dir`, `mkdir`) and attachment reads run inside the lock | `continuation.rs:108`, `queue.rs:223`, `418`, `managed_workspace.rs:27`, `attachments.rs:261` |
| Every send runs a provider `--version` probe on a new OS thread with its own async runtime, then starts a new provider process and resumes the conversation (D-31). The lock is released while the probe runs | `lib.rs:1265`, `2248`, `crates/sphyrna-codex/src/lib.rs:276`, `493`, `crates/sphyrna-claude/src/lib.rs:343`, `515` (lead) |
| The command function is about 1,140 lines. StartSession (about 185 lines), Interrupt (about 70) and admission revalidation (about 215) decide inline; only queue commands use a pure decision | `lib.rs:1326-2466` |
| Stop revokes the steer permit before its commit and the answer permit after it, in the effect step. An answer already being written to the provider can end with an unknown result | `lib.rs:2131`, `2548` (lead), `docs/specs/question-requests-draft.md:51` |
| A refusal is stored under its command id like an acceptance, including a temporary one such as "the provider is updating" | `lib.rs:2397`, `queue.rs:24` (lead) |
| Work starts through several paths: host dispatch, queue start with its own admission and a direct start, the restart timer, the runtime-finished waiter, title, check and maintenance jobs. There is no shared path for work that follows a commit | `queue.rs:548` (lead), `lib.rs:2636`, `restart_continuation.rs:157` |
| A Session's live resources (runtime, permits, title job, restart offer, workspace claim, queued admission) sit in engine-wide maps; `SessionState` holds data only | `lib.rs:82-120`, `session_state.rs:8` |
| Copies of one rule: the fragment splitter (3), stop all live work (2 near-identical, a third overlapping), directory unchanged (3), the "provider is updating" check (about 16 call sites), recovery state matched by message prefix (2) | `lib.rs:792-879`, `1214`, `2828`, `history_projection.rs:354`, `provider_maintenance.rs:94`, `provider_checks.rs:98` |
| About 20 places index or unwrap state data under the lock. A panic there poisons the lock; every later command fails, and guards that lock while unwinding would abort the process | `lib.rs:222-257`, `provider_checks.rs:329`, `lib.rs:307`, `382` |
| Two Sessions in different folders can work at once today. Two Sessions in one folder cannot (D-30) | `lib.rs:129` (lead) |
| Sessions have no relation to each other in contracts or schema. The start request carries no Session or Turn identity | `crates/sphyrna-provider/src/lib.rs:21` (lead) |
| Fifteen production modules import everything from the parent | scan at `5ae29b7` |

### Adapters, runtime and host

- A Codex event that names another thread fails the Turn
  (`crates/sphyrna-codex/src/lib.rs:876`, lead). The Turn launch does not turn
  Codex's own subagents off, so a user configuration that enables them may
  break a Turn. Not reproduced.
- MCP consent is answered or declined with a visible reason since `4a28805`
  ([GEN-144](https://linear.app/gencberke/issue/GEN-144),
  [GEN-138](https://linear.app/gencberke/issue/GEN-138), both In Review). Any
  other blocking Claude request still fails the Turn
  (`crates/sphyrna-claude/src/lib.rs:976`, lead).
- Job cleanup and `launchctl` calls block async workers; a cleanup error
  replaces the first error in the Codex, Claude and installer paths
  ([GEN-149](https://linear.app/gencberke/issue/GEN-149)).
- The installer's wait before installing ends as ready when the app is
  closing, so the flow can go on towards the install call after Quit
  (`crates/sphyrna-engine/src/provider_maintenance.rs:564`, `696`; read by the
  lead, not reproduced).
- The Claude adapter has no watchdog for the process exiting; host shutdown
  awaits the engine without a limit; the five-second runtime connection limit
  can expire while macOS shows a folder-consent prompt.
- The JSONL transport, the executable search and the version probe exist once
  per adapter and have drifted. The shared provider crate knows both
  providers' attachment encodings. The Codex `run` function cannot be
  formatted.
- The host has two error mappings; some commands record local errors, others
  return raw text.

### UI

| Observation | Where |
| --- | --- |
| One controller with one listener list; any change re-renders the whole Session screen, Settings included. Done under [GEN-175](https://linear.app/gencberke/issue/GEN-175): the controller publishes narrow views (sidebar, frame, selected Session, composer) and the screen's parts each subscribe to theirs | `app/session-controller.ts`, `app/view-store.ts`, `screens/session-screen.tsx` |
| Each streamed fragment recomputes the byte cost of every resident row and re-sorts the rows of its page | `app/history-page-state.ts:236-249` (lead) |
| Live detail exists only for the selected Session; events of other Sessions are dropped apart from summary fields | `app/session-history-state.ts:380`, `app/session-control-state.ts:152` (lead) |
| App-wide single slots: two error slots, `sending`, `configuring`, the Changes panel's Session, the revert operation | `app/composer-flow.ts:17-23`, `real-source/work-control-source.ts:84` |
| Three readers each call `read_settings` and fence their own sequence. Done under [GEN-175](https://linear.app/gencberke/issue/GEN-175): one settings store reads once and feeds the three views | `real-source/settings-store.ts` |
| `session-screen.tsx` is 1,035 lines and holds derivation, command construction, effects and copy next to composition. Extractions done under [GEN-175](https://linear.app/gencberke/issue/GEN-175): the per-Session view, its timeline and dock, the composer, attachment inspection and the navigation and menu commands live in their own screen modules, and copy left `screens/` for the wording modules of the components that render it | `screens/session-screen.tsx`, `screens/open-session.tsx`, `screens/session-composer.tsx`, `screens/attachment-inspection.tsx`, `screens/session-commands.ts` |
| Every feature is written twice: 17 port files, and a 1,276-line mock world that simulates engine rules; the controller and screen branch on mock-only capabilities. Done under [GEN-173](https://linear.app/gencberke/issue/GEN-173): the mock world, its ports and the mock-only branches are gone | `app-source/`, `mock/mock-world.ts` (removed) |
| Lint enforces import boundaries but not copy, state or effects in `screens/`. Done under [GEN-175](https://linear.app/gencberke/issue/GEN-175): lint rejects `app/` importing `components/`, copy in `screens/` (JSX text and literals on copy props or copy keys) and `useState`, `useReducer`, `useEffect` and `useLayoutEffect` in screens. The allow-list is broader than layout effects: nine screen files that still hold paging, preview loading, drop listening, layout effects or the frame's own UI state are listed with their reasons, and no other screen file may add state or effects | `eslint.config.mjs` |

### Tests and evidence

- The two-folder native case routes an approval to the correct provider
  process and stops one Session while the other continues
  (`tests/native/session-foundation.mjs:250`). Codex C4 already stops a Turn
  with a pending approval and verifies cancellation, zero answers sent and no
  file written (`tests/native/codex-deterministic.mjs:287`). Claude covers
  approval, question and ordinary Stop (`tests/native/claude-sessions.mjs:67`).
  Its remaining cases include Stop during a pending approval, Stop while a
  command has child processes, and a withdrawn request
  ([GEN-104](https://linear.app/gencberke/issue/GEN-104)). Three simultaneous
  streams are a separate workload.
- No engine-level test runs two Sessions at once. `detail-stream-cost`
  measures the app's history path over a scripted reader, not the engine.
- Four in-crate test modules reach private engine state
  (`history_paging_tests.rs` locks state 33 times and runs 141 SQL calls).
  Eight of the twelve public-interface test files also open SQLite directly.
- Native runs record their source identity and include the closeout's flows
  since `a69c77b`. The full run on the tree that goes to acceptance is still
  missing ([GEN-148](https://linear.app/gencberke/issue/GEN-148)).
- Test files are not type-checked
  ([GEN-105](https://linear.app/gencberke/issue/GEN-105)).

## Direction

1. **Keep one engine lock and one writer; move out what does not need them.**
   The lock being single is not the problem. The SQLite write, the sequence
   number and the preparation of what is published protect each other inside
   one transaction, and they stay there. What moves out first is file-system
   work and attachment preparation, with the result checked again under the
   lock. The version probe already runs outside the lock; its cost is a
   thread, an async runtime and a process on every send. A read connection and
   grouped commits are separate experiments, each with its own test (see
   speed). Per-Session locks or actors are considered only if, with three
   Sessions streaming and history being read, Stop misses its budget and the
   delay is shown to be waiting for the lock.
2. **One owner for a Session's live resources.** Runtime, permits, title job,
   restart offer, workspace claim and queued admission belong to one structure
   per Session. "Stop this Session's live work" exists once; stop-all and
   shutdown call it.
3. **One admission check and one path for the engine's own follow-up work.**
   A direct send, queue start and restart continuation use the same check; the
   same obstacle refuses the direct send and leaves a queue head in place. Work
   the engine gives itself goes through one path, scoped to the paths that
   exist today. No stored event log or outbox is added (D-27). Derived command
   identifiers are not a general answer: a temporary refusal is stored under
   the command id, so a later attempt needs its own id, and a startup sweep
   finds only what a durable record names. What M2's result delivery needs is
   designed with that feature.
4. **Decisions as plain functions where the races live.** Three families get a
   decision that receives only its inputs and returns changes, receipt and
   effects, the shape `sphyrna-queue` already has. Simple settings commands
   are not reshaped only to turn the command function into a pure router.
5. **UI state keyed by what it belongs to.** Transient state belongs to a
   Session or a draft. Background Sessions keep their status and pending
   request count. A renewed connection rereads the selected Session's
   answerable requests. Subscriptions are narrow, so a fragment re-renders
   its row and a keystroke re-renders the composer.

This adds two structures (the live-resource owner and the decision functions)
and removes more than it adds: copies, ad hoc entry paths, single slots and
the second implementation in the mock world
([D-56](../decisions.md#d-56-hardening-round-choices-before-the-critique)).

### Reopened, and still excluded

The owner lifted the earlier limits on 2026-11-20. Each reopened item still
needs numbers from the measurement workstream before it is built.

- **Allowed where the numbers call for it (D-56):** write-ahead logging with a
  read connection; grouped commits; keeping an idle provider runtime for the
  next message. The last needs its own spec, which returns to the owner with
  the numbers; D-31 stands until then.
- **Still excluded:** a stored event log or outbox, an event bus, a new UI
  state library, a repository-trait framework, per-Session actors (see
  direction 1), and any M2 feature.

GEN-66 sizes the remaining changes against the reviewed M1 build. GEN-55
tracks bounded structure changes. D-56 supplies the conditions for storage
experiments and a separate runtime-reuse spec.

## Workstreams

In the order they should start. Sizes are for agent work: small is up to half
a day, medium about a day, large more. They are estimates.

### Starting state and known defects

GEN-150, GEN-151 and GEN-152 are the first implementation work. Each starts
with a failing regression and passes its focused checks before formal M1
acceptance. The owner can try the assembled app while these fixes progress.

- **Retrying a message (GEN-150).** Retry the original send, queue or steer
  with its command id, text, attachments and intended target. If the engine
  committed it and the reply was lost, the retry leaves one message. A
  definite refusal followed by a successful send also leaves one. Two
  deliberate, accepted sends of the same text leave two. Cover the first
  message of a new Session through the real composer and source. If draft A
  was committed and the user has since configured draft B, resolve A's
  receipt and preserve B's text and attachments. If A never reached the
  host, retrying it must never open a Session in B's workspace or with B's
  provider.
- **Reconnecting while switching Sessions (GEN-151).** Delay the replacement
  snapshot, switch from A to B and deliver a request to B during the gap.
  When the snapshot arrives, B's pending count and answerable card agree
  without another selection. Only B's controls are reread.
- **Reading after a failed write (GEN-152).** Save two Sessions, select A
  and make a settings write fail in SQLite. Without restarting, select B
  from the sidebar, open an uncached history page and read a saved message
  and its attachment. Browsing preserves the stored unread flag and writes
  no receipt. New work and answers stay unavailable. A genuine read failure
  still reports the affected data as unreadable. With a provider already
  checked, advance the clock past the discovery cache lifetime while the
  write fault is active. No new provider probe or job starts and cleanup of
  previously owned processes can finish.
- **Migrating old history (GEN-153).** Before the first full native run,
  bring all three migration cases up to the current schema and verify that
  content, identifiers and receipts survive. Retain each old-schema fixture.

### Measurement and safety net

Everything after it depends on its numbers. This is GEN-62 with the tests the
later workstreams need.

- **Release measurement.** First provide a benchmark command that builds,
  stages and runs the release-profile host, launcher and scripted providers
  without packaging. The existing native builder passes `--debug` and its
  runner stages `target/debug` even with `--built`
  (`scripts/native-build.mjs:24`, `scripts/native-acceptance.mjs:130`).
  Record the source revision, build profile, features and hashes of the
  binaries actually run. Use the same configuration and fixed generated
  store sizes for paired measurements. Report normal startup and first
  startup with a schema migration separately.
- **Single-Session baseline:** cold start to a usable window; a send split
  into app preparation, version probe, provider process start and first
  output; Stop and an answer while a stream runs, from the click to the
  engine's durable acceptance and to its appearance on screen, with the
  provider's confirmation measured apart; commit time per durable event; lock
  wait and hold time behind a build flag.
- **Streaming** counts three things apart: items in the Session's history,
  items resident in memory (the contract's limit is 1,000 entries or 16 MiB,
  `docs/specs/paged-history-contract.md:205`) and rows drawn. The same total
  text is streamed as many small and as few large fragments.
- **Memory:** a 5 MiB output opened and closed repeatedly. Retained text and
  DOM nodes are counted, and host and web-content process memory are watched
  apart with time to settle; the existing sampler reads the operating
  system's figure, which lags (`tests/native/history-resource-sampling.mjs:71`).
- **Three Sessions at once.** Extend the two-Session case with three streams
  and a history read under way. Check that approvals, Stop, errors and queues
  stay with their Session. Use the existing Codex approval/Stop case and add
  the missing Claude cases identified in the test inventory.
- **Tests that pin today's rules before they move:** each admission-race
  refusal by message, both permits around Stop and answers, queue start
  against a direct send, the update gate for every command it guards.
- **Trust in the suite:** tests that can pass without checking
  ([GEN-101](https://linear.app/gencberke/issue/GEN-101)), mock results counted
  as real-app evidence
  ([GEN-103](https://linear.app/gencberke/issue/GEN-103)), fixed waits in the
  touched tests ([GEN-106](https://linear.app/gencberke/issue/GEN-106)), what
  GEN-104 still lacks, and type-checked test files before contracts move
  (GEN-105).
- **Result:** a table of numbers on GEN-62 and a ranked list of what is slow.
  That list decides which items of the speed workstream are built.

Medium to large; low risk. No product change.

### Crash safety and truthful failure

- State access under the lock returns a refusal where it could panic.
- A panic under the lock puts the engine in a visible failed state that asks
  for a restart. Guards do not lock while unwinding.
- Bounded waits: host shutdown, a Claude exit watchdog, the runtime connection
  limit against the consent prompt.
- After Quit, an install that has not started does not start. A time limit
  alone does not meet this (GEN-149).
- The first error is reported together with a cleanup error (Codex, Claude,
  installer; GEN-149).
- A Codex event from another thread does not fail the Turn.

Medium; low risk. Independent of the structure work.

### One rule, one place

Behavior-preserving consolidation in the engine.

- Merge the copies listed above. The "provider is updating" check becomes one
  admission gate; the four race fences become one value; recovery state
  becomes an enum.
- Write the engine's module map: what each module owns and what it may read.
  Replace wildcard imports of the parent with explicit ones, a module at a
  time. Group `State` into shared data, per-Session data, live handles, store
  and fences, without changing the lock.
- Give a Session's live resources one owner (direction 2).
- The small moves from the earlier scan: the approval answer beside the
  question code, a `Command::session_id()` accessor, the unreachable
  `SessionRemoved` arm.

Medium to large; low to medium risk.

### Decisions as functions, in three parts

The large one, and where today's race protection lives. Each part moves with
its own behavior tests and gets a lead review.

1. **The first Turn and its user message**, shared by StartSession and
   SendMessage.
2. **One admission check** for a direct send, queue start and continuation.
   The same obstacle refuses the direct send and keeps the queue head in place
   (`docs/specs/queued-messages-draft.md:34`). The pinning tests show three
   differences today (`crates/sphyrna-engine/tests/admission_races.rs`,
   `queue_start_admission.rs`): the same obstacle is worded differently on
   the two paths, a failed version check on a follow-up is accepted with a
   failed Turn instead of refused, and the queue head waits unpaused while
   the provider updates (as `docs/specs/provider-checks.md:194` says). This
   part settles each in its spec before the checks merge.
3. **Stop, answer and steer racing each other.** The two permits behave
   differently today and both are pinned first: the steer permit is revoked
   before Stop's commit, the answer permit after it, and an answer already
   being written can end with an unknown result.

The engine's own follow-up work goes through one path, scoped to today's paths
(direction 3). Settings and provider commands stay as they are unless one of
their rules is duplicated.

Large; medium to high risk.

### Contracts and documents settled

- Contracts: unused exports (`EntityUpdate`, `SessionDetail`), one name for
  "draft" and "setup", consistent optional lists in the snapshot, `Session`
  against `SessionSummary`.
- The two code discrepancies left on
  [GEN-111](https://linear.app/gencberke/issue/GEN-111) after `8f408ec`
  reconciled the documents: the searched location in Claude's missing-binary
  message, and the in-place edit Workspace Changes can miss.
- Old stage codes leave the live documents
  ([GEN-53](https://linear.app/gencberke/issue/GEN-53)).
- `docs/architecture.md` gains the module map and closes its table of planned
  structure changes.

Medium; low risk. Runs beside the others.

### Speed and memory, by measurement

Each item is built only if the baseline ranks it and a paired run shows a
gain. "No change needed" closes an item.

- **Fixed cost of a message:** the thread, async runtime and probe process
  started on every send; a probe result reused for a short time; an idle
  runtime kept for the next message for a bounded time. The last is the
  largest candidate and the riskiest. It touches process ownership and
  cleanup, and it changes how long a session-scoped approval lives, so its
  permission behavior is tested together with its gain. It needs a spec and
  reopens D-31.
- **Engine write path:** the lookup and reread, only where they do not check
  what is published.
- **A read connection with write-ahead logging**, as its own experiment. Its
  test: a history page is read while new text arrives for the same message and
  the message completes. The UI receives one consistent revision or repeats
  the read (`docs/specs/paged-history-contract.md:297`); older stored content
  never gets a newer sequence number, which could lose live text.
- **Grouped commits**, as a separate experiment. Task and usage updates each
  write a copy of the same Turn record (`provider_ingest.rs:164`), so holding
  two and writing the last must not drop the other's change. The experiment
  names which intermediate values may be lost. A completed message, an
  approval, an answer and a terminal state keep their durability
  (`docs/specs/durable-history.md:40`).
- **Lock:** file-system calls and attachment preparation outside it, checked
  again under it; the Session summary cloned only for durable events.
- **UI streaming:** per-fragment work that does not grow with the rows in
  view; narrow subscriptions; memoized Turn rows.
- **Memory:** multi-megabyte output and very large diffs
  ([GEN-35](https://linear.app/gencberke/issue/GEN-35)); text the Codex adapter
  stores and never reads.
- **Startup:** only if its number is over budget.

Unknown until measured; single items are small to medium, runtime reuse is
large.

### UI state

- Transient state keyed by Session or draft
  ([GEN-147](https://linear.app/gencberke/issue/GEN-147) fixes the visible part
  first); one settings store in place of three readers
  ([GEN-145](https://linear.app/gencberke/issue/GEN-145) fixed the refusal
  case).
- The controller split into narrow stores: sidebar and snapshot, the selected
  Session's view, composer, settings. One small live record per Session.
- `session-screen.tsx` reduced by four extractions: the per-Session view
  model, navigation and menu commands, attachment inspection, composer wiring.
  Copy leaves `screens/`. Lint rules cover copy, state and effects in
  `screens/` and `app/` importing `components/`.
- The history view lifecycle and the selection queue, with the open history
  fixes ([GEN-97](https://linear.app/gencberke/issue/GEN-97),
  [GEN-98](https://linear.app/gencberke/issue/GEN-98),
  [GEN-100](https://linear.app/gencberke/issue/GEN-100),
  [GEN-107](https://linear.app/gencberke/issue/GEN-107)).
- The mock world retires as a second implementation (D-56): its tests move to
  the real source over a scripted connection, the mock-only branches leave the
  controller and screen, and fixtures stay as the design previews. Done under
  [GEN-173](https://linear.app/gencberke/issue/GEN-173).

Large; medium risk. Any visible difference goes to the owner In Review.

### Adapters and host

- Shared: JSONL line reading, executable discovery, the version probe and
  process cleanup. Attachment encoders move to their own adapters; job cleanup
  leaves the async workers.
- Per protocol: whether a notification belongs to another conversation, and
  how a request that waits for an answer is declined. The rule is written once
  in the specs; the code stays with each adapter.
- The Codex `run` function and request handler split.
- One host error mapping; acceptance wiring in its own module.

Medium; medium risk.

## Order and ownership

Starting state and known defects first, then measurement and safety net. Then
two lanes that touch different paths:

- **Engine lane** (`crates/`, `apps/desktop/src-tauri`): crash safety, one
  rule one place, decisions as functions, then the engine items of speed.
- **UI lane** (`apps/desktop/src`, `tests/app`): UI state, then the UI items
  of speed.

Adapters and host follow crash safety in the engine lane or run as a third
lane. Contracts and documents run beside them. `tests/native` and `scripts/`
have one writer at a time. Engine and UI changes go behavior by behavior in
small parts. The owner assigns sessions; the lead session is the completion
owner and reviews each workstream when it ends, not only the round, because
the closeout review found its defects after every issue was Done.

At round close, repeat the release measurements, decide whether the single
lock meets the budgets and run the full native suite on the hardened tree
with the owner's word. [Packaging](https://linear.app/gencberke/issue/GEN-28)
follows. [GEN-148](https://linear.app/gencberke/issue/GEN-148) requires
full native evidence for the source that goes to acceptance. Use the closing
run if it covers that source. If the acceptance revision changes, obtain the
required evidence for that revision under D-48.

[Formal M1 acceptance](https://linear.app/gencberke/issue/GEN-29) closes
after the focused defect checks, packaging and acceptance-tree native evidence.
The owner accepts the daily workflow in the installed app with both Codex and
Claude Code. Manual checks can proceed throughout the round.

In Linear the steps become sub-issues of GEN-55, each with its affected
journeys, checks and owner, as GEN-66 requires.

The next implementation assignments are the first three defect fixes. The
lead records each implementation review against the assembled revision and
the affected behavior.

## Budgets

Accepted by the owner on 2026-11-20 as the working targets (D-56). They have
no measured basis yet and describe what a person notices; a target the first
measurement shows to be out of the app's hands goes back to the owner.

| What | Budget | Measured as |
| --- | --- | --- |
| Cold start to a usable window on the large generated store | 1 second | Release build, fixed store; a start that migrates the schema is reported apart |
| Sphyrna's own share of a send | 300 ms | App preparation and version probe; provider process start and first output are reported apart |
| Longest frame while streaming in a Session of 2,000 items | 50 ms | Items in history, resident items and drawn rows counted apart; small and large fragments |
| Stop or an answer shown as accepted, with three Sessions streaming | 100 ms | Click to the engine's durable acceptance on screen; the provider's confirmation apart |
| Engine lock | 5 ms hold at the 99th percentile, 50 ms at most | Wait and hold time both |
| Memory after a 5 MiB output is shown and closed | returns to within 10% of before | After repeated open and close and a settling time; host and web content apart |

## Open M1 work: in the round or not

| Work | Where it goes |
| --- | --- |
| GEN-144, GEN-145, GEN-138 (In Review), GEN-146, GEN-147 | Before the round; the M1 closeout |
| GEN-150, GEN-151, GEN-152 | First fixes in the round. Focused behavior checks pass before formal M1 acceptance |
| GEN-153 | Fix the three migration checks before the first full native run |
| GEN-148 | Full native evidence on the acceptance revision, with the owner's word |
| GEN-149 | Crash safety |
| GEN-111, GEN-53 | Contracts and documents |
| GEN-62, GEN-101, GEN-103, GEN-104, GEN-105, GEN-106 | Measurement and safety net |
| GEN-36, GEN-89, GEN-102 | Before the closing native run; they decide how far it can be trusted |
| GEN-35 | Speed and memory |
| GEN-97, GEN-98, GEN-100, GEN-107 | UI state (D-56) |
| GEN-91 | Out, but the round's native runs add to the app copies it describes; a candidate to do first |
| GEN-99, GEN-110, GEN-37, GEN-51 | Out; independent of the round |
| GEN-31, GEN-32, GEN-33 | Out; the owner's hand checks for M1 acceptance (GEN-29) |
| GEN-28 | After the round, at the owner's word |

## What M2 adds on this base

From T3 Code at `bbdc7dc`, the default where behavior is unspecified (D-50).
None of it is built in this round, and its contracts are written with the
first feature that needs them. The issues are delegation
([GEN-69](https://linear.app/gencberke/issue/GEN-69)), messaging
([GEN-70](https://linear.app/gencberke/issue/GEN-70)), worktrees
([GEN-74](https://linear.app/gencberke/issue/GEN-74)), the activity view
([GEN-77](https://linear.app/gencberke/issue/GEN-77)) and provider-native
subagents ([GEN-68](https://linear.app/gencberke/issue/GEN-68)).

- **First slice: independent Sessions in different folders.** Its base exists
  today, and it shows the limits of the shared engine with the fewest new
  variables.
- **A child Session** is an ordinary Session with a parent, and a task record
  on the parent. The child, its first message and the parent's task Item are
  written together, so nobody sees a half-made task. The child gets the task
  text only.
- **The result** returns later by default: the tool answers at once. When the
  child ends, the result is queued to the parent, or enters the parent's
  active Turn where the provider can be steered without interrupting
  (`Orchestrator.ts:6066`, lead). What to copy: after the user stops the
  parent, a child's result does not start it again, and one result never
  shows twice.
- **Delivery after a crash** rests on the task record and a unique result id
  on the parent, not on a general outbox: a crash as the child ends still
  leaves a result to deliver, and a crash after it was written makes no second
  copy. The result's id and a delivery attempt's id are different things.
- **Stop** goes from parent to children as separate commands after the
  commit. On some follow-up and answer paths T3 takes the parent's lock before
  the child's, never the reverse (`Orchestrator.ts:14150`, lead).
- **Another provider.** For each direction, permit a child mode only when
  its effective permissions are demonstrably within the parent's permissions.
  A strictly narrower mode qualifies. Refuse an escalation or a mapping whose
  bounds cannot be established. T3 can step down an inherited mode and
  refuses an explicitly requested mode the target does not support
  (`apps/server/src/mcp/delegatedTaskModes.ts:31`). The first delegation
  feature verifies file, network and permission behavior with the actual
  Codex and Claude adapters before enabling either mapping.
- **Messaging** an independent Session reuses the queue and steer decision of
  the target. T3 checks that the calling Session is still active and that
  the target's runtime and interaction modes are within its authority
  (`apps/server/src/mcp/OrchestratorMcpService.ts:3175`).
- **The tools** reach the provider through an HTTP MCP endpoint inside the app
  with a credential per Session, or over the existing pipe (Codex dynamic
  tools, Claude in-process tools), which needs no listener and no credential
  but is untried. A provider trial decides.

Open for M2: D-30 forbids a child in its parent's folder while the parent
works, so either the child gets a worktree or the rule changes; and which file
state a child sees. T3's optional worktree starts from the parent's commit
and leaves out uncommitted changes (`packages/contracts/src/orchestratorMcp.ts:174`).
A workspace Sphyrna manages can be a plain directory outside Git.

## Owner decisions

Decided on 2026-11-20 (D-56):

- The budgets above are the working targets.
- Write-ahead logging with a read connection and grouped commits may be built
  where the numbers call for them. Grouped commits can lose the last few
  milliseconds of snapshot events in an app crash; the Turn is interrupted in
  that case anyway, and control events are unaffected.
- The mock world retires as a second implementation.
- The history fixes (GEN-97, GEN-98, GEN-100, GEN-107) are in the round.
- An idle provider runtime may be kept between messages if the start-up share
  of a send proves noticeable, from its own spec (D-31 stands until then).

After the second review the owner adopted the [delivery order](#order-and-ownership)
and the [first fixes and their acceptance cases](#starting-state-and-known-defects).
The assembled M1 review and agreed scope are the prerequisites for hardening.
The installed-app result belongs to GEN-29 after packaging.

## The critique and what it changed

A separate agent the owner commissioned (Astra) read the first draft
read-only on 2026-11-20, at `1e55528` with T3 Code at `bbdc7dc`. It ran two
existing connection tests and reproduced two new cases without a window. It
did not run the native app, the installed providers or any measurement. The
lead session reread the cited passages for each point below.

- **Four defects go first** (GEN-150 to GEN-153).
- **"Only in-memory work inside the lock" was too strong.** The writer's
  transaction stays whole, and the version probe was already outside the lock.
- **A read connection and grouped commits are two experiments**, each with a
  named test.
- **Derived command ids are not enough alone.** A refusal is stored under its
  id, and a sweep needs a durable record. M2's delivery design waits for its
  feature.
- **Decisions move in three parts.** The first draft confused the steer
  permit with the answer permit, and settings commands are not reshaped.
- **Adapters share transport, discovery and cleanup**, not protocol
  judgments. Quit before an install starts became a criterion.
- **The test inventory was stale.** Native cases for Claude approval, question
  and Stop exist; the first draft said none did.
- **The T3 reading had two errors.** A result can enter an active Turn, and
  locks nest parent-then-child on some paths.
- **Budgets gained their measurement definitions**; M1 acceptance is separate
  from the round's closing performance decision; independent Sessions in
  different folders are the first M2 slice.

The follow-up review covered `315af52`. It checked the M1 dependencies in
Linear, the native build and staging paths, Codex C4, and T3's worktree and
permission rules at `bbdc7dc`. The [storage-fault observation](#known-defects)
used the real engine and a scripted provider. Installed-provider delegation
and release performance still need their own evidence.

## Acceptance and checks

- The four known defects are closed, each with a test that failed before its
  fix.
- Every budget is met, or its miss is explained and accepted by the owner.
- Each listed rule has one implementation. Production modules import
  explicitly. The command function no longer decides for the three extracted
  families.
- No indexing or unwrap of state data under the lock; a panic leaves a visible
  failed state.
- No app-wide transient slot from the UI list remains; a fragment re-renders
  its row only; the new lint rules pass.
- GEN-111 is closed and the contracts items are done.
- Per change: `pnpm check --quick`, the affected suites
  ([testing](../testing.md#focused-engine-commands)) and the native cases of
  the changed flow, announced first (D-48). A structural step changes no
  behavior and no saved data; a step that does names its decision.
- At round close, record the release measurements and the owner-authorized
  full native run. GEN-29 uses the installed-app checks and acceptance
  revision described in [Order and ownership](#order-and-ownership).

## Implementation review

- **State:** no blocking findings in the follow-up implementation through
  `37fcdc5`. The acceptance and measurement gaps below remain open.
- The first workstream, starting state and known defects, is
  done and reviewed by the lead on 2026-11-20. Measurement and safety net
  is under way: the release route and the rule-pinning tests landed under
  [GEN-62](https://linear.app/gencberke/issue/GEN-62) (`e21b2c1`,
  `fbc7b38`), typechecked tests under
  [GEN-105](https://linear.app/gencberke/issue/GEN-105) (`be6b3a2`), the
  evidence split under [GEN-103](https://linear.app/gencberke/issue/GEN-103)
  (`c4da435`, `612e197`: scripted Codex cases replaced A1, A3, A4 and A6;
  mock-world app tests reported on their own line until
  [GEN-173](https://linear.app/gencberke/issue/GEN-173) deleted them) and
  the Rust parts of
  [GEN-101](https://linear.app/gencberke/issue/GEN-101) and
  [GEN-106](https://linear.app/gencberke/issue/GEN-106) (`7af47fd`).
  The measurement build (`98cae9d`) and the baseline harness
  (`b16b6cf`..`af27e49`, `pnpm native:measure`) landed before the baseline
  below. GEN-106's native settled waits and port check landed
  (`861a320`); its ten-run series followed the baseline after
  [GEN-160](https://linear.app/gencberke/issue/GEN-160), the middle of a
  long tool run that never loaded, is fixed (`6377233`, `746e69e`). It was
  found with [GEN-159](https://linear.app/gencberke/issue/GEN-159) (older
  Turns that never loaded while the latest fit in the view; `8868145`). The owner took
  GEN-146 and GEN-147 into the round on 2026-11-20: both are In Review
  (GEN-147 `ce38d42`, `b802e10`; GEN-146 `afb853b`, `f36d3b3`), as is
  [GEN-111](https://linear.app/gencberke/issue/GEN-111)'s code part
  (`ffed978`). Crash safety: [GEN-157](https://linear.app/gencberke/issue/GEN-157)
  landed (`f83fd0e`) and is In Review for its new refusal texts;
  [GEN-149](https://linear.app/gencberke/issue/GEN-149), the installer
  (`a9e11ba`), is In Review for its two new texts. One rule, one place is
  [GEN-162](https://linear.app/gencberke/issue/GEN-162): the merged rules
  (`28d7dd0`) and the module map, explicit imports and grouped `State`
  (`00fc02f`) and a Session's live resources with one owner (`d1a00cd`)
  landed. Decisions as functions landed: [GEN-163](https://linear.app/gencberke/issue/GEN-163)
  (the first Turn, `69e0186`), [GEN-158](https://linear.app/gencberke/issue/GEN-158)
  (one admission check, `5b8acca`, In Review for its texts) and
  [GEN-164](https://linear.app/gencberke/issue/GEN-164) (Stop, answer and
  steer, `59c5810`). The UI lane started with
  [GEN-98](https://linear.app/gencberke/issue/GEN-98), history recovery;
  [GEN-165](https://linear.app/gencberke/issue/GEN-165) (`2f72ede`),
  [GEN-166](https://linear.app/gencberke/issue/GEN-166) (`87a8eaa`) and
  [GEN-156](https://linear.app/gencberke/issue/GEN-156) (`26636ec`) fixed
  defects found on the way, and a streamed fragment now re-renders only its
  row ([GEN-170](https://linear.app/gencberke/issue/GEN-170), `4b83945`).
  The mock world is removed in six slices
  ([GEN-173](https://linear.app/gencberke/issue/GEN-173), `a7c2c10` to
  `23bf5b6`): its useful tests run on the real source over a scripted
  connection. A write fault now says saving stopped
  ([GEN-154](https://linear.app/gencberke/issue/GEN-154), `32b7a9e`, In
  Review for its wording). Adapters and host are done:
  [GEN-167](https://linear.app/gencberke/issue/GEN-167) moved the encoders
  to their adapters (`07fd68d`), shares the executable search and setup
  probe (`9b77ea7`), the JSONL transport and async job cleanup (`db16bed`)
  and states the per-protocol rule once (`aee2df2`);
  [GEN-168](https://linear.app/gencberke/issue/GEN-168) split the Codex run
  function and request handler (`e0fdf75`);
  [GEN-169](https://linear.app/gencberke/issue/GEN-169) maps every host
  worker failure to fixed text and moves the acceptance wiring into one
  module (`cc00e42`, In Review for its texts). Contracts and documents are
  settled ([GEN-174](https://linear.app/gencberke/issue/GEN-174):
  `a6bf7a9`, `77aa00f`). Old stage codes left the live documents
  ([GEN-53](https://linear.app/gencberke/issue/GEN-53)). The baseline is
  recorded ([GEN-62](https://linear.app/gencberke/issue/GEN-62), release
  build of `0ccbb85`, `artifacts/measure/2026-11-21T00-46-49.020Z`):
  streaming and web-content memory after a large output are over budget;
  startup, a send's own share, controls and the engine lock are within it,
  so their speed items close as "no change needed". GEN-106's ten-run
  series passed; its Codex shutdown race is
  [GEN-177](https://linear.app/gencberke/issue/GEN-177). UI state is done
  in code under [GEN-175](https://linear.app/gencberke/issue/GEN-175)
  (`da4b117` to `8836a63`): one settings store, narrow controller views,
  the Session screen split into screen modules, copy in wording modules
  and lint for copy, state and effects in screens. Streaming is
  [GEN-176](https://linear.app/gencberke/issue/GEN-176): block-wise
  Markdown and rows paced by frames (`ea006b7`), and a hidden window that
  shows streamed text at once (`b6efa23`, `32ea8b5`, `f17e11c`).
  [GEN-97](https://linear.app/gencberke/issue/GEN-97), live file diffs, is
  done in code (`c3c17ee`). Before the closing native run:
  [GEN-102](https://linear.app/gencberke/issue/GEN-102) builds the
  paged-history store from a tracked fixture (`9dc0c5d`);
  [GEN-36](https://linear.app/gencberke/issue/GEN-36) and GEN-177 are done
  (`9936811`, `a696b4e`: one liveness rule for test processes, a
  late-output check that can see late output);
  [GEN-89](https://linear.app/gencberke/issue/GEN-89) restores each test
  window by its host PID (`5964640`); GEN-101's native and remaining Rust
  items (`6ead703`, `a696b4e`) and
  [GEN-104](https://linear.app/gencberke/issue/GEN-104)'s three Claude Stop
  cases and named list of flows that need a person (`8176af1`) landed.
  On the unlocked screen of 2026-11-21 those native cases passed, and
  GEN-36, GEN-89, GEN-97, GEN-101, GEN-102 and GEN-104 closed. F2 first
  exposed an F-case rule older than the D-39 startup check (`79a3bb8`);
  A2's late-output claim was narrowed to what it observes (`92a13e8`); CS8
  still passed with a peer that leaves its child alive. GEN-175 waits In
  Review for the side-panel restore after the Session parity pairs passed.
  GEN-176's paired measurement (`artifacts/measure/2026-11-21T09-15-47.867Z`)
  cut the longest streaming frame from 15,043 to 249 ms (small fragments)
  and 294 to 246 ms (large), still over the 50 ms budget; a WebContent
  sample puts the rest in style and layout forced by scroll following,
  filed as [GEN-178](https://linear.app/gencberke/issue/GEN-178). Its cause
  was one composited fading span per word, kept after the fade: text now
  fades by arrived run (`9ae4e22`), and a finished reply is no longer read
  again when it completes or moves to the answer slot (`5b54e13`,
  `f91ce57`). Paired run `artifacts/measure/2026-11-21T10-13-00.709Z`:
  median frame 17 ms for both shapes, with one frame over budget, the
  316–331 ms settle redraw filed as
  [GEN-179](https://linear.app/gencberke/issue/GEN-179).
- **Round close (2026-11-21, `57340da`):** the full `pnpm check`
  (`artifacts/check/2026-11-21T10-18-29.792Z`) passed 15 of 16 steps; the
  native run failed in four suites. Every failure was rerun alone: `titles`,
  `codex-progress`, `application-settings`, `restart-continuation`,
  `attachments`, `provider-updates` and `version-broken` passed, so their
  WebDriver timeouts in the long run were intermittent. Two fail every time,
  also on a build without GEN-178's commits:
  T5, where a Turn started after recovery from a lost host runs and
  completes but never appears in the open Session ([GEN-181](https://linear.app/gencberke/issue/GEN-181)),
  and `claude-progress`, which still expects a three-Turn first page that
  GEN-159 no longer produces ([GEN-182](https://linear.app/gencberke/issue/GEN-182)).
  Both are fixed. GEN-181 was the reopened Session keeping the reader's place:
  newer pages load only while following, so the user's own Turn stayed
  unloaded. As in T3 Code, the user's send now returns the view to the latest
  Turn (`aa04361`). GEN-182's case now tolerates the in-view loading, and every
  fixture capture waits for the requested fixture's own document (`4462b88`).
  The continuation and paged-history suites and both progress cases passed.
  WM-Codex and WM-Claude could not raise their hidden test window and stay
  unverified, as before. Release measurements, five runs of every workload
  on the same code (`artifacts/measure/2026-11-21T10-51-31.495Z`): usable
  window 532–795 ms median on the large stores (one first-run outlier of
  1,982 ms), Sphyrna's share of a send about 45 ms, answer and Stop reflected
  in the DOM within 5–7 ms (the measure reads the DOM update; the next
  animation frame was recorded 8–20 ms after the click for 14 of 15 actions.
  The 100 ms budget holds for the DOM update. Physical display time was not measured),
  streaming median frame 17 ms with only the GEN-179 settle over budget (one
  frame of 319–332 ms in nine runs; in the fifth small-fragment run it came as
  two consecutive frames of 84 and 243 ms at the same point, which the record
  cannot prove share its cause), and WebContent memory after a 5 MiB output
  at 2.3 times its start, over the 1.1 budget ([GEN-35](https://linear.app/gencberke/issue/GEN-35)).
  Lock hold stays under the 50 ms maximum in every workload. Its 99th
  percentile is over 5 ms only at startup (6.4 ms median, one 45.6 ms run)
  and in the stream (4.7 ms median, up to 7.1 ms). In both, the percentile is
  a single store open or completion commit in a small sample. The lead reads
  this as no case for splitting the single lock.
- **Plan implementation review (2026-11-21, `a29a5cc..9af9a72`, GPT-6 /
  Codex):** findings open. Three defects to close before M1 acceptance:
  Queue after an unconfirmed Steer resent the Steer
  ([GEN-183](https://linear.app/gencberke/issue/GEN-183)), an accepted update
  could start its installer after a refused write or Quit
  ([GEN-184](https://linear.app/gencberke/issue/GEN-184)), and an approval
  write could begin after Stop was accepted
  ([GEN-185](https://linear.app/gencberke/issue/GEN-185)). Product findings
  went to their issues (GEN-175 settings after reconnect and silent refusals,
  GEN-181 Queue moving the reader, GEN-154 `Working` after a refused write,
  GEN-149 the cleanup warning after a successful install,
  [GEN-186](https://linear.app/gencberke/issue/GEN-186) repeated blocking
  cleanup). Report corrections: the three-Session controls check runs two
  answers and a Stop but not the history read in progress or the per-Session
  error and queue checks the acceptance scenario asks for
  ([GEN-187](https://linear.app/gencberke/issue/GEN-187)); the frame and
  control figures above are restated as measured. The quick check, T1–T8 and
  paged-history records match the final tree, but the release measurement is
  of the product code before GEN-181 and the full run stopped at 15 of 16, so
  the full native evidence for the acceptance build that
  [GEN-148](https://linear.app/gencberke/issue/GEN-148) asks for is still open.
  Closed the same day, each with a regression test that fails without its
  fix: GEN-183 (`60c8af0`, which also keeps a queued message from moving the
  reader), GEN-184 (`08a8b31`), GEN-185 (`3c52762`), GEN-186 (`f3a71d4`),
  settings after reconnect and Settings refusals (`7a6c1b2`), the working line
  after a refused write (`b92c4fc`) and the install note (`d4397af`). Quick
  check 15/15 (`artifacts/check/2026-11-21T12-40-20.172Z`); on a fresh
  debug build, native `provider-updates`, `application-settings`, `approval`,
  `question-lifecycle` and C1–C6 passed (`artifacts/native/2026-11-21T12-45-33.890Z`
  to `12-46-34.415Z`). GEN-187 and
  GEN-148's full native evidence remain open.
- The earlier review of the four defects closed on the assembled tree at
  `3c4465c`, each with a regression test that failed before its fix:
  [GEN-150](https://linear.app/gencberke/issue/GEN-150) (`e92f766`; a first
  message now carries its draft revision), [GEN-151](https://linear.app/gencberke/issue/GEN-151)
  (`c1e7c4e`), [GEN-152](https://linear.app/gencberke/issue/GEN-152)
  (`b2b4ecb`, `3c4465c`) and [GEN-153](https://linear.app/gencberke/issue/GEN-153)
  (`e0d41d4`). Quick check and the affected native cases passed; each issue's
  result names them.
- That review also covered the write-fault
  wording ([GEN-154](https://linear.app/gencberke/issue/GEN-154)) landed in
  `32b7a9e` and the native runner's refusal of unknown arguments
  ([GEN-155](https://linear.app/gencberke/issue/GEN-155)) in `e21b2c1`.
- **Earlier independent review (2026-11-21, GPT-6 / Codex, `9af9a72..b0b1cb0`):**
  findings open on that revision. Repeating Enter could enqueue an accepted Send twice,
  and a Steer targeted at another Turn could reuse the first Turn's receipt (GEN-183).
  A new release probe could start after a write fault, and Quit could win after
  registration but before the launcher received its start instruction (GEN-184).
  The review also reproduced blocking cleanup after cancellation (GEN-186), an initial
  settings subscription gap (GEN-175), live waiting and elapsed time after a runtime
  ended unsaved (GEN-154), and a cached version shown as verified (GEN-146 / GEN-149).
  The atomic response-permit claim met GEN-185's ordering.
- The follow-up implementation preserves the same command across repeated Enter
  after a lost Send or Queue reply, and scopes an explicit Steer to the visible
  Turn. Quit and a write fault now guard the launcher's final start permission.
  A canceled cleanup still retries off the async worker. Settings reconcile
  their first subscription, saved history drops live controls when its runtime
  ends, and an unverified installed version is reported as such. On the same
  debug build, native `C1-send-retry`, `application-settings` and
  `provider-update-outdated` passed on 2026-11-21. The linked issue results
  identify the implementation and its checks.
- **Independent follow-up (2026-11-21, GPT-6 / Codex):** the runtime and UI
  reviewers independently read `b0b1cb0..6af3f0d` and then re-examined the
  corrections through `37fcdc5`. A successful manual provider check could
  leave a stale update notice, Quit could admit an installer before cleanup
  first ran, and reconnecting could restart the elapsed clock for a runtime
  that had already ended unsaved. All three failed their regression checks
  before the fixes. The launcher also rejects the older bootstrap format in
  both host/launcher pairings. Neither reviewer found another defect in the
  corrected paths. The UI reviewer also exercised overlapping reconnects
  with a Session change.
- Native WebKit checks passed for manual provider recheck with automatic
  updates off, Command-Q during an authorized install, and saved history
  after a SQLite write fault. The failed reconnect was reproduced in a
  mounted timeline test. GEN-146, GEN-154 and GEN-184 record the results.
  [GEN-187](https://linear.app/gencberke/issue/GEN-187) retains the
  three-Session test gap. The full native run (GEN-148), installed-app
  acceptance (GEN-29), and the recorded frame and memory budgets
  (GEN-179, GEN-35) keep their own checks.
- **Release 0.1.0 evidence (2026-11-21, `5b75a44`, Claude Opus 5.5 /
  Claude Code), at the owner's word:** the full native run
  (`artifacts/native/2026-11-21T17-15-10.084Z`) passed codex, history,
  foundation, paged-history, continuation, controls, claude and the test
  adapter. Closeout passed except one `provider-update-outdated` popover that
  did not open after Settings closed; the four provider-update cases passed
  alone (`artifacts/native/2026-11-21T17-28-15.789Z`). Projects stays
  unverified for the folder chooser, `attachments-native-pick` for the
  picker, and WM-Codex and WM-Claude still cannot raise their hidden window
  ([GEN-189](https://linear.app/gencberke/issue/GEN-189)). Release
  measurements, five runs each (`artifacts/measure/2026-11-21T17-33-08.140Z`):
  usable window 501 and 678 ms median on the large stores, Sphyrna's share of
  a send 48–52 ms, answer and Stop shown in 5–6 ms, lock hold 99th
  percentile within 5 ms except the stream (5.5 ms median, as before), lock
  hold maximum within 50 ms except one memory run at 56 ms (median 27.6 ms).
  Still over budget, as before: the streaming settle frame (317–318 ms
  median, GEN-179) and WebContent memory after a 5 MiB output at 2.4 times
  its start (GEN-35).

## Release 0.1.10

Compare the last committed 0.1.9 app with the local candidate on the same Mac.
Exercise startup, idle, navigation, workspace previews, Usage, conversation history
and provider controls. Use scripted providers for call counts. Preserve the existing
layout. Fix reproducible failures and compare the same input on both revisions.
The combined quick check, affected native flows and the signed package complete
the technical gate. Physical interaction and owner acceptance remain separate.

The provider writer now rechecks a pending Stop before sending conversation input.
The regressions count requests received by each scripted peer. The timeline keeps
a folded tool group in place, loads the bounded window around an inspector task,
and carries the visible live reply across the inline preview limit as fragments
arrive. Compare the working reply's rendered text before settlement as well as its
longest frame. Draft edits persist per target. The workspace and Usage sources
give visible reads priority and release stale results. The draft canvas stops
drawing under Settings, and source and diff rendering load on first use.

In the native release build, opening Settings over a draft submitted 32 WebGL
draw calls in two seconds on 0.1.9 and zero after the fix. For 256 KiB arriving
in 4,096 fragments, two of three instrumented 0.1.9 runs still showed just the
first 22 characters before settlement. All 5 final candidate runs showed at
least 245,838 live characters. The median longest frame over five runs was
142 ms on 0.1.9 and 35 ms on the candidate.

Leaving and reselecting the same working Session exposed a second case. Before
the bounded live-prefix read, all 13 samples in each of two runs were blank for
more than three seconds. After the fix the first sample already showed at least
52,622 characters at 131–165 ms in three runs and continued growing before
settlement. The 5 MiB output check returned the DOM and charged history bytes
to their starting counts. After 60 seconds its WebContent RSS was 1.32 times its
start against a 1.10 target (GEN-35).
