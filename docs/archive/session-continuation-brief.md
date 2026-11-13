> Historical record, archived 2026-11-13. Original location: `docs/session-continuation-brief.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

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

## Implementation and review (2026-11-13)

The adapter opens durable conversations and resumes the stored ID in a new
runtime for each explicit follow-up. Every run checks sign-in and fixed policy;
missing history never starts a replacement. The engine keeps message receipts,
confirmed references and ordered Turns; old/unconfirmed Sessions stay read-only.
Schema v3 adds exact owned-runtime records and atomic v1/v2 migration. Both
inspection and Turn jobs commit a label before registration and boot/coalition
identity before provider exec. Launch reaping runs independently of history
reads and blocks work until confirmed cleanup.

Untested versions require exact-version acknowledgement for the app run. Unknown
non-blocking Items become durable notices of observation; bounded command output
retains its tail/drop count. The composer sends follow-ups only while idle and
keeps Stop available even when a retained draft cannot be sent.

Strict review caught two product issues: post-cap output was being sent as full
Item updates with per-fragment SQL, and a delayed run-version observation could
invalidate newer draft setup. Both were corrected and re-reviewed. Existing cost
coverage proves trimmed UTF-8 fragments remain incremental with zero additional
SQL writes; a controlled version/setup race is red without its fence and green
with it. A native T8 failure also exposed incomplete persistence of an unknown
activity notice; the notice is now complete as an observation, without claiming
anything about the unknown work's outcome. The final sanity review found no
residual issue in that correction.

The confirmation-to-store loss check now kills a dedicated child test process
with SIGKILL while ingestion is locked after the provider enqueues confirmation.
Reopening recovers interrupted history without a reference and refuses follow-up
without provider traffic. This is actual process loss, not the earlier SQL-failure
proxy. Runtime-token failure coverage separately prevents provider exec when the
second ownership commit fails.

Evidence prepared before final acceptance:

- Baseline T1 fails on the exact accepted 1a binary (missing conversation
  reference): `artifacts/native/2026-11-12T22-15-00.052Z/`; retained binary hashes
  are in `artifacts/session-continuation/baseline-bin/manifest.json`.
- Terminal/cleanup and stale-version red/green logs:
  `artifacts/session-continuation/engine/`.
- Early native T1–T3, T5–T7 passed in focused runs. T4's final visible error was
  present but its selector read an older Turn's error; T7 reused a WebDriver
  element from the pre-relaunch connection. Those harness errors were corrected.
- An early aggregate A6 run exposed fixture teardown racing the final history
  commit: both Quit helpers now wait for host exit after provider cleanup before
  driver teardown. The next A6 run passed; no product recovery rule was weakened.

The final aggregate/native and LT1/LT2/L2 results below are the acceptance
boundary; early attempts above are diagnostic evidence, not substituted passes.

Final scope review retained the existing 8 MiB output bound required by D-29;
the initial 64 KiB candidate would have discarded previously retained output
and was corrected before delivery. Native T8 checks exact tail bytes and drop
count at the agreed bound. No new owner choice was inferred.

The first live LT1 failed after resume because a previous-Turn token-usage
notification was correlated as if it changed current work. The corrected guard
ignores only unhandled notifications without an RPC id, preserving all work and
blocking-request identity checks. Strict review found no residual blocker;
scripted reproduction was red before and green after the correction (paths in
`reference/codex-continuation-findings.md`). The retry passed two real file-writing
Turns across Quit/relaunch. The first LT2 attempt could not establish application
reaping: Codex itself ended the ordinary child when the host disappeared. That
attempt is failed evidence, not a reaping pass; the retry asks real Codex to launch
a detached child whose survival is asserted before application reopening.

### Final acceptance

`pnpm check` passed on the delivery sources:
`artifacts/check/2026-11-12T22-53-03.013Z/`.
All 41 deterministic native variants passed in
`artifacts/native/2026-11-12T22-53-46.952Z/`:
A1–A6 (6), C1–C6 (9), H1–H5 (11), N1–N5 (7), T1–T8 (8).
The same aggregate includes the wire contract, engine lifecycle, real-process
confirmation-loss, duplicate-message, terminal/cleanup, stale-version and
incremental output/detail cost checks. Final acceptance host SHA-256:
`2ade463095640f4a70a87a8dcce6e7b189abcf867786d0ff5a108983efcd0b70`.

Live LT1, LT2 and L2 passed on the corrected pre-aggregate build at
`artifacts/native/2026-11-12T22-51-10.785Z/`, `22-52-18.955Z/` and
`22-52-49.329Z/` respectively. The aggregate rebuilt the host with a different
binary hash; the final live rerun below therefore verifies the exact delivery
binary. These are explicit gpt-6-luna / medium runs, never part of `pnpm check`.

| Final gate | Result | Evidence |
| --- | --- | --- |
| LT1, real follow-up after Quit/relaunch | passed | `artifacts/native/2026-11-12T22-57-02.475Z/continuation/LT1/` |
| LT2, real host loss/application reaping/follow-up | passed | same run, `continuation/LT2/` |
| L2, protected file approval and Turn-lifetime label | passed | `artifacts/native/2026-11-12T22-57-46.972Z/live/L2/` |

Both final live runs match the aggregate host hash above. LT2 asserts the real
detached child's PID remains alive after host SIGKILL and before opening the app;
application startup removes it before the explicit follow-up completes. T5 also
proves unrelated work and another store's runtime remain alive. Required 1b gates
are all passed; earlier failed attempts remain recorded above. Seventeen real
Luna/medium Turns were requested in 1b: four protocol investigation, eight initial
acceptance/diagnostic Turns and five final same-binary acceptance Turns. Together
with 1a's two, this overnight implementation used nineteen so far.

No new owner decision. Other provider versions, general packaging, physical
keyboard/hover acceptance and broader U2 remain unverified as already recorded;
this package does not close those boundaries. Strict review found no residual
blocker. Local commit only; no push, tag or PR. Group 2 may start from this accepted
checkpoint under the reviewed `projects-and-sessions-brief.md`.
