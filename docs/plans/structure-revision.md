# Hardening round after M1

Status: draft

A proposal for the round between the M1 closeout and M2: make M1 solid, settle
its code in a clean structure, and leave a base that M2 is built on without
restructuring. It is not an assignment. The owner asked for it on 2026-11-20
after the M1 closeout review, intends to have it critiqued by another agent,
and agrees the scope before any step starts
([GEN-66](https://linear.app/gencberke/issue/GEN-66)). Structure sub-issues stay
under [GEN-55](https://linear.app/gencberke/issue/GEN-55); measurement is
[GEN-62](https://linear.app/gencberke/issue/GEN-62).

The earlier contents of this file, a research scan at `5ae29b7`, are in Git
history at `c8183ce`. What still holds is folded in below.

## What the owner asked for

- M1 hardened: reliable and fast in single-Session daily use.
- The architecture clean. Clean means one place per rule and visible ownership,
  not more layers. No technical option is excluded in advance.
- M2 built on the same base. The first M2 capabilities the owner wants are
  parallel independent Sessions, delegation to a child Session, Sessions that
  message each other, and a child on another provider than its parent.
- Packaging waits until after this round.

## What the source shows

Scanned read-only on 2026-11-20 at `c8183ce`. The four fixes that landed
afterwards, up to `8f408ec`, are reflected where they changed a statement, and
the adapter line numbers were reread there. Items marked "lead" were rechecked
by the lead session. Nothing was measured: every statement about speed is
presumed until the measurement workstream has numbers.

### Engine

| Observation | Where |
| --- | --- |
| One lock guards all engine state (37 fields) and the only SQLite connection | `crates/sphyrna-engine/src/lib.rs:82`, `284` (lead) |
| Every commit is a rollback-journal transaction with a full sync, inside the lock | `history_store.rs:267-270` (lead) |
| A durable provider event costs one lookup before the transaction, the transaction, and a reread for publishing, all inside the lock. Live text fragments use no SQL | `lib.rs:926-971`, `1112-1143`, `1207` |
| History page reads run their SQL inside the same lock | `history_live.rs:68` (lead) |
| File-system calls (`canonicalize`, `is_dir`, `mkdir`) and attachment reads run inside the lock | `continuation.rs:108`, `queue.rs:223`, `418`, `managed_workspace.rs:27`, `attachments.rs:261` |
| Every send runs a provider `--version` probe on a new OS thread with its own async runtime, then starts a new provider process and resumes the conversation (D-31) | `lib.rs:1265`, `crates/sphyrna-codex/src/lib.rs:276`, `493`, `crates/sphyrna-claude/src/lib.rs:343`, `515` (lead) |
| The command function is about 1,140 lines. StartSession (about 185 lines), Interrupt (about 70) and admission revalidation (about 215) decide inline; only queue commands use a pure decision | `lib.rs:1326-2466` |
| Work starts through several paths: host dispatch, queue start with its own admission and a direct start, the restart timer, the runtime-finished waiter, title, check and maintenance jobs. There is no shared path for work that follows a commit | `queue.rs:548` (lead), `lib.rs:2636`, `restart_continuation.rs:157` |
| A Session's live resources (runtime, permits, title job, restart offer, workspace claim, queued admission) sit in engine-wide maps; `SessionState` holds data only | `lib.rs:82-120`, `session_state.rs:8` |
| Copies of one rule: the fragment splitter (3), stop all live work (2 near-identical, a third overlapping), directory unchanged (3), the "provider is updating" check (about 16 call sites), recovery state matched by message prefix (2) | `lib.rs:792-879`, `1214`, `2828`, `history_projection.rs:354`, `provider_maintenance.rs:94`, `provider_checks.rs:98` |
| About 20 places index or unwrap state data under the lock. A panic there poisons the lock; every later command fails, and guards that lock while unwinding would abort the process | `lib.rs:222-257`, `provider_checks.rs:329`, `lib.rs:307`, `382` |
| Two Sessions in different folders can work at once today; no engine test runs two at once. Two Sessions in one folder cannot (D-30) | `lib.rs:129` (lead), `tests/native/session-foundation.mjs:250` |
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
  (`crates/sphyrna-claude/src/lib.rs:976`, lead), and each adapter decides
  decline-or-fail on its own.
- Job cleanup and `launchctl` calls block async workers; a cleanup error
  replaces the first error in the Codex, Claude and installer paths
  ([GEN-149](https://linear.app/gencberke/issue/GEN-149)).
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
| One controller with one listener list; any change re-renders the whole Session screen, Settings included | `apps/desktop/src/app/session-controller.ts:402`, `screens/session-screen.tsx:89` (lead) |
| Each streamed fragment recomputes the byte cost of every resident row and re-sorts the rows of its page | `app/history-page-state.ts:236-249` (lead) |
| Live detail exists only for the selected Session; events of other Sessions are dropped apart from summary fields | `app/session-history-state.ts:380`, `app/session-control-state.ts:152` (lead) |
| App-wide single slots: two error slots, `sending`, `configuring`, the Changes panel's Session, the revert operation | `app/composer-flow.ts:17-23`, `real-source/work-control-source.ts:84` |
| Three readers each call `read_settings` and fence their own sequence | `real-source/session-source.ts:76-90` |
| `session-screen.tsx` is 1,035 lines and holds derivation, command construction, effects and copy next to composition | `screens/session-screen.tsx` |
| Every feature is written twice: 17 port files, and a 1,276-line mock world that simulates engine rules; the controller and screen branch on mock-only capabilities | `app-source/`, `mock/mock-world.ts` |
| Lint enforces import boundaries but not copy, state or effects in `screens/`, nor `app/` importing `components/` | `eslint.config.mjs` |

### Tests and evidence

- Four in-crate test modules reach private engine state
  (`history_paging_tests.rs` locks state 33 times and runs 141 SQL calls).
  Eight of the twelve public-interface test files also open SQLite directly.
- No harness runs several scripted Sessions at once. `detail-stream-cost`
  measures a mock-world data path, not the engine.
- Native runs record their source identity and include the closeout's flows
  since `a69c77b`. The full run on the tree that goes to acceptance is still
  missing ([GEN-148](https://linear.app/gencberke/issue/GEN-148)).
- Claude approvals, questions and Stop have no automatic check
  ([GEN-104](https://linear.app/gencberke/issue/GEN-104)); test files are not
  type-checked ([GEN-105](https://linear.app/gencberke/issue/GEN-105)).

## Direction

1. **Keep one engine lock; leave only in-memory work inside it.** The lock
   being single is not the problem; the slow work inside it is. File-system
   calls, attachment reads and the version probe move out. History reads move
   to a read connection. Frequent snapshot events are written in groups, while
   control events still commit alone and at once. This keeps every existing
   race fence and avoids a concurrency rewrite. Per-Session locks or actors are
   considered only if the closing measurement shows the single lock is still
   the limit.
2. **One owner for a Session's live resources.** Runtime, permits, title job,
   restart offer, workspace claim and queued admission belong to one structure
   per Session. "Stop this Session's live work" exists once; stop-all and
   shutdown call it.
3. **One admission decision and one path for follow-up work.** Sending, queue
   start and restart continuation use the same pure admission decision. Work
   the engine gives itself goes through one path as ordinary commands with
   derived identifiers, so receipts deduplicate. No stored event log or outbox
   is added (D-27); recovery is a sweep at startup.
4. **A pure decision per command family.** The command function becomes a
   router: load the inputs, call the decision, commit, start effects. The shape
   is the one `sphyrna-queue` already has.
5. **UI state keyed by what it belongs to.** One live record per Session;
   selection only chooses which one renders. Transient state belongs to a
   Session or a draft. Subscriptions are narrow, so a fragment re-renders its
   row and a keystroke re-renders the composer.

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

GEN-66's "Done when" and GEN-55's rules still carry the earlier limits (no
runtime reuse, no concurrency change). They are rewritten when the owner agrees
this scope, not before.

## Workstreams

In the order they should start. Sizes are for agent work: small is up to half
a day, medium about a day, large more. They are estimates.

### Measurement and safety net

First; everything else depends on it. This is GEN-62 with the tests the later
workstreams need.

- **Single-Session baseline** on generated stores and scripted providers: cold
  start to a usable window with ten times the history and Sessions; send to
  provider start, split into version probe, process start and resume;
  streaming with 50, 500 and 2,000 items in view; Stop and answer while a
  stream runs; memory after a long Session and after a multi-megabyte output;
  commit time per durable event; lock hold time behind a build flag.
- **Three Sessions at once** with the same numbers, plus assertions that
  approvals, Stop, errors and queues stay with their Session.
- **Tests that pin today's rules before they move:** each admission-race
  refusal by message, permits around Stop and answers, queue start against a
  direct send, the update gate for every command it guards.
- **Trust in the suite:** tests that can pass without checking
  ([GEN-101](https://linear.app/gencberke/issue/GEN-101)), mock results counted
  as real-app evidence
  ([GEN-103](https://linear.app/gencberke/issue/GEN-103)), fixed waits in the
  touched tests ([GEN-106](https://linear.app/gencberke/issue/GEN-106)),
  automatic checks for Claude approvals, questions and Stop (GEN-104), and
  type-checked test files before contracts move (GEN-105).
- **Result:** a table of numbers on GEN-62, budgets confirmed before any
  optimization result is seen, and a ranked list of what is slow. That list
  decides which items of the speed workstream are built.

Medium to large; low risk. No product change.

### Crash safety and truthful failure

- State access under the lock returns a refusal where it could panic.
- A panic under the lock puts the engine in a visible failed state that asks
  for a restart. Guards do not lock while unwinding.
- Bounded waits: host shutdown, a Claude exit watchdog, the runtime connection
  limit against the consent prompt.
- The first error is reported together with a cleanup error (Codex, Claude,
  installer; GEN-149).
- A Codex event from another thread does not fail the Turn.
- Stop revoking a response permit before its commit is settled either way.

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

### Decisions as functions, one admission, one follow-up path

The large one, and where today's race protection lives.

- Families in this order: the first-Turn builder shared by StartSession and
  SendMessage; admission revalidation as a pure decision used by dispatch and
  by queue start; Interrupt; the settings and provider commands last, since
  they are mostly delegated already.
- The engine's own follow-up work goes through one path with derived command
  identifiers, scoped to the paths that exist today.
- For each family: tests first, the extraction, then removal of the old path.
  One family per change, with a lead review per family.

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

- **Fixed cost of a message:** the version probe off the send path or reused
  for a short time; no thread and runtime per probe; an idle runtime kept for
  the next message for a bounded time. The last is the largest candidate and
  the riskiest, because it touches process ownership and cleanup; it needs a
  spec and reopens D-31.
- **Engine write path:** no lookup and reread where the decision already holds
  the values; grouped commits for snapshot events; write-ahead logging and a
  read connection so reads do not wait for writes.
- **Lock:** file-system calls and attachment reads outside it; the Session
  summary cloned only for durable events.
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
  Session's view, composer, settings. One live record per Session.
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
  controller and screen, and fixtures stay as the design previews.

Large; medium risk. Any visible difference goes to the owner In Review.

### Adapters and host

- One JSONL transport, one executable search, one version probe; attachment
  encoders in their own adapters; job cleanup off the async workers.
- The Codex `run` function and request handler split; one place that decides
  whether an unanswerable request is declined or fails the Turn.
- One host error mapping; acceptance wiring in its own module.

Medium; medium risk.

## Order and ownership

Measurement and safety net first. Then two lanes that touch different paths:

- **Engine lane** (`crates/`, `apps/desktop/src-tauri`): crash safety, one
  rule one place, decisions as functions, then the engine items of speed.
- **UI lane** (`apps/desktop/src`, `tests/app`): UI state, then the UI items
  of speed.

Adapters and host follow crash safety in the engine lane or run as a third
lane. Contracts and documents run beside them. `tests/native` and `scripts/`
have one writer at a time. The owner assigns sessions; the lead session is the
completion owner and reviews each workstream when it ends, not only the
round, because the closeout review found its defects after every issue was
Done.

The round ends with the measurements rerun, the full native run on the final
tree, and the concurrency decision of direction 1.

In Linear the steps become sub-issues of GEN-55, each with its affected
journeys, checks and owner, as GEN-66 requires. The existing Foundation
cleanup milestone already holds GEN-97, GEN-98 and GEN-100 and can carry the
round.

**Next step:** the critique by another agent, then the owner's agreement on
the scope. Nothing is filed or started before that.

## Budgets

Accepted by the owner on 2026-11-20 as the working targets (D-56). They have
no measured basis yet and describe what a person notices; a target the first
measurement shows to be out of the app's hands goes back to the owner.

| What | Budget |
| --- | --- |
| Cold start to a usable window on the large generated store | 1 second |
| Sphyrna's own share of a send, before the provider starts working | 300 ms |
| Longest frame while streaming with 2,000 items in view | 50 ms |
| Stop or an answer shown as accepted, with three Sessions streaming | 100 ms |
| Engine lock hold time | 5 ms at the 99th percentile, 50 ms at most |
| Memory after a 5 MiB output is shown and closed | returns to within 10% of before |

## Open M1 work: in the round or not

| Work | Where it goes |
| --- | --- |
| GEN-144, GEN-145, GEN-138 (In Review), GEN-146, GEN-147 | Before the round; the M1 closeout |
| GEN-148 | Its full native run is the round's closing run, or earlier at the owner's word |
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
None of it is built in this round. The issues are delegation
([GEN-69](https://linear.app/gencberke/issue/GEN-69)), messaging
([GEN-70](https://linear.app/gencberke/issue/GEN-70)), worktrees
([GEN-74](https://linear.app/gencberke/issue/GEN-74)), the activity view
([GEN-77](https://linear.app/gencberke/issue/GEN-77)) and provider-native
subagents ([GEN-68](https://linear.app/gencberke/issue/GEN-68)).

- **A child Session** is an ordinary Session with a parent, and a task record
  on the parent. The child, its first message and the parent's task Item are
  written in one transaction. The child gets the task text only.
- **The result** returns later by default: the tool answers at once, and a
  message is queued to the parent when the child ends. Stop goes from parent
  to children as separate commands after the commit; locks are never nested.
- **Another provider** for the child works in both directions; the child's
  permissions cannot be wider than its parent's.
- **Messaging** an independent Session reuses the queue and steer decision of
  the target.
- **The tools** reach the provider through an HTTP MCP endpoint inside the app
  with a credential per Session. The alternative, tools over the existing
  pipe (Codex dynamic tools, Claude in-process tools), needs no listener and
  no credential but is untried.

On this base these are new command kinds through the one admission and
follow-up path, a parent column and a task table, and a view on the
per-Session records. Two things stay open for M2: D-30 forbids a child in its
parent's folder while the parent works, so either the child gets a worktree or
the rule changes; and the tool channel needs a provider trial before a choice.

## Owner decisions

Decided on 2026-11-20, before the critique (D-56):

- The budgets above are the working targets.
- Write-ahead logging with a read connection and grouped commits may be built
  where the numbers call for them. Grouped commits can lose the last few
  milliseconds of snapshot events in an app crash; the Turn is interrupted in
  that case anyway, and control events are unaffected.
- The mock world retires as a second implementation.
- The history fixes (GEN-97, GEN-98, GEN-100, GEN-107) are in the round.
- An idle provider runtime may be kept between messages if the start-up share
  of a send proves noticeable, from its own spec (D-31 stands until then).

Still open:

- The scope as a whole, after the critique.

## Questions for the critique

1. Is one lock with only in-memory work inside it enough for a handful of
   working Sessions, and which measurement would disprove it?
2. Without an outbox, are derived command identifiers and a startup sweep
   enough for follow-up work, and at which crash point is work lost or done
   twice?
3. Is "decisions as functions" too large as one workstream, and where can it
   be cut safely?
4. Does any workstream design M2 ahead of need, and what could wait for the
   first M2 feature?
5. Is anything that makes M1 fragile or slow missing from the list?
6. Are the budgets the right ones, and are any of them unreachable for reasons
   outside the app (provider start time)?

## Acceptance and checks

- Every budget is met, or its miss is explained and accepted by the owner.
- Each listed rule has one implementation. Production modules import
  explicitly. The command function routes and does not decide.
- No indexing or unwrap of state data under the lock; a panic leaves a visible
  failed state.
- No app-wide transient slot from the UI list remains; a fragment re-renders
  its row only; the new lint rules pass.
- GEN-111 is closed and the contracts items are done.
- Per change: `pnpm check --quick`, the affected suites
  ([testing](../testing.md#focused-engine-commands)) and the native cases of
  the changed flow, announced first (D-48). A structural step changes no
  behavior and no saved data; a step that does names its decision.
- At the end: the full native run on the final tree, with the owner's word.

## Implementation review

- **State:** not applicable. This is a proposal; nothing is assigned.
- **Last review:** none.
- **Open findings:** not assessed.
