# Session continuation implementation brief

Status: Step 1 completed 2026-11-13 with four model Turns. Protocol findings
and spec clarification passed strict review; implementation is active. The owner
authorized overnight progression when findings match accepted decisions.
Scope: roadmap package 1b (D-26, D-28, D-29). Base: accepted package 1a.

## Goal

Follow-up messages in a Session and continuation after restart through Codex's
own conversation, with truthful states when that is not possible, and with the
application itself ending runtimes a lost run left behind.

## Read first

`AGENTS.md`, `status.md`, `working-agreement.md`, `testing.md`,
`specs/session-continuation.md`, `specs/session-foundation.md`,
`specs/first-codex-turn.md`, `specs/durable-history.md`,
`reference/codex-first-provider-findings.md`,
`crates/sphyrna-codex/README.md`, D-21 to D-29, and findings 4–6, 9 and 10 in
`independent-review-2026-11-12.md`.

## Step 1: investigation, before the spec is agreed

Record the answers in `reference/codex-continuation-findings.md`, in the manner
of the first-provider findings: what was run, on which version, what was
observed, what stays unverified. Use the installed Codex with the existing
sign-in in disposable folders, speaking the app-server protocol directly; no
product code. Budget: at most six model turns in total.

Establish, with observed evidence:

1. Starting a durable conversation: which field makes it durable, what the
   provider returns as its handle, and where it keeps the history.
2. Resuming in a new app-server process by that handle: required parameters,
   what comes back, and whether the next turn has the earlier context.
3. Whether workspace, model, sandbox, approval policy and reviewer must be sent
   again on resume, and what the response reports as effective. A resume must
   not silently fall back to the user's broader defaults.
4. Resume when the stored history is missing, and when the workspace folder is
   gone: the exact error shapes.
5. Resume after a turn that was cut off by killing the app-server mid-work.
6. Whether a session-scoped approval, command or file, still applies after a
   resume in a new process.
7. Whether starting or resuming launches the user's hooks or MCP servers before
   a turn starts, since reading history must not.
8. What a newer or older CLI does at `initialize`, if another version is
   available without installing anything; otherwise leave it unverified.

Then update the points marked **(verify)** in the spec, list any new open
question for the owner, and stop for agreement. If resume cannot do what D-26
assumes, report that before anything else.

## Ownership

As in package 1a: one implementation session owns `crates/`,
`apps/desktop/src-tauri/`, `apps/desktop/src/screens/`,
`apps/desktop/src/generated/`, `tests/native/`, `scripts/` and the engine docs
below. Composer and request composites change only for the read-only reason,
the version warning and the approval label.

## What has to change

- **Codex adapter.** Split the single run loop into a small state holder and
  per-message handling before adding to it; it gains start-or-resume, the
  confirmed-reference report and the ownership-token report. Remove the
  process-list scan on every message; keep root-exit detection on the existing
  timer. Tested-version list replaces the exact match. Unmodelled non-blocking
  Items become notices; command output is bounded by truncation.
- **Ownership.** The launchd job label is the natural token. Record it durably
  before the runtime can start provider work, clear it after confirmed cleanup,
  and at launch end every recorded job and its coalition before allowing work.
  The record belongs to the store, so a job started by another store or another
  application is never selected by name pattern.
- **Engine and store.** Message command, reference stored with the Session and
  instance, owned-runtime records, the acknowledgement held in memory. A schema
  migration only if 1a did not already provide the columns.
- **Scripted peer.** Keeps conversations across processes in its control
  directory so resume, missing-history, mismatch and version scenarios are
  scripted, and so detached work can outlive a killed host.
- **Screen.** Composer enabled on a continuable idle Session; read-only reason
  otherwise; version warning with its acknowledgement.

## Checks and report

- `pnpm check`, native T1–T8 with the existing A, C, H and N cases, headless
  additions named in the spec.
- LT1 and LT2 once each on the delivered build, plus one L2 if approval
  normalization or its labels changed. `gpt-6-luna` / `medium`.
- T5 and LT2 must show the application doing the reaping. The crash fixture's
  own cleanup may remain as a safety net but is reported separately.
- Report format and commit rules as in `session-foundation-brief.md`.

## Docs in the same change

`specs/session-continuation.md`, `specs/first-codex-turn.md` (first-message
limit, D-28, D-29), `specs/durable-history.md` where recovery text changes,
`crates/sphyrna-codex/README.md`, `architecture.md`, `testing.md`,
`reference/codex-continuation-findings.md`, `design/engine-needs.md`,
`design/ui-backlog.md`, `status.md`.

## Not in this package

Queue and steer, model change inside a Session, automatic continuation, idle
runtime reuse, provider questions, Projects, Claude, packaging.

## Step 1 result

See `reference/codex-continuation-findings.md` and
`artifacts/session-continuation/protocol/`. Four Luna/medium Turns established
durable start, fresh-process context, renewed file approval, and continuation
after process loss. Missing history returned a specific error; missing cwd was
accepted by Codex, confirming the local preflight requirement. MCP startup occurs
on resume before work. The available older version initialized without a model
call. No conflicting product decision was found. Product-level LT1/LT2 and runtime
reaping are not yet verified. The owner explicitly superseded the per-slice stop
and initial live-call budget for this overnight run; calls remain purposeful.

Strict review found no agreement blocker. The wording about killed work was
corrected to an active Turn (the evidence does not guarantee text had begun).
Runtime ownership review requires a committed token before job registration and
a committed coalition/boot identity before provider exec; cleanup failure retains
the record. These are implementation checks, not new product decisions.
