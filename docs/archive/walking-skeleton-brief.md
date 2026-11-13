> Historical record, archived 2026-11-13. Original location: `docs/walking-skeleton-brief.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Walking skeleton implementation brief

Status: accepted after coordination re-review (2026-11-11). Roadmap step 3 is complete. The coordination chat owns scope and review; the implementation chat has stopped after this package.

Starting baseline: 207 files copied with SHA-256 manifest to `/tmp/sphyrna-baseline-20261111T223138` before edits. Native smoke and A1–A6 are now verified; see the delivery record below.

## Coordination acceptance — 2026-11-11

Both review findings are closed; no new blocking finding was identified in the
correction. The coordinator checked the bounded diff and all 250 delivered file
hashes against the correction after manifest; there were no unreported changes.
The engine reviewer independently confirmed the interrupt/terminal ordering fix.

The original external-peer reproduction now returns Completed, no error and the
full final text in 3/3 fresh attempts. Evidence:
`artifacts/regression/walking-skeleton-correction/coordination-repro.log`.
The coordinator also reran `pnpm test:native`: A1–A6 passed under
`artifacts/native/2026-11-11T20-38-47.059Z/`, including displayed-result assertions.
The Interrupted screenshot was inspected and every recorded child PID was gone.
The implementer's final aggregate and isolated negative-visibility evidence
were reviewed; their exact paths are in the correction delivery below.

Source changes were limited to the authorized correction; subsequent coordination
edits only record acceptance and the owner's next-slice choices. Original and
correction delivery manifests remain immutable evidence of their deliveries.
Validation is on macOS; the new closed-input regression is Unix-specific.
Broader U1/U2 debt and other-platform verification are not closed by this review.
The historical authorization and delivery sections below retain their original
pre-review status language. No commit, push, PR or real-provider implementation
was performed. Provider scope decisions are recorded in `decisions.md`.

## Authorized review correction package — 2026-11-11

The owner authorized the same implementation chat to fix the following two
review findings, run the relevant checks and return for coordination review.
The first real provider is not part of this correction package. The earlier
delivery below is historical evidence, not approval to close roadmap step 3.

1. **Preserve completion when Stop races a closed provider input.** In
   `crates/sphyrna-provider/src/process.rs`, the biased control branch attempts
   the interrupt write before reading pending stdout. If the child has emitted
   final text and Completed and closed stdin, BrokenPipe exits the adapter before
   that output is read. The engine then reports Failed and loses the final text.
   Coordination reproduced this 3/3 times with the real engine, ProcessProvider
   and a separate protocol-conforming child. Preserve bounded reading of terminal
   evidence in this case; a failed interrupt write must not discard an already
   emitted completion. Keep missing-terminal/protocol errors meaningful, Stop
   deadlines bounded, shutdown responsive, and child processes reaped. Merely
   reversing select priority is insufficient if continuous output can starve Stop.
2. **Verify the visible terminal result in native acceptance.** In
   `tests/native/walking-skeleton.mjs`, `terminal()` checks data-turn-status and
   control removal but not the displayed Completed/Interrupted presentation.
   Extend the existing native scenarios to check visibility and appropriate
   user-visible outcome text, without freezing variable elapsed time or replacing
   ordinary UI actions with state injection. Current rendering is correct; this
   finding concerns regression coverage. Retain the existing visible Stopping
   and failure-alert checks.

The local reproduction is at
`/var/folders/3d/zfczsq5503g_vx72lx3bscjw0000gn/T/sphyrna-review-stop-race-l97s2eei/`
(`src/main.rs`, `peer.py`, Cargo manifest). It pauses scheduling of the single
runtime thread after the initial partial output while the separate peer emits
the rest and closes stdin, queues Stop, then resumes the adapter. Reusing its
run directories requires clearing only its prior gate files or using fresh
directories. Treat it as evidence, not a required Python dependency: prefer the
existing Rust fake process and integration harness for the permanent regression.

Ownership is limited to the process adapter, the existing fake provider and
engine integration tests, the native acceptance test, and their directly related
protocol/testing/status documentation. Modify engine or screen production code
only if the root cause demonstrably requires it. The implementer owns shared
docs for this package after dispatch; coordination remains read-only until
delivery. Preserve other edits; do not start agents/chats or commit/push/PR.

Completion criteria:

- Capture the correction's starting source baseline and retain a separate
  before/after manifest and patch; preserve the original skeleton review evidence.
- Add a deterministic real-process integration regression for final text plus
  Completed already emitted, provider input closed, and Stop pending before the
  adapter reads that output. Prove it fails on the pre-fix adapter and passes
  with the fix, with full final text, Completed outcome and process cleanup.
  Use gates/observable conditions and bounded waits, not timing luck or engine
  internals mocked out. Existing transport-failure and interruption coverage must
  continue to pass.
- Strengthen the existing native acceptance assertions as described above. Give
  runtime evidence that they inspect visible presentation; where a focused
  negative probe is used, keep it separate from ordinary acceptance and restore
  the original rendering. Do not add a redundant suite or source-text tests.
- Run relevant focused checks during development, then one final `pnpm check`
  on the combined result, including native A1–A6. Record commands, red/green
  regression evidence, native artifacts and the tested source baseline.
- Update the delivery record, testing details where needed and `status.md`.
  Keep step 3 in review until coordination accepts the correction. Report the
  change set, results, unverified points and any required decisions in this chat,
  then stop; do not begin provider research or implementation.

Coordination's pre-correction aggregate passed at
`artifacts/check/2026-11-11T20-11-39.111Z/results.json`, with native evidence under
`artifacts/native/2026-11-11T20-12-14.195Z/`. These green results did not cover the
closed-input race described above.

## Review correction delivery — 2026-11-11

Both authorized findings are addressed and the combined `pnpm check` passed.
Step 3 remains in review until coordination accepts this correction. No real
provider work, commit, push or PR was started.

### Result and bounded change set

`ProcessProvider` now retains a failed interrupt write as error context instead
of returning before reading stdout. The fixed Stop deadline starts before the
write and caps that write as well as subsequent reading. A buffered terminal
frame determines the outcome, preserving all prior text. Without terminal
evidence, EOF, malformed protocol or deadline expiry still fails usefully,
including the interrupt error. Deadlines have priority over ready output;
controls keep priority over stdout. Shutdown still kills/reaps the owned peer.
Engine and screen production code did not need changes or new dependencies.

The existing Rust fake child has Unix closed-input scripts. One new engine
integration regression holds the current-thread runtime until the child has
flushed its last output and closed its sole stdin handle, confirms the engine
still has only the initial partial text, then queues Stop before the adapter can
read that output. The same scenario family checks missing-terminal EOF, stalled
stdout, malformed output and shutdown before the long Stop deadline. All cases
check full accepted text, the appropriate outcome and child reaping. The new
regression uses real engine/adapter/process I/O; no private scheduling hook or
Python dependency was added.

Existing native scenarios now require a displayed turn bar and correct visible
result text (Worked for / Interrupted after / Failed after). Variable elapsed
time is not frozen. Failed alerts must be displayed. Gated Stop checks visible
Stopping text and relaunch checks its displayed initial-message prompt. The
observed visible strings are recorded in per-scenario JSON.

Nine source/doc files are modified: the adapter, fake child, existing engine
integration test and native test, provider protocol README, `AGENTS.md` test
count, `testing.md`, this brief and `status.md`. The separate correction baseline
captures all 250 starting source files under
`artifacts/review/walking-skeleton-correction/before/`. Its final `after/`
manifest/source copies, `changes.json` and `changes.patch` are alongside it.
The original skeleton review manifest and patch remain byte-for-byte unchanged;
the correction baseline records their starting hashes.

### Red/green and runtime evidence

| Command/check | Result | Evidence |
| --- | --- | --- |
| `cargo test -p sphyrna-engine --test process_lifecycle closed_input_preserves_pending_completion_and_bounds_failure_and_shutdown -- --exact --nocapture`, pre-fix adapter | expected red, exit 101: Failed/BrokenPipe, only partial text, child reaped | `artifacts/regression/walking-skeleton-correction/red.log`, `red-source.json` |
| Same regression and fake child, fixed adapter | green, exit 0: Completed/full final text; all five outcome/cleanup cases pass | `artifacts/regression/walking-skeleton-correction/green.log`, `source-hashes.json`, `sources/` |
| `pnpm test:engine` | passed: four engine integrations plus one wire representation test | `artifacts/regression/walking-skeleton-correction/engine-integration.log` |
| `pnpm test:native` | passed: focused native A1–A6 with displayed-result checks | `artifacts/regression/walking-skeleton-correction/native-focused.log`, `artifacts/native/2026-11-11T20-29-01.508Z/results.json` |
| One-off native visibility negative probe | expected rejection observed; source unchanged and presentation restored | `artifacts/regression/walking-skeleton-correction/native-negative-visibility-verified/probe-result.json`, `restoration.json`, `A1/failure.png`, `restored.png` |
| Final combined `pnpm check` | passed: all eight aggregate stages, including native build/typecheck and A1–A6 | `artifacts/check/2026-11-11T20-32-22.161Z/results.json`, per-stage logs, `artifacts/regression/walking-skeleton-correction/aggregate.log` |

The pre-fix adapter's SHA-256 matches the captured correction baseline exactly;
it had not been edited when the new regression failed. Sources for the red/fixed
adapter and unchanged regression/fake peer are archived under `artifacts/regression/walking-skeleton-correction/sources/`.
Red/green logs include observable peer stages, engine snapshots and reaped PIDs.

The negative probe reuses the actual A1 runner and native binary, hiding only the
completed turn bar with a temporary CSS rule. The engine remains completed and
the bar contains correct text; the new visible-result assertion rejects it.
The probe then removes that rule and verifies/captures the original visible
result before teardown. It is separate from ordinary acceptance. Its source is
`artifacts/regression/walking-skeleton-correction/native-visibility-probe.mjs` and its log is
`artifacts/regression/walking-skeleton-correction/native-visibility-probe.log`. An initial probe setup attempt hit a
readonly WebdriverIO command; that tool error is retained in
`native-visibility-probe-setup-failure.log`. The verified probe uses WebdriverIO's
command-overwrite API, and the failed setup's owned app was cleaned up.

Final native evidence is under `artifacts/native/2026-11-11T20-32-56.484Z/` (`build.json`, `build.log`,
`webdriver.log`, screenshots, per-scenario JSON and peer journals). Exact tested
host/fake binaries and their hashes are retained under `tested-build/`.

| Scenario | Result | Visible/native evidence under `artifacts/native/2026-11-11T20-32-56.484Z/` |
| --- | --- | --- |
| A1 streaming/completion | passed | `A1/result.json`: visible Worked for result and complete text |
| A2 gated Stop | passed | `A2/result.json`: visible Stopping then Interrupted after; retained text |
| A3 reported failure | passed | `A3/result.json`: visible Failed after and provider error alert |
| A4 unexpected exit | passed | `A4/result.json`: visible Failed after and exit-23 alert; child gone |
| A5 renderer reload | passed | `A5/result.json`: same ids/PID, full text and visible Worked for result |
| A6 explicit Quit/relaunch | passed | `A6/result.json`: child reaped, no history and displayed initial-message prompt |

These are automated macOS Tauri/WKWebView checks through the real UI, IPC, engine
and separate peer. The negative probe is not counted as passing acceptance;
manual user-operated acceptance is not claimed. Existing light/dark, motion and
fixture checks remain in the same native run. No mandatory criterion remains
unverified on this host. The closed-input regression is Unix-specific; other OS
execution remains unverified. No new product decision is required. Coordination
review is the next action; implementation stops at this delivery.

## Goal and authority

Implement `specs/walking-skeleton.md` end to end and establish the running-app acceptance infrastructure in `testing.md`. The owner accepted D-17 to D-19 and explicitly requested D-20. Do not ask again whether to use in-memory state, a fake child process, Tokio or ts-rs. Routine internal structure, standard development dependencies, test scripts and setup choices are yours within those boundaries.

This is implementation work, not a second planning task. Start with the required repository reading and a brief execution outline, then build and verify. A new product choice or a material scope change goes back to coordination with a recommendation. Do not silently implement a different acceptance target.

## Read first

Follow `AGENTS.md` startup instructions. Then read this brief, `specs/walking-skeleton.md`, `testing.md`, `decisions.md` D-17 to D-20, `architecture.md`, `workflows/engine-slice.md`, `design/STYLEGUIDE.md` and `design/engine-needs.md`. Consult the relevant UI/reference sections as needed; do not reread every upstream source.

Useful starting points:

- `apps/desktop/src/app/main.tsx`: currently a placeholder, not the fixture-built session screen.
- `apps/desktop/src/components/app-shell/app-shell.fixture.tsx`: assembly reference using local demo state and no-op callbacks. Reuse the composites, not these fake action handlers.
- `components/session-view/`, `components/session-timeline/`, `components/composer/` and their view types: existing rendering boundaries.
- `apps/desktop/package.json`: current `check` only typechecks/builds the UI; there is no native or engine test setup yet.

## Ownership and collaboration

You are not alone in the repository. Preserve all existing files and others' edits. Do not revert, stash, reset or switch branches. The repo has no commits and all files are untracked, so `git diff` alone cannot establish your change set. Record the starting state and retain a file manifest or equivalent local baseline for review.

For this package you are the sole implementation writer across the following connected paths, temporarily spanning the usual Engine/UI split:

- Root Cargo workspace/toolchain/lock and package/check configuration, `.gitignore`, narrowly named test/check scripts, and test artifacts configuration.
- `crates/` for contracts, provider boundary/fake process and engine; `apps/desktop/src-tauri/` for the thin host.
- `apps/desktop` build/dependency configuration, generated contract types, `src/app/`, new `src/screens/`, feature mappings and minimal necessary composite/view-type adjustments. Preserve the gallery and existing design; no unrelated redesign or cleanup.
- Native acceptance and headless integration tests required by the spec.
- Necessary implementation-status/command updates to `AGENTS.md`, `docs/status.md`, `docs/roadmap.md`, `docs/specs/README.md`, the skeleton spec, this brief, `docs/testing.md` and `THIRD_PARTY_NOTICES.md`. Update UI backlog/engine-needs only where the implementation changes their facts. Do not change accepted scope or add decisions as if the owner approved them.

The coordinator finishes the preparation docs before dispatch and will not edit these paths concurrently. Do not start agents or another chat. If a concurrent writer appears, coordinate ownership rather than overwriting its changes.

Do not commit, push, tag or open a PR; none is authorized. Work in the current checkout. Do not access the personal vault or other chats/transcripts; this brief and repository documents are the context.

## Suggested order

1. Confirm local prerequisites and establish the native test-launch path early. Create the minimal Cargo/Tauri foundation and prove that an automated interaction reaches its real webview. Resolve or report a runner blocker before investing in a large suite.
2. Define the limited Rust contracts, generate TypeScript with ts-rs and document the fake-provider protocol/scripts. Keep JSON representation compatible across the boundary.
3. Implement the real child-process adapter and in-memory engine with commands, ordered entity updates, receipts, interruption/failure and snapshot/subscription behavior. Verify critical lifecycle paths with focused headless integration tests.
4. Wire the existing composites through real screen mappings and Tauri IPC. Keep unsupported product controls honest. There is no real-provider integration in this package.
5. Complete A1 to A6 in the native app. Inspect the affected UI in native WebKit with the required appearance/motion states. Run the combined checks and write the evidence report.

This order is a guide; dependency-driven adjustments are allowed. Avoid speculative storage abstractions, a generic replay framework, an extra network application server or premature provider capabilities.

## Environment findings

Checked by coordination on 2026-11-11:

- Rust/cargo 1.99.1 and stable aarch64-apple-darwin are installed under `/Users/gencberke/.cargo/bin`, but this shell's PATH omits that directory. Use absolute paths or a command-local PATH adjustment; do not edit the user's shell profile just for this task.
- Node v26.9.0 and pnpm 12.18.0 are available. Xcode is selected at `/Applications/Xcode.app/Contents/Developer`; clang resolves.
- Tauri's current docs recommend WebdriverIO's embedded WebDriver route, including macOS. See `testing.md` for links. This has been researched, not run here; compatibility and native launch are your first runtime check.
- No commits exist. No other active Codex writer in this checkout was observed in the pre-dispatch app inventory; preserve any external changes regardless.

## Acceptance and delivery

The spec's matrix is the source of truth. Do not substitute browser-mode mocked IPC, internal state injection or screenshots of fixtures for actual-app acceptance. Compile the automation endpoint/permissions only into the acceptance configuration; ordinary application builds must not expose them.

Provide a focused native acceptance command and one aggregate command from the repo root covering formatting, lint, meaningful tests, generated-contract consistency, typechecks/build and required native acceptance. Record commands and prerequisites in `AGENTS.md` and `testing.md` when they actually work. Failed/unavailable native checks must not become a green aggregate result.

Stop after delivering this package. Update the track/status handoff and this brief to reflect the actual result. Report in Turkish, with code/docs in English:

- What works end to end and the files changed, with a reviewable manifest/diff baseline because the repo is uncommitted.
- Commands run and their outcomes; an A1–A6 result table linking runtime evidence; separate native automated, manual and fixture checks.
- Why any narrow code test was necessary, and any required behavior left unverified.
- Known issues, new owner decisions if any, and precise reproduction steps for coordination/review.

Do not mark the spec/roadmap step implemented/done if required acceptance is incomplete. Mark the result ready for coordination review only when the evidence supports it; do not begin the real-provider step or broaden into all of U2.


## Implementation delivery — 2026-11-11

The approved package is implemented. Coordination review is pending; no later
package has started and no commit/push/PR was made. No owner decision blocks this
result. The spec is implemented; roadmap step 3 stays in review.

The connected path is React composites → generated Rust contracts → Tauri IPC →
in-memory Tokio engine → a separately spawned fake provider. First-message
submission creates app-owned Session/Turn/Item ids, streams one stable assistant
Item and settles on provider terminal evidence or a transport failure. Stop
publishes Stopping while waiting. Receipts deduplicate commands in this engine
lifetime. Snapshot/subscription registration is atomic; the renderer buffers
pre-snapshot events and resyncs on a gap. The host replaces the previous renderer
forwarder on reconnect. Explicit Quit waits for child termination/reaping.
Unsupported controls are omitted; after the first message the composer is read
only. The screen clearly labels the fake provider and in-memory history.

### Change set and review baseline

- Baseline: 207 original files, SHA-256 manifest and full before copies captured before edits at `/tmp/sphyrna-baseline-20261111T223138`.
- Review snapshot: `artifacts/review/walking-skeleton/changes.json`, `changes.patch`, `baseline/`, and `after/`. All are ignored, so the initial uncommitted repo remains reviewable without relying on an empty `git diff`.
- Main additions: root Cargo/pnpm workspace/check setup; `crates/sphyrna-contracts/`, `crates/sphyrna-provider/`, `crates/sphyrna-engine/`; `apps/desktop/src-tauri/`; generated types and `src/screens/`; `tests/native/` and named scripts.
- Existing changes are bounded to the app entry, necessary composite/view props, Stop motion behavior, build dependencies and the permitted docs. The app-local pnpm lock moves to the root workspace lock. No reference checkout or personal vault was touched.
- Recreate the review manifest after document edits with `node scripts/change-manifest.mjs /tmp/sphyrna-baseline-20261111T223138` (or pass the copied `baseline/` path).

### Verification record

Final aggregate: `pnpm check` passed. Evidence: `artifacts/check/2026-11-11T19-59-04.838Z/results.json` and the per-step logs there. It includes Rust format/clippy, normal host compilation without acceptance, UI format/ESLint, generated-contract freshness, three engine integration scenarios, one wire serialization test, UI typecheck/production build and native A1–A6.

Focused native command: `pnpm test:native` passed through that aggregate. Evidence root: `artifacts/native/2026-11-11T19-59-38.539Z/`. `build.json` records the tested binary hash/config and native capabilities; `build.log` and `webdriver.log` record execution. The exact final host/fake child binaries are also retained under `tested-build/` with SHA-256 hashes. The initial tooling smoke (`node scripts/native-smoke.mjs`, after the minimal acceptance build) passed separately under `artifacts/native-smoke/`; it only proves control of the real WKWebView.

| Scenario | Result | Runtime evidence under `artifacts/native/2026-11-11T19-59-38.539Z/` |
| --- | --- | --- |
| A1 first message/partial stream/completion | passed | `A1/result.json`, `A1/partial.png`, `A1/completed.png`, `A1/peer/peer.jsonl` |
| A2 gated Stop | passed | `A2/result.json`, `A2/stopping.png`, `A2/interrupted.png`, `A2/peer/peer.jsonl` |
| A3 reported failure | passed | `A3/result.json`, `A3/failed.png`, `A3/peer/peer.jsonl` |
| A4 unexpected process exit | passed | `A4/result.json`, `A4/failed.png`, `A4/peer/peer.jsonl` (exit 23, process gone) |
| A5 renderer-only reload | passed | `A5/result.json`, `A5/renderer-reconnected.png`, `A5/completed.png` (same ids/PID, one provider start) |
| A6 explicit Quit/relaunch | passed | `A6/result.json`, `A6/relaunch-empty.png`, `A6/peer/peer.jsonl` (child reaped, empty history) |

All six scenarios were automated against the actual macOS Tauri binary, bundled
frontend and WKWebView (reported WebKit 605.1.15), with real IPC and the same engine
and child adapter as the headless tests. None was skipped or replaced with a
browser/IPC mock. The last run reports one provider start per scenario and leaves
no owned provider process. Manual user interaction is not claimed as acceptance.

Visual evidence is separate: the automated A2 run captures light/dark ×
full/reduced motion, verifies Message focus and the working indicator's actual
animation style, and verifies Stopping respects reduced motion. The implementer
inspected those native screenshots and the Stopping view. The native gallery
loaded the timeline fixtures in light/dark (`A6/fixtures-light.png`,
`A6/fixtures-dark.png`), including the new Stopping bar state; those were visually
inspected as well. The gallery still builds independently. This does not close
broad U1 hover/focus debt or all U2 rendering/polish.

The three headless scenarios are justified by controls unavailable in ordinary
UI: duplicate delivery plus buffered snapshot handoff; Stop/completion ordering
plus late output; and transport fault normalization (spawn, malformed JSON, idle
and interrupt timeout). The one narrow contract test protects camelCase/tag and
JavaScript-exact integer serialization. No component-unit suite or source-text
assertion was added.

### Limits and reproduction

No required A1–A6 criterion remains unverified on this host. Real providers,
SQLite/restart recovery, second messages, concurrent Sessions, Requests, Git and
broader U2 polish remain out of scope. The native test runner currently requires
an interactive macOS desktop and free port 4445; other OS runners are unverified.
Window-close/background behavior and full native appearance/material handling
were not accepted by this package. The app uses a transparent placeholder icon
and no distributable bundle; run through the provided commands.

From the repo root: `pnpm install`, then `pnpm check` for all required evidence or
`pnpm test:native` for only the actual-app scenarios. `pnpm dev` runs the ordinary
native development app without the automation feature. Enter a first message;
the fake peer visibly streams and completes. Use Quit Sphyrna to discard history.
The gated scenarios are test setup only, documented in
`crates/sphyrna-provider/README.md`; they cannot inject domain state.
