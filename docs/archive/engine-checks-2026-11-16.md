# Engine check selection and boundaries

Historical implementation and check record, preserved on 2026-11-16. It grants
no new implementation, commit, merge or provider authority. Current commands
and boundaries are owned by [testing](../testing.md) and
[architecture](../architecture.md); task state remains in Linear.

Original assignment status: active

Authorized 2026-11-16 under GEN-64 and GEN-61. Completion owner: GPT-6, Codex,
thread `01a1e154-0f86-7801-b27b-21e58963c747`. Current ownership/handoff is in
Linear, not this plan. The original tooling worktree was based on GEN-60 integration
`637e833`. Its changes were subsequently applied to main at `1057c7b`, preserving
GEN-19 modes as uncommitted working changes.

## Outcome and scope

Reject forbidden Rust normal/build dependency paths automatically, and run one
engine suite or test with existing binary identity, fixture isolation and
cleanup. Preserve the unselected engine/doc-test route. Add the existing app
suite and focused tooling checks to the aggregate; document manual change-to-check
selection, including an explicit choice for unknown impact. No provider/product,
UI, schema, concurrency or native-runner change. The unselected run exposed
canonical wire fixtures missing existing provider metadata; only their expected
acknowledgement/resolved-model fields are aligned with the committed contracts.

The implementer subagent owns the boundary checker/tests in its own worktree;
completion owner owns combined script/package/docs integration and checks.
No new external dependency. The GEN-60 commits are on main; tooling remains
uncommitted pending a separately authorized checkpoint.

## Acceptance and verification

- Actual Cargo metadata passes; a temporary forbidden adapter/engine dependency
  is rejected and removed. Focused tests include transitive, alias/target/optional,
  normal/build and permitted dev edges.
- Actual named suite, suite+test and name-only test execute only selected tests.
  Unknown/ambiguous/empty cases fail, retaining cleanup after staging.
- One unselected engine run verifies the existing route because runner routing
  changed. It is not a reason to run the full native aggregate.
- Existing app suite, tooling behavior, syntax, focused ESLint/Prettier, docs and
  whitespace checks. Preserve failures and source/build identities in artifacts.

## Decisions

`test:app` belongs in `pnpm check`: controller/history/source ordering needs its
existing regression coverage alongside Rust/native checks. A test selector can
compile/list multiple targets for discovery; only a unique exact test executes.
Suite selection narrows compilation too. Selectors never silently pass zero
work. Diagnostics features are enabled only for engine-related selected packages.

## Implementation review

- **State:** not reviewed
- **Last review:** none; completion-owner self-checks do not claim independence.
- **Open findings:** not assessed.

## Observed checks — 2026-11-16

Original check base: `637e833`. Tooling remains an uncommitted diff. Final
assembled main identity after GEN-19 preservation is in
`artifacts/gen60-main/final-source.json`; the earlier tooling identity remains
`artifacts/gen61/final-source.json`.

| Evidence | Observed result |
| --- | --- |
| `artifacts/gen64/combined-boundaries.log`, `forbidden.log` | Real metadata passes; an actual temporary normal adapter-to-engine dependency is rejected and removed. |
| `artifacts/gen61/tooling-final.log` | Six focused tests pass, including transitive/optional/renamed/target/build edges, dev exemption, CLI ambiguity and exact-name priority. |
| `artifacts/engine/2026-11-15T23-29-11.817Z` | Settings suite: 3/3. |
| `artifacts/engine/2026-11-15T23-44-35.014Z` | Suite plus exact FIFO test: 1/1, with requested/resolved selection, binary hashes and cleanup. |
| `artifacts/engine/2026-11-15T23-30-23.002Z` | Test-name-only: 1/1. |
| `artifacts/gen61/unknown-test.log`, `remaining-selector-results.json` | Unknown test/suite and empty suite fail; staged failures retain evidence and verified cleanup. Ambiguous selectors are exercised in focused tests. |
| `artifacts/gen61/wire-fixtures-green.log` | Three canonical-wire tests pass after test-only expectation correction. |
| `artifacts/gen61/app-tests.log` | Existing app suite: 288/288. |

Focused ESLint/Prettier, script syntax, docs and whitespace checks pass. The
unselected command builds/runs its ordinary targets, but fails the real
shutdown/reopen ownership assertion in queue_questions (15/16), recorded in
[GEN-90](https://linear.app/gencberke/issue/GEN-90) and
`artifacts/gen61/default-engine-rebuilt.log`. Cause is unknown. The exact test
passes alone; three controlled baseline queue-suite runs pass. No blanket
serialization, retry or sleep was added. A fully green default command and full
aggregate are unverified; this failure is preserved as a handoff limitation.

Earlier failures remain: stale wire expectations, an unconditional diagnostics
feature on a selected non-engine package (fixed), and cached compile-time paths
after moving the worktree (invalidated and rebuilt). Original logs retain the
old worktree path; the evidence directory was moved with the checkout.

Final assembled-source follow-up: 289 app tests, six tooling tests, three wire
fixture tests, the boundary check and focused lint/format/contracts pass. Mode
serialization fixtures also needed existing GEN-19 fields (workModeCatalog,
nextWorkModes, workModes and planCount); no contract implementation changed.
Actual suite/test selector and staging evidence remains under artifacts/engine.

Lasting commands and selection policy are in [testing](../testing.md), with
structure in [architecture](../architecture.md). Evidence was transferred to
main. Linear owns checkpoint and remaining default-run verification; GEN-90
remains open. No fully green default/aggregate result is claimed.

## Later combined checkpoint verification — 2026-11-16

The owner subsequently authorized committing GEN-19 modes with GEN-60/64/61.
The unchanged assembled source now passes the full unselected engine command:
230 tests and doc tests, with staged binary identity and cleanup retained.
Both scripted native provider-mode journeys pass on a freshly built main binary.
Lint, UI rules, tooling, contracts, normal host and dependency boundaries pass;
the [combined checkpoint record](../journeys.md#combined-gen-19-gen-60-gen-64-and-gen-61-checkpoint)
owns the exact evidence and limits. GEN-90's earlier failure did not reproduce
and remains open; this supplement does not erase the failed run above or claim
a full aggregate. The checkpoint supersedes this record's pending-commit state.
