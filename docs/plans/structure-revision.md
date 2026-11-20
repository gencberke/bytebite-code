# Structure revision after M1

Status: draft

Research input for a revision of the engine, adapters, host and UI state after
M1 is reviewed. It is not an assignment. The owner asked on 2026-11-20 to shape
the revision in a separate brainstorm with the lead session, using this record
as one input, with four aims: a cleaner architecture, code that is easier to
change, room to grow into M2, and the available optimization and reliability
gains. [GEN-66](https://linear.app/gencberke/issue/GEN-66) tracks it;
[GEN-55](https://linear.app/gencberke/issue/GEN-55) keeps the structure
sub-issues.

Everything below was read from source at `5ae29b7` on 2026-11-20 by read-only
scans, with the decisive items rechecked by the lead session. Nothing was
measured: every performance statement is presumed until
[GEN-62](https://linear.app/gencberke/issue/GEN-62) has a baseline. Line
numbers describe that commit.

## Changes since this scan

The M1 closeout (`545370a..c2c9494`) changed some of what follows, and its
review on 2026-11-20 added candidates. Line numbers in the later sections still
describe `5ae29b7`; rescan before sizing a step.

- **No longer true:** possible defects 1 and 2 are gone, because D-54 removed
  the per-version acknowledgement code. Provider standard error is kept now
  ([GEN-133](https://linear.app/gencberke/issue/GEN-133)). D-54 reshaped the
  "version observed" copies; they need a fresh count.
- **Grown:** `crates/sphyrna-engine/src/provider_maintenance.rs` is new at 712
  lines with one 160-line update function.
  `apps/desktop/src/screens/session-screen.tsx` is 1,035 lines. The Codex
  adapter's request handler is about 400 lines.
- **Shrunk:** the shared controller is 826 lines. Drafts, attachments and send
  moved to `apps/desktop/src/app/composer-flow.ts` (GEN-58); settings and
  diagnostics have their own subscriptions (GEN-57).

Candidates from the review, none measured or sized:

| Change | Where | Why |
| --- | --- | --- |
| One admission gate for "this provider is updating" | About ten call sites in the engine's send, queue, steering, continuation and title paths | A new command has to remember the check |
| One fence value in place of four | `PreparedVersion`: `generation`, `check_generation`, `binding_revision`, `update_revision` | Each fence is another race to test |
| One source of truth for update state, keyed by provider kind | `provider_maintenance.rs`: stored notices override the computed entries, and state is keyed by the display name | Cause of the notice that does not clear ([GEN-146](https://linear.app/gencberke/issue/GEN-146)) |
| One place that decides whether an unanswerable provider request is declined or fails the Turn | Codex request handler, `approval.rs`, `mcp_approval.rs`, `question.rs` | [GEN-144](https://linear.app/gencberke/issue/GEN-144) |
| Installer ownership as pure path logic, apart from probing and running | `crates/sphyrna-runtime/src/provider_installation.rs` | Ownership rules become testable without launching anything ([GEN-149](https://linear.app/gencberke/issue/GEN-149)) |
| Job cleanup off the async workers | Runtime `Job`; the update probes now run it on every cycle | Same item as in the adapters table, now more frequent |
| Composer state per draft, and the drop subscription owned by a mounted composer | `composer-flow.ts`; the controller's `block` | [GEN-147](https://linear.app/gencberke/issue/GEN-147) |
| One settings store with a view per domain | Appearance, side panels and settings each read and fence `read_settings` | Three sequence fences; the write queue of [GEN-145](https://linear.app/gencberke/issue/GEN-145) lives here |
| The engine's draft identity for unsent attachments | The renderer builds draft keys; the host sees one bucket | Unsent attachments of another draft count against the host limit |
| Keep copy and loaders out of `screens/`, checked by `pnpm check:ui` | `settings-screen.tsx`, `settings-mapping.ts`, `provider-mapping.ts`, `session-screen.tsx`, `native-attachment-preview.tsx`, `session-editor-notice.tsx` | The rule is in `AGENTS.md`; nothing checks it |
| Native evidence records its commit; every case is in the full run | `tests/native`, `scripts/native-acceptance.mjs` | [GEN-148](https://linear.app/gencberke/issue/GEN-148) |

## What the earlier research said, and where it stands

The [2026-11-14 proposal](../archive/architecture-transition-proposal-2026-11-14.md)
predates the M1 engine work of 2026-11-20.

| Finding | Today |
| --- | --- |
| The engine's main file mixes admission, routing, transitions, effects and shutdown | Still true and larger: `crates/sphyrna-engine/src/lib.rs` grew from 2,347 to 2,948 lines; `dispatch_prepared` alone spans lines 1333–2483; `State` has 37 fields |
| Rule modules import everything from the parent and can reach all engine state | Still true and larger: 15 production modules begin with `use super::*` (9 before); the new ones are attachments, provider profiles, restart continuation, session title and steering |
| Moving code into files did not narrow ownership | Still true: only `sphyrna-queue` takes explicit inputs |
| A publisher could do fallible reads after commit | Solved for durable writes: events are prepared before commit and publication cannot fail |
| Provider crate ships the test provider; no import-boundary check | Solved (GEN-59, GEN-56, GEN-64) |
| One shared UI controller copies every domain into one state | Still true: `apps/desktop/src/app/session-controller.ts` is 889 lines with one listener list |
| No measurement baseline | Still open (GEN-62) |

## Engine core

Candidates, most valuable first. "Small" changes keep behavior and saved data.

| Change | Where | Why | Size and risk |
| --- | --- | --- | --- |
| Split `dispatch_prepared` one command family at a time: the first-Turn builder for `StartSession` (it duplicates `send_message`), then admission revalidation as a pure decision in the `sphyrna-queue` shape, then the post-commit follow-ups | `lib.rs:1333-2483`, `continuation.rs:46-225`, `queue.rs:363-413` | Every feature of 2026-11-20 grew this function; review and change cost | Large; medium to high risk. Write the missing admission-race tests first |
| One function for "a provider version was observed" | Five to six copies: `lib.rs:2384-2418`, `queue.rs:418-450` and `548-578`, `provider_ingest.rs:63-104`, `provider_checks.rs:415-424` and `455-459` | Change cost and one real inconsistency (see possible defects) | Small to medium; medium risk. The provider-version decision D-54 changes this code anyway |
| One 64 KiB live-fragment splitter | Three copies: `lib.rs:1222-1246`, `lib.rs:2830-2845`, `history_projection.rs:351-370` | The reserved count must equal the published pieces, or the sequence drifts or an `expect` panics | Small; low risk |
| One "stop all live work" routine | `lib.rs:808-834`, `860-885`, `2688-2718` | A new live resource must be added in three places | Small; low risk |
| Clone the Session summary only for durable events | `provider_ingest.rs:168` clones it, queued texts included, on every streaming delta | Work under the engine lock | Small; low risk |
| Recovery state as an internal enum | `runtime_recovery_error` is matched by string prefix at `lib.rs:636`, `provider_checks.rs:96` and `130` | A copy edit would break startup checks | Small; low to medium risk |
| Narrow `use super::*` in each module as it is touched | 15 modules | Ownership becomes visible | Medium, spread over other changes |
| Carry loaded attachments into the second admission pass | `lib.rs:1437` reads up to 16 MiB under the lock twice | Lock time | Small to medium |
| Move path system calls out of the lock | `provider_registry.rs:119-132`, `managed_workspace.rs:34-45`, `canonicalize` on user paths | A hung network mount would stall every command and read | Medium; only with evidence of a hang |
| Batch durable provider snapshot events drained from one receive | `lib.rs:2611-2624`; each usage, task and header event is its own fully synchronous transaction | Disk writes per event | Medium; only after measurement |
| Deterministic identifier for an automatic continuation | `restart_continuation.rs:147-173`, `234-330` | Receipts would deduplicate, replacing ticket and attempt bookkeeping | Medium; changes receipt keys, not the schema |

Smaller moves: approval `answer` from `setup.rs:210-268` into `question.rs`;
one "directory is unchanged" helper (`continuation.rs:104`, `queue.rs:215` and
`405`, `provider_registry.rs:128`); the unreachable `SessionRemoved` arm in
`history_store.rs:556-562`; a `Command::session_id()` accessor replacing four
hand-written match lists.

Leave alone: the migration ladder in `history_store.rs`, the large
storage-invariant test file, folding `SubmitAttachedMessage` into the message
commands, typed rejection errors and the seven public constructors.

## Contracts

- `EntityUpdate` and `SessionDetail` are exported to TypeScript but no UI code
  imports them.
- The same thing is called "draft" in `DraftChanged` and "setup" in
  `Command::Configure` and `SetupState`.
- Snapshot optionality differs for similar lists: `providerProfiles` and
  `restartContinuations` are optional, `providerChecks` is not.
- `Session` has drifted from `SessionSummary` and is used only by diagnostics
  and the mock.

## Adapters, runtime and host

| Change | Where | Why | Size and risk |
| --- | --- | --- | --- |
| Keep the last lines of provider standard error | The launchd job and the launcher both discard it (`crates/sphyrna-runtime/src/lib.rs:513`, `714`) | A provider crash shows only "ended without a result" | Medium. Also filed for M1 |
| Run job cleanup and `launchctl` off the async workers | `sphyrna-runtime` `lib.rs:530`, `610-683`; called from both adapters | Worst case about six seconds per blocked worker thread | Small; no behavior change |
| Report the first error together with a cleanup error | Codex `lib.rs:140-142`, `661-662`; Claude `lib.rs:221-222`, `570-571`; runtime `lib.rs:949` | The cleanup message replaces the real cause | Small; wording only |
| Stop storing message and reasoning text the Codex adapter never reads | `crates/sphyrna-codex/src/lib.rs:957-961`, `1001` | Memory and copying grow with long output | Small |
| One JSONL transport, one executable search, one version probe | Near copies in `sphyrna-codex` and `sphyrna-claude` that already drifted (Codex also searches `~/.cargo/bin`) | Each provider fix must be made twice | Small, small, medium |
| Provider-specific attachment encoders out of the shared crate | `crates/sphyrna-provider/src/attached_input.rs:18-55` | The shared crate knows both providers | Small |
| Break up the Codex `run` function | `crates/sphyrna-codex/src/lib.rs:527-660` | The formatter cannot format it | Medium; moderate risk |
| One host error mapping; acceptance wiring in its own module | `apps/desktop/src-tauri/src/main.rs:95-145`, `288`, `378-456`; `attachment_commands.rs` | Some commands record local errors, others return raw text | Small |
| Build only `index.html` for a packaged app | `apps/desktop/vite.config.ts` builds the mock and fixture pages too | They would ship inside the bundle | Small. Part of packaging |

Checked and sound: attachment and editor path handling, Tauri permissions, and
no panic on provider input in the adapters.

## UI state

The shared controller holds eleven sources, history view recovery, question and
composer drafts, attachments, selection, send and work actions.
[GEN-57](https://linear.app/gencberke/issue/GEN-57) and
[GEN-58](https://linear.app/gencberke/issue/GEN-58) cover the two extractions
M1 needs; the [M1 closeout plan](m1-closeout.md) says how narrowly. What
remains after M1 is the history view lifecycle and the selection queue.

## Possible defects and reliability risks

None was reproduced; each needs one run before it is called a defect.

1. A queued Turn that starts on a tested version leaves a stale "untested
   version" warning on the draft: `queue.rs:558-578` updates it only when the
   version differs, the other copies always update.
2. `AcknowledgeVersion` indexes `provider_checks` directly (`lib.rs:1763`). A
   missing entry would panic under the engine lock, and a poisoned lock fails
   every later command.
3. Stop revokes a response permit before its commit (`lib.rs:2131-2133`). No
   visible effect today because the failure path revokes all permits.
4. A rebuilt or re-signed runtime launcher loses macOS folder consent, and the
   five-second connection limit (`sphyrna-runtime` `lib.rs:535-540`) expires
   while the consent prompt is showing.
5. The Claude adapter has no watchdog for the process exiting; a child that
   kept its output open would leave the Turn waiting.
6. Host shutdown awaits the engine without a limit of its own
   (`main.rs:594`).

## What T3 Code does better

At the pinned commit, limited to ideas that fit the invariants in
[architecture](../architecture.md#invariants-to-preserve) and need none of the
excluded machinery.

- **Commit batching.** `ProviderCommitBatch.ts` groups snapshot events (64
  events or 1 MiB) and flushes on control events.
- **Pure planners over explicit state.** `planProjectCommand` and
  `ProviderSessionTransitionPolicy.ts` take a state subset, identifiers and
  time and return a result: the shape of `sphyrna-queue`.
- **Derived continuation identifiers.** `RestartContinuation.ts` names the
  message after its source run, so receipts deduplicate.
- **Provider error detail.** The Codex client keeps the last 8 KiB of standard
  error and adds an excerpt when the process ends.
- **Login-shell environment.** `DesktopShellEnvironment.ts` captures an
  allow-list (`PATH`, locale, `SSH_AUTH_SOCK`, certificate variables), caches
  it and applies it to the process. Sphyrna captures `PATH` only.

Not better: T3 Code's orchestrator file is 14,675 lines, its attachment claims
are files rather than rows in the same transaction, and it kills a process
group where Sphyrna owns a coalition.

## Test structure

- In-crate tests reach private state and raw SQL (`history_paging_tests.rs` has
  33 `state.lock()` uses), so any change to `State` edits them. New tests go
  through public interfaces.
- Some "nothing happened" checks wait a fixed 100 ms
  (`tests/queue_questions.rs:244`, `337`, `411`);
  `tests/restart_continuation.rs` uses paused time and is the model.
- No test asserts the admission race refusals by message: profile, work mode,
  model or setup changed while checking; an unacknowledged version before
  resuming; a different confirmed conversation; sequence exhaustion.

## Rules that hold for any revision

The [invariants](../architecture.md#invariants-to-preserve) hold. One command
family at a time, with the app working between steps. No schema, behavior or
saved-data change inside a structural step. Still excluded unless the owner
reopens them: a stored event log or outbox, an event bus, a new state library,
a repository-trait framework, runtime reuse, a database worker and a
concurrency rewrite. No evidence of a problem is a valid reason to leave code
alone.

## Open questions for the brainstorm

- Which M2 features (child Sessions, background continuation, worktrees,
  window-close lifetime) set the shape the engine must reach, and in what order.
- Whether the engine lock stays one lock per engine or narrows to one per
  Session, as "serialize per session, parallelize across sessions" in
  [architecture](../architecture.md#what-we-take-from-t3-code) implies for M2.
- What to measure first under GEN-62: startup, streaming and control delay.
- Whether the adapter crates share a process and protocol layer before a third
  provider is considered.

## Implementation review

- **State:** not applicable. This is research; no implementation is assigned.
- **Last review:** none.
- **Open findings:** not assessed.
