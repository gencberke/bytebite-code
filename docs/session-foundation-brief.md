# Session foundation implementation brief

Status: ready to implement; `specs/session-foundation.md` is `agreed`
(2026-11-13). Not yet dispatched.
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
