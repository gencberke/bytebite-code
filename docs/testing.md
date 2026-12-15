# Testing

Read this policy when choosing checks or evaluating evidence for a change. Owner
policy D-20 prioritizes a small set of acceptance tests against the running app;
test counts and coverage percentages are not goals. For setup, commands, case
requirements and historical evidence, use the [native testing guide](testing-native.md).

## Select checks by change impact

D-36: identify changed behavior, shared dependencies and concrete failure risks,
then select the smallest checks that prove them and all agreed acceptance criteria.
Name the selected checks in the issue's evidence comment, or in the plan for
planned work; add the reason only where the selection is not obvious. Expand the selection
when implementation reveals broader impact. No feature, package, merge or handoff
automatically requires a full suite; do not weaken acceptance to reduce a run.

| Change | Relevant evidence |
| --- | --- |
| Documentation | Navigation, whitespace and semantic consistency; check tooling if changed. No app run. |
| Appearance | `pnpm check:ui`; affected fixture/app states in light, dark and the color themes, and parity comparison; native interaction when layout, focus or hit targets affect behavior. |
| UI and engine user flow | The affected flow on the assembled native app and adjacent behavior sharing its path. |
| Persistence, protocol, cancellation, concurrency or recovery | Real-store/process integration for affected invariants and failures, plus native flows for user-visible effects. |
| Workspace Changes and Git reads | The `bytebite-code-checkpoint` tests, the app-level Changes source test and the `workspace-changes` native case; commands are under [current Changes](testing-native.md#current-workspace-changes). |
| Broad shared infrastructure, migration, uncertain impact or release | Broader regression justified by dependencies; use the aggregate when a smaller selection cannot establish confidence. |

Select relevant format, lint, compile, contract and type checks as quality gates;
they supplement behavior evidence. Explain why `pnpm check` is needed when selected:
it includes engine and native checks, so do not immediately rerun those unchanged
suites. Repeat or broaden only for changed inputs, a failure or a concrete unresolved
risk. Existing acceptance scenarios are obligations and regression assets, not a
requirement to rerun every historical case after each change.

## Quality assurance

QA investigates how a user can lose work, control, time or subscription
allowance. Challenge the acceptance criteria. Look for a realistic way the
checks could pass while the user still loses work or control. Start with the
affected spec, a normal path and the highest-risk failure.
Force the ordering with scripted peers, delayed
receipts, denied operations, cancellation, restart or concurrent Sessions.
Check persisted state and externally visible effects, including after Retry.
For [critical changes](working-agreement.md#roles-and-delegation) an
independent evaluator checks the assembled result. Keep findings read-only
unless repairs are separately in scope.

For performance, use the [measurement rules](#measuring-performance).
When improvement is the goal and a target is missed, isolate the cost,
try a bounded change and measure again while a credible experiment fits
the budget. Discard regressions and report unresolved causes.
Compare first open, warm repeat, steady updates and memory after closing
where applicable. Record release build identity, workload, baseline, target
and spread. A cheaper render that drops content or moves the reader fails.

### Subscription usage

Apply when an action can launch, wake or feed a provider, and in whole-app
audits. Start with scripted providers and synthetic messages. Never spend
live quota to find a runaway loop. Existing live-run permissions and limits
still apply to any separate confirmation.

1. **Predict the work.** For one user action list each expected model
   request, its origin, intended input and stop condition. Separate ordinary
   prompts from [titles](specs/projects-and-sessions.md#session-titles),
   [compaction](specs/idle-compaction.md), child work, background follow-ups
   and [automatic continuation](specs/session-continuation.md#restart-continuation).
   Distinguish setup, status reads and local tool calls from model prompts.
2. **Count actual attempts.** Correlate the originating action, Session,
   Turn, task and provider sends across retries and restarts. Compare input
   sizes and reported token deltas where available. Include canceled,
   rejected and uncertain attempts. A single visible result can hide
   repeated model work. Never infer a bill or quota debit from call count,
   process starts or estimated token cost. Keep payloads and credentials
   out of the report.
3. **Try to amplify it.** Race Stop with Queue and Resume, repeat a reset
   event, lose a delivery acknowledgement, restart between send and receipt,
   and let two Sessions reply to each other. Test sequential child launches
   as well as parallel fan-out. A concurrency cap cannot bound a chain.
   Check duplicated history, tool output and needless retries even if the
   chain ends. Passive navigation should create no inference work.
4. **Prove it stops.** Set a finite attempt and time budget in the test
   harness before starting. Observe the next scheduled wake or advance the
   test clock. Require no unexplained sends after settlement, cancellation
   or the documented retry limit. On unexpected repetition stop the probe,
   preserve counts and identify the trigger. Never retry a guard kill.
   If the intended bound is undefined, report the risk for a decision
   instead of inventing a product limit.

Report the smallest reproduction and consequence, expected versus observed
results, source and gaps. Label a suspected risk, reproduced failure,
confirmed cause and verified fix separately. Mark missing evidence
unverified. Unexplained repeat work or lost user input leaves the affected
acceptance open. Record it on the [existing issue](workflows/tracking.md).

## Focused engine commands

`pnpm test:engine` keeps the full engine/contracts/provider run and doc tests.
It also covers the input-only queue crate and the checkpoint crate, whose real-Git
tests guard what a workspace Changes read may execute. The measurement targets
(`bytebite-code-engine::measurement`, `bytebite-code-engine::measurement_store`,
`bytebite-code-codex::measurement`) compile apart with the `measure` features, so every
other suite keeps the production feature set. Select a smaller executed scope with:

```sh
pnpm test:engine --suite bytebite-code-engine::queue_questions
pnpm test:engine --suite bytebite-code-engine::queue_questions --test fifo_captures_selection_and_runs_in_background_after_cleanup
pnpm test:engine --test fake_question_capability_is_only_advertised_by_question_scenarios
```

A suite is a Cargo test target, qualified with `package::target` when ambiguous;
a package name selects its library tests. Test names match exactly; when no exact name exists, an
unambiguous module suffix is accepted. Unknown, ambiguous and zero-test selections
fail. `--test` alone may compile/list several targets to locate the test, but
executes only one exact test. `--suite` also narrows compilation. A selected
run does not run unrelated doc tests. `--help` lists the syntax.

Selected runs retain the ordinary peer build, staged binary SHA-256 identity,
isolated temporary directory, fixtures and cleanup. `artifacts/engine/<run>/`
contains requested/resolved selection, results and staging cleanup, including
failed test discovery after staging.

`pnpm check:rust-boundaries` checks Cargo's declared normal and build
workspace dependency paths; dev dependencies are exempt. It includes optional,
renamed and target-specific declarations on every host, rejects engine/queue
paths to adapters/Tauri/the desktop host and adapter paths to engine/queue,
and fails on invalid metadata. External packages' internal dependency graphs
are not traversed. `pnpm test:tooling` exercises this boundary and selector
behavior. Both run in `pnpm check`.

`pnpm check` also runs `pnpm test:app`: controller/history/source ordering has
independent regression coverage that Rust checks and selected native flows do
not replace. This adds the existing app tests, without adding a live-model run.
It runs the UI typecheck as its own step, so a type error is reported without the
native build, and `pnpm --dir apps/desktop test`, the rendered-component tests
such as the question card's keyboard handling.

Every Node test command loads `tests/runaway-guard.mjs` (GEN-266). Its watch
runs on a worker thread, so it still acts while a synchronous loop blocks the
test: it kills a test process whose resident memory passes 1.5 GB, and a test
file's process after 180 s, and prints that the code under test has a loop or
leak. The V8 heap caps alone do not stop this (a runaway reached 2.2 GB of
resident memory under a 1 GiB heap and outlived its 30 s test timeout).
`BYTEBITE_CODE_TEST_RSS_LIMIT_MB` and `BYTEBITE_CODE_TEST_FILE_LIMIT_S` change the limits; 0
turns one off. Run a single component file with
`pnpm --dir apps/desktop test:file tests/<name>.test.tsx`, adding
`--test-name-pattern=<name>` for one test, so the guard is loaded.

App tests drive the real sources and controller. Where a test needs the engine
to answer in a chosen order, hold a reply or fail, it scripts the connection with
`tests/app/scripted-engine-connection.ts` (connect, dispatch and history reads)
or `tests/app/scripted-history-reader.ts` (paged history and text ranges). The
mock world is gone (D-56, GEN-173). In native runs, A2 and A5 run on the
test-support fake provider, and the runner prints them as test-adapter evidence,
separate from the real-adapter suites.

The UI typecheck also covers the component tests, the Cosmos fixtures and
`tests/app`, whose `.mjs` files are checked against the generated contracts
without strict null checks. Give a hand-built wire value its contract type
with JSDoc; a deliberately partial one goes through `partialWire` from
`tests/app/wire-fixture.ts`, which still checks every field it gives.

## Change-to-check selection

Choose the row's affected behavior and its dependents, using the relevant
scenario names in the [native guide](testing-native.md). This is a manual
impact table, not an automatic claim that paths determine all risks.

| Changed area | Selected checks and dependent behavior |
| --- | --- |
| Contracts or generated TS | `pnpm contracts:check`, affected Rust and app tests, desktop typecheck; affected wire/provider/native flow. Serialization and migration changes also use real-store migration/rollback checks. |
| Engine queue/admission/lifecycle | `pnpm test:engine --suite bytebite-code-engine::<affected target>`, including queue/Stop/answer/retry/rollback and registry dependencies where affected; native queue/recovery or the changed journey. |
| Store/index/history projection | Selected engine history/migration/recovery tests plus affected native paging/restart/Retry; do not use compile alone. |
| Adapter or runtime | Selected adapter/runtime suite, affected engine admission/registry/order tests and deterministic native provider flow. Installed-provider evidence only when required by compatibility risk, with the models [D-63](decisions.md#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission) allows or the owner's word for others. |
| UI source/controller/history | Affected `node --test tests/app/<file>.test.mjs` (on the scripted connection or history reader where ordering matters), desktop typecheck, selected assembled native flow; visible changes also use UI parity and `pnpm check:ui`. |
| Native test setup/diagnostics | Syntax/lint/format and the affected native case; a diagnostic assertion never substitutes for its visible outcome. |
| Dependency manifests/boundaries | `pnpm check:rust-boundaries`, `pnpm test:tooling`, affected compile/contract consumers; use a deliberate forbidden-edge probe for a checker change. |
| Engine runner/selection | `pnpm test:tooling`, actual selected suite/test and invalid/empty selection with cleanup evidence. Check the unselected command once when default routing changes. |
| Documentation | `pnpm docs:check` and whitespace/navigation checks; no product run for prose alone. |
| Unknown area or uncertain dependencies | Ask the change owner to choose an explicit check set and record why. Unknown impact never selects zero checks. |

## Evidence and completion

Actual native-app acceptance is the primary proof of real product flows. The
following boundary applies to the real app. Exercise the real
Tauri app and webview through visible controls, IPC, engine and provider-process
boundary; assert visible outcomes. Keep internal components and boundaries real.
Only the external provider may be scripted for deterministic ordering and failure
control. Do not mock `invoke`, replace the engine with a UI store, inject domain
events, or substitute backend calls for the UI action. Read-only diagnostics may
support, but not replace, visible assertions. Fixture inspection proves appearance,
not integration; headless real-process tests can protect ordering and failures that
UI actions cannot reliably schedule. Static checks do not prove runtime behavior.

The mock world, its browser entry and its native cases are retired (D-56,
removed under GEN-173); their useful cases moved to the real source. Retain narrow test doubles and source ports
where needed. Record historical mock behavior, real behavior, visual
comparison and owner acceptance as separate evidence classes. Fixture inspection
and historical mock comparisons do not establish protocol, persistence or process
correctness; mock acceptance is not a gate for real integration.

Use narrow tests for a named protocol risk, difficult invariant or reproduced
regression, and ensure a regression test fails without its fix. Avoid source-text
assertions, implementation-shaped snapshots, private-call assertions and tests that
merely repeat trivial types, getters or rendering. Do not duplicate the same flow at
every layer or add a broad component-unit suite by default.

One completion owner checks the assembled source/build and runs affected combined
checks whether one session or several delivered the feature. Separate UI and engine
passes cannot close a shared user flow. Reuse applicable observations only with their
build identity and limits. Apply required visual parity and all agreed acceptance
criteria; say in the issue's result which scenarios passed, failed or were not
verified. Investigate and retain failures; a focused pass is not an
aggregate pass. Manual observations, fixture inspection and automated native runs
must be distinguished. Missing required evidence stays open, and historical evidence
does not establish acceptance of a changed build.

Live-provider checks are explicit and bounded. When provider compatibility is at
issue, use the applicable installed-provider gate and record actual file effects,
observed approvals, effective policy, CLI/model, build identity and process cleanup;
model prose alone is insufficient. Missing prerequisites, quota/auth failures or
an approval never elicited remain failed or unverified, not silently skipped or
replaced by scripted evidence. See [live gates](testing-native.md#first-real-provider-gate).

## Measuring performance

Measure only a named resource problem: startup or navigation scaling, stream
IPC/CPU, control latency, cache or buffer retention, or renderer work.
Distinguish encoded bytes, retained content and process memory. Record the
baseline, source, fixture, tools and budget before optimizing; use paired
samples and account for variance. Try removing redundant work before
redesigning concurrency or buffering. An unnecessary optimization may be
rejected; a correctness obligation stays open. A structural change or an old
probe claims no native performance benefit.

When the affected coverage is unknown, say so and choose checks deliberately;
unknown coverage never silently selects zero checks.

Native timings come from the release profile: `pnpm native:build --release
--stage` builds and stages it with an identity record, and `--release` makes
the native runner use it ([release-profile build](testing-native.md#release-profile-build-for-measurements)).
Debug-build timings are not performance evidence.

## Command routes

The Node suites run one test file at a time, including through the domain runner.
This keeps per-file RSS ceilings from adding up across several concurrent workers.

Run from the repository root. `pnpm docs:check` plus whitespace checks covers
the documentation-specific checks; the [pre-commit quick check](working-agreement.md#git) on a documentation-only tree runs just that. Changed checker tooling needs its focused checks.
`pnpm check:ui` checks class names against the [style guide](design/STYLEGUIDE.md#verifying-ui-work)
and belongs to any change of appearance; it reads text and proves nothing about how a
surface looks or behaves.
`pnpm test:native` runs deterministic native scenarios; `pnpm test:engine` runs
real-process and store integration; `pnpm check` aggregates quality, engine and
native checks without live models.

`pnpm check` never stops at the first failure: every step runs, the summary
lists each result, and the command exits nonzero if any step failed. The engine
runner continues past a failing suite, and every native suite runs all of its
cases, in the same way. A live-provider run is the exception: it stops at its
first failing case, because every case spends real provider calls. A case
selection that matches nothing fails. `pnpm check
--quick` leaves out the native app run, which takes minutes, needs a visible
desktop and cannot overlap another native run; a quick pass is not a full pass.
Before a commit it also leaves out the steps your uncommitted paths cannot
affect (`scripts/check-selection.mjs`): a documentation-only change runs the
documentation check alone. Project agent settings add tooling tests for
TOML/JSON and hook coverage. UI-only changes skip engine integration and
Rust-only changes skip component tests. A clean tree, unknown paths or
`--quick --all` run every quick step. Standalone `--all` is invalid. Skipped steps are printed and recorded as
`skipped` in the result; they are not evidence about those steps.
Each run records the commit and the uncommitted-change identity it checked in
`artifacts/check/<run>/results.json`; the latest finished full run is
`artifacts/check/latest.json` and the latest quick run `latest-quick.json`. Read
those files for the current check state instead of trusting a sentence in a
document. `sourceChangedDuringRun` is true when files changed under the run.

Test windows (D-48): the native cases open app windows over the owner's work, and
all but the work-mode suite need them visible. `pnpm check --quick` builds and
runs nothing native, opens no windows, and is the everyday check and the one a
commit needs. While working, run the cases of the flow you changed, a few at
most, with `pnpm test:native --built --case <id>` and its suite flag, and say so
first; the [native guide](testing-native.md#commands-and-prerequisites) names the
cases. For a visible change this includes the short `--ui-parity` capture of the
surface it touches: its app case and, where one exists, its `*-fixtures` case.
Where the surface has no fixture capture, extend the capture or record the gap
([UI parity](workflows/ui-parity.md#process), step 3). The default full native run, a repeated run or the full
`pnpm check` needs the owner's word, or the owner saying they are away; this
holds for every row of the tables above, including the aggregate. Closing an
issue needs its affected cases and the quick check, not a full run.

A step has three outcomes: passed, failed, or needs a person. The last means
the run needs physical input, such as the macOS folder chooser in Projects
or the native attachment picker. The check names the affected cases. It
counts them as unverified and returns success if every automated check passed.

Some daily flows have no automatic check at all. Each such flow is named, with
what a person does, in one list in `scripts/manual-flows.mjs`; every `pnpm check`
run, quick or full, prints it after the summary and records it as `manualFlows`
in `results.json`. A flow leaves that list only when a case in a default run
covers it; a new uncovered flow is added there, not to this page.

Use `pnpm test:codex:native` for scripted Codex
and `pnpm test:codex:live` only for explicit live evidence. The
[command catalog and prerequisites](testing-native.md#commands-and-prerequisites)
lists focused scenarios, physical-input requirements and artifact locations.
