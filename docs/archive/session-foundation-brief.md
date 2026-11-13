> Historical record, archived 2026-11-13. Original location: `docs/session-foundation-brief.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Session foundation implementation brief

Status: implemented and strict-reviewed (2026-11-13); all required deterministic
and live gates passed. Continued under the owner’s overnight authorization.
Scope: roadmap package 1a (D-27). Base: the commit that contains this file.

## Goal

Replace the one-Session, one-Turn shape of the engine, store, contracts and
session screen with one that carries many Sessions and Turns at a cost that
follows the change. The user-visible gain is small on purpose: a real Session
list, "New session", and selecting between Sessions. No follow-up message.

Why now: every later M1 package (follow-up, Projects, Claude, checkpoints) edits
the same seams. Findings 1–3 and 8 in `independent-review-2026-11-12.md` show
what is wrong today, with file references.

## Read first

`AGENTS.md`, `status.md`, `working-agreement.md`, `testing.md`,
`specs/session-foundation.md`, `specs/durable-history.md`,
`specs/first-codex-turn.md`, `architecture.md` ("Current durable-history
boundary", "UI and engine seam"), D-24 to D-27 and D-30.

## Ownership

One implementation session owns the connected paths for this package:
`crates/`, `apps/desktop/src-tauri/`, `apps/desktop/src/screens/`,
`apps/desktop/src/generated/`, `tests/native/`, `scripts/`, and the engine docs
named under "Docs in the same change". Composites under
`apps/desktop/src/components/` change only where a real list or several Turns
need a prop they lack. Record the exception in `status.md` before starting. No
competing writer on those paths.

## What has to change

Structure is yours to decide within `AGENTS.md`; these are the seams the spec
forces open.

- **Store.** Schema version 2 with Session, Turn, Item and Request rows and the
  receipts table; drop `projection`, `events` and `effects`. Keep one writer,
  the ownership lock, DELETE journaling, FULL synchronous and the bounded busy
  wait. Migration from version 1 runs in one transaction and reads the version 1
  projection JSON. Sanitizing unfinished content before SQL stays where it is
  enforced today.
- **Engine state.** Sessions keyed by id; runtimes and response permits keyed by
  Session. Remove `sessions.first()`, `turns[0]` and `runtimes.last()`. Do not
  clone the whole state per provider update and do not compare whole snapshots
  to decide whether to commit: decide from the update what changed.
- **Provider boundary.** Command output arrives as an appended fragment, like
  message text, instead of the accumulated output on every delta. Update the
  Codex adapter and both scripted peers accordingly. This is the only protocol
  vocabulary change; do not start resume work.
- **Contracts.** Summary, detail and per-entity updates as the spec lists them.
  Regenerate the TypeScript; extend the wire test to the new update kinds.
- **Host.** Commands that take the engine lock or wait on the store run off the
  main thread. Add the detail read. Keep the acceptance-only switches as they are.
- **Screen.** `session-screen.tsx` holds list, selection and detail state from
  the stream; mapping modules stay one per feature. Render Turns in order.
- **Leftovers to remove on the way:** the default development workspace, the
  "Fake model" default and the development-context fields that only described
  the singleton, where they are no longer needed.

Leave alone: `runtime_job.rs` ownership, approval normalization, the Codex
version check (D-28 belongs to 1b), receipts semantics.

## Fixtures for migration

Produce version 1 stores with the build at `7665f69` (a worktree of that commit
is enough): one completed Turn with an approval receipt, and one captured with
an active Turn and a pending Request before relaunch. Commit them as SQL text
under `tests/` and record how they were made. They must be real output of the
old build, not hand-written rows.

## Order of work

1. Contracts and the store with its migration, proven headlessly against the
   fixtures and a forced mid-migration failure.
2. Engine state and provider boundary; existing headless suites green.
3. Host and screen; existing A, C and H native cases green through the new
   commands. Launch now shows the new-session view, so the existing relaunch
   cases open their Session from the list before reading history.
4. N1–N6. Then the two real-provider runs.

## Checks and report

- `pnpm check` on the final tree, and `pnpm test:native` evidence for N1–N5.
- One `pnpm test:native --history --live --case H6` and one
  `pnpm test:codex:live --case L2`, both on the delivered build
  (`gpt-6-luna` / `medium`). No other model calls.
- Run `pnpm test:engine` once directly after a clean build as well. If the known
  cold-build failure appears (`testing.md`, "Known evidence limits"), the reopen
  assertion now prints its cause: record it. Fix it only if the cause is in this
  package's code.
- Regression tests must fail on the old code. N6 records the measured write and
  update sizes before and after.

Report: what changed and why, each case as passed, failed or unverified with its
evidence path, the two live results, what is unverified, and decisions needed.
Commit on a branch at reviewed boundaries; the diff is the review record. No
push or PR.

## Docs in the same change

`specs/session-foundation.md` and `specs/durable-history.md` (mark the store
shape superseded), `architecture.md` ("Current durable-history boundary"),
`crates/sphyrna-provider/README.md`, `testing.md` (new cases and commands),
`design/engine-needs.md` and `design/ui-backlog.md` rows that become real,
`status.md`.

## Not in this package

Follow-up messages, resume, the provider conversation reference being written,
Project groups, rename, delete, pin, unread, search, archive, receipts pruning,
packaging, any Claude work.

## Delivery and strict review (2026-11-13)

The implementation replaces full-history rewrites with changed entity rows and
receipts, and whole-Session live updates with entity/fragment updates. Session and
provider-reference indexes keep ingestion local; runtimes and response permits
are scoped to their Session. The screen has a real newest-first list, reusable
New session draft, sequence-fenced detail reads and ordered Turns. Normal launch
has no default development workspace or fake model context.

Strict review found and corrected three concurrency/cost issues:

- Async host connects could finish in reverse order and replace the live channel
  with a discarded one. Subscription creation through forwarding replacement is
  now serialized by an async mutex, off the window thread.
- The initial renderer reducer scanned all Items and rebuilt unchanged Markdown
  per fragment. It now indexes Items and notifies only the changed Item's
  `useSyncExternalStore` subscriber; unchanged rows are memoized. Detail reset
  notifies retained subscribers so same-Session resync refreshes their content.
- A new draft inspection could invalidate the executable of an accepted Turn
  before its runtime first polled. `Provider::for_turn` freezes the verified
  configuration synchronously; Codex snapshots its executable selection.

Re-review found no residual correctness issue and no owner decision. The provider
binding regression fails without the snapshot with the actual error
`Check Codex setup before starting work`; red evidence is
`artifacts/engine/2026-11-12T21-56-54.349Z/` and
`artifacts/session-foundation/provider-binding-red.log`.

### Proportional-cost evidence

Same host/debug configuration, 1,000 saved Items with 2,048,000 text bytes and
300 appended 32-byte fragments. Measurement includes actual ingestion and JSON
serialization; completion writes are observed with real SQLite audit triggers.

| Measurement | `7665f69` | New implementation |
| --- | ---: | ---: |
| Fragment processing | 17,488.7 ms | 2.99 ms |
| Largest delta update | 2,307,828 bytes | 189 bytes |
| Total delta updates | 690,913,114 bytes | 56,614 bytes |
| Completed-Item write payload | 4,615,394 bytes | 10,293 bytes |
| Written rows | whole projection + full event | target Item + its Session only |

The old build fails the bounded-update assertion. Original logs and its benchmark
source: `artifacts/session-foundation/cost/`. The new test also enforces a 1-second
bound and a 512-byte delta bound. The renderer correction separately checks
1,000 historical Items/300 deltas: zero historical notifications and timeline
invalidations, only 300 active-Item notifications. `tests/session-detail-cost.mjs`
also covers the detail sequence fence and same-id reset notification.

The initial reviewer probe executed the actual pre-correction client reducer:
one fragment among 1,000 Items read 1,001 Item ids. Markdown reparsing was traced
through the components, not timed. Engine timing is not claimed as native render
throughput or physical-input verification.

### Verification record

Final source aggregate: `artifacts/check/2026-11-12T22-00-24.896Z/`.
Native build/results: `artifacts/native/2026-11-12T22-01-06.955Z/`.
Acceptance binary SHA-256:
`6d0381c569c8eec9e29f0794f910cff2fabe1d51d559eb2484bc6f6735f137c5`.

| Gate / case | Result | Evidence |
| --- | --- | --- |
| `pnpm check` | passed | aggregate directory above; static, normal-host, contracts, headless, detail-stream and native steps |
| A1–A6 | passed (6 variants) | native `skeleton/results.json` |
| C1–C6 | passed (9 variants) | native `codex/results.json` |
| H1–H5 | passed (11 variants) | native `history/results.json` |
| N1 completed / pending / failed migration | passed | native `foundation/N1-*/result.json` |
| N2 new Session beside migrated history | passed | native `foundation/N2/result.json` |
| N3 switch/reload/approval isolation | passed | native `foundation/N3/result.json` |
| N4 concurrent workspaces / busy folder / Stop isolation | passed | native `foundation/N4/result.json` |
| N5 loss and idempotent recovery | passed | native `foundation/N5/result.json` |
| N6 real-store proportional cost | passed; old build failed | cost evidence above, also aggregate engine test log |
| H6 actual Codex history | passed | `artifacts/native/2026-11-12T22-03-22.631Z/history/H6/result.json` |
| L2 actual Codex approval | passed | `artifacts/native/2026-11-12T22-03-58.555Z/live/L2/result.json` |

The first clean-package `pnpm test:engine` run did not reproduce the historical
ownership-lock flake. It exposed an obsolete test expectation that a receipt-only
command increments the live entity sequence; the expectation was corrected and
the suite passed. Both logs are in `artifacts/session-foundation/`.

Earlier native H1, C1–C6, H1–H5 and N1–N5 passed; final evidence below supersedes
those pre-review builds. No model calls have been used by fixture generation,
headless checks or deterministic native acceptance.

Both live runs used installed Codex 0.167.0, gpt-6-luna / medium and the exact
acceptance binary hash above. H6 confirmed the file contents, retained ids/history
and no additional provider traffic after relaunch. L2 observed a genuine native
protected-path approval, absent effect before approval, correlated one-time answer,
resolved receipt and the correct file afterward. Two model Turns total in 1a.

No required 1a scenario remains failed or unverified. Existing physical keyboard/
hover, ordinary packaged-app and broader U2 limits remain as documented in
`testing.md`; none is claimed closed by these tests. No new owner decision.
The strict review/re-review and this source diff are the review record. No push,
tag or PR. Next: 1b protocol investigation, under the overnight conditional
agreement recorded in `status.md`.
