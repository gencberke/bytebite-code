# Testing

Read this policy when choosing checks or evaluating evidence for a change. Owner
policy D-20 prioritizes a small set of acceptance tests against the running app;
test counts and coverage percentages are not goals. For setup, commands, case
requirements and historical evidence, use the [native testing guide](testing-native.md).

## Select checks by change impact

D-36: identify changed behavior, shared dependencies and concrete failure risks,
then select the smallest checks that prove them and all agreed acceptance criteria.
Record the choice and reason in the existing plan or delivery evidence. Expand it
when implementation reveals broader impact. No feature, package, merge or handoff
automatically requires a full suite; do not weaken acceptance to reduce a run.

| Change | Relevant evidence |
| --- | --- |
| Mock journey | Visible actions through the shared UI, deterministic transitions and cross-surface assertions, with reproducible captures; separate from real acceptance. |
| Documentation | Navigation, whitespace and semantic consistency; check tooling if changed. No app run. |
| Appearance | Affected fixture/app states, themes and parity comparison; native interaction when layout, focus or hit targets affect behavior. |
| UI and engine user flow | The affected flow on the assembled native app and adjacent behavior sharing its path. |
| Persistence, protocol, cancellation, concurrency or recovery | Real-store/process integration for affected invariants and failures, plus native flows for user-visible effects. |
| Broad shared infrastructure, migration, uncertain impact or release | Broader regression justified by dependencies; use the aggregate when a smaller selection cannot establish confidence. |

Select relevant format, lint, compile, contract and type checks as quality gates;
they supplement behavior evidence. Explain why `pnpm check` is needed when selected:
it includes engine and native checks, so do not immediately rerun those unchanged
suites. Repeat or broaden only for changed inputs, a failure or a concrete unresolved
risk. Existing acceptance scenarios are obligations and regression assets, not a
requirement to rerun every historical case after each change.

## Evidence and completion

Actual native-app acceptance is the primary proof of real product flows. The
following boundary applies to **real mode**. Exercise the real
Tauri app and webview through visible controls, IPC, engine and provider-process
boundary; assert visible outcomes. Keep internal components and boundaries real.
Only the external provider may be scripted for deterministic ordering and failure
control. Do not mock `invoke`, replace the engine with a UI store, inject domain
events, or substitute backend calls for the UI action. Read-only diagnostics may
support, but not replace, visible assertions. Fixture inspection proves appearance,
not integration; headless real-process tests can protect ordering and failures that
UI actions cannot reliably schedule. Static checks do not prove runtime behavior.

Mock journeys follow the [journey workflow](workflows/journey.md). They use the
same screens/composites and an explicit simulated source in a separate entry.
Their native webview runs still use isolated acceptance stores; the mock page
never invokes the engine or starts a provider. Record mock behavior, real behavior,
visual comparison and owner acceptance as separate evidence classes. Fixture/mock
pairs protect composites; an accepted mock/real pair compares the connected state
without establishing protocol, persistence or process correctness by itself.

Use narrow tests for a named protocol risk, difficult invariant or reproduced
regression, and ensure a regression test fails without its fix. Avoid source-text
assertions, implementation-shaped snapshots, private-call assertions and tests that
merely repeat trivial types, getters or rendering. Do not duplicate the same flow at
every layer or add a broad component-unit suite by default.

One completion owner checks the assembled source/build and runs affected combined
checks whether one session or several delivered the feature. Separate UI and engine
passes cannot close a shared user flow. Reuse applicable observations only with their
build identity and limits. Apply required visual parity and all agreed acceptance
criteria; record each scenario as passed, failed or unverified with command and
evidence location. Investigate and retain failures; a focused pass is not an
aggregate pass. Manual observations, fixture inspection and automated native runs
must be distinguished. Missing required evidence stays open, and historical evidence
does not establish acceptance of a changed build.

Live-provider checks are explicit and bounded. When provider compatibility is at
issue, use the applicable installed-provider gate and record actual file effects,
observed approvals, effective policy, CLI/model, build identity and process cleanup;
model prose alone is insufficient. Missing prerequisites, quota/auth failures or
an approval never elicited remain failed or unverified, not silently skipped or
replaced by scripted evidence. See [live gates](testing-native.md#first-real-provider-gate).

## Command routes

Run from the repository root. `pnpm docs:check` plus whitespace checks covers
ordinary documentation changes; changed checker tooling needs its focused checks.
`pnpm test:native` runs deterministic native scenarios; `pnpm test:engine` runs
real-process and store integration; `pnpm check` aggregates quality, engine and
native checks without live models. Use `pnpm test:codex:native` for scripted Codex
and `pnpm test:codex:live` only for explicit live evidence. The
[command catalog and prerequisites](testing-native.md#commands-and-prerequisites)
lists focused scenarios, physical-input requirements and artifact locations.
