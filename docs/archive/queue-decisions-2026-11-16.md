# Queue decision pilot record

Historical assignment and verification context, preserved on 2026-11-16 after
implementation and selected checks. It grants no new implementation, commit,
merge or live-provider authority. Current structure is in
[architecture](../architecture.md#queue-decision-boundary), observed checks in
[the journey record](../journeys.md#gen-60-queue-decision-boundary), and pending
main integration in [GEN-60](https://linear.app/gencberke/issue/GEN-60).

Original assignment status: active

Owner-authorized GEN-60 work on 2026-11-16. Completion owner: GPT-6, Codex,
thread `01a1e154-0f86-7801-b27b-21e58963c747`. The worktree and current handoff
are recorded in [GEN-60](https://linear.app/gencberke/issue/GEN-60).

## Goal and scope

Preserve existing durable queue behavior while giving queue rules only the
values they need. Cover enqueue, remove, pause, resume and preparing the
queued head for a Turn. Keep admission revalidation, runtime/version/workspace
checks, SQL, receipts, publication and effect execution in the engine.
No schema, wire, capacity, concurrency, UI or new queue features.

## Boundary and ownership

A small `sphyrna-queue` crate depends only on contracts. Its own code uses
`no_std` with `alloc`; the contracts dependency still uses std. This limits
the decision code, not the entire dependency graph. A child module inside the
engine would still see its parent's private state and I/O dependencies.
The crate accepts borrowed queue/Turn/catalog values and caller-supplied IDs
and timestamps, returning owned queue proposals, a Result admission outcome
and a Kick intention. It cannot receive the engine, database or provider.

The completion owner writes `crates/sphyrna-queue/`, engine queue orchestration
and dispatch call sites, affected engine tests, Cargo metadata and owning docs.
A reproduced diagnostic SQLite lock race also requires a bounded busy timeout
in `tests/native/history-store-inspection.mjs`; it changes no product behavior.
The T3 research subagent is read-only. Other sessions own main and Claude
acceptance; this worktree starts from `a4c9c43` with an independent target and
dependency install. Native runs use a separate embedded-driver port.

## Acceptance and checks

- Deliberate SQL/provider/engine/std access attempts in the decision crate fail
  compilation, then are removed. Normal crate checks pass.
- Reuse real-store/process queue, provider-registry, follow-up admission,
  shutdown and receipt/rollback cases. Add only a missing queue-specific
  transaction check if existing coverage cannot establish rollback before Kick.
- Reuse native `queue` and `queue-recovery` against this assembled build and
  the external scripted Codex peer; no live-model calls.
- Run affected Rust format/lint/compile checks, contracts freshness, docs and
  whitespace checks. No visual change is intended.
- Record source/build identities, results and limits in the journey record.
  Architecture records whether the pilot is worth repeating for a next family.

## Reference and decisions

Pinned T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` has a
plan/commit/effect seam and small input-only deciders, but its general
Orchestrator reads services and its implementation uses a durable outbox.
Only the separation informs this independently written pilot. Preserve
Sphyrna's all-failure pause, explicit Resume, cleanup fence and answer
uncertainty; do not adopt T3's event log/outbox or queue exceptions.
Research details belong to the J04 findings. No product decision is needed.

## Implementation review

- **State:** not reviewed
- **Last review:** none; completion-owner self-checks are separate.
- **Open findings:** not assessed.

The assigned worktree implementation, 40 focused engine checks, four negative
compiler probes, native queue and native recovery are verified. The completion
owner self-checked the final source; no independent review was requested.
The journey record preserves native harness failures/corrections and GEN-89's
shared visibility-setup follow-up. No commit or main integration was performed;
the uncommitted worktree is retained for the owner's checkpoint decision.


## Independent strict review — 2026-11-16

This later review supplements the original not-reviewed delivery above; it
changes no implementation or historical evidence.

- **State:** no blocking findings
- **Last review:** GPT-6.1 Sol, Codex strict-reviewer subagent
  `/root/gen60_strict_review`, parent thread
  `01a1e154-0f86-7801-b27b-21e58963c747`; 2026-11-16. Scope: all 16 files in
  the handoff manifest, base `a4c9c43` plus dirty patch SHA-256
  `57edf2212eb31aaac331c6900190f97e02cb60ce0b6fa3fa4b90ec20c90b53b2`.
- **Open findings:** none. Accept recommendation for that snapshot; main
  integration and owner acceptance remain separate.

The reviewer independently verified file/binary identities, traced the changed
rules and their ordering/lifecycle boundaries, and inspected existing engine and
native evidence. It ran hash comparisons and whitespace checks, without rerunning
suites. [Recorded report](../../artifacts/gen60-review/strict-review.md).
Only review metadata was added after the inspected snapshot.

## Integration follow-up — 2026-11-16

This supplement preserves the original review identity above. The owner later
authorized local commits/main integration; `637e833` reconciles committed main
`3cbb8db` and the selected-provider catalog guard. The
[journey supplement](../journeys.md#committed-main-reconciliation-and-acceptance-limit--2026-11-16)
records 42 focused checks, native passes and their source/build identity.

- **State:** review required for final assembled integration; unconditional
  acceptance is limited by the open shutdown/reopen risk.
- **Last follow-up:** GPT-6.1 Sol, Codex strict-reviewer subagent
  `/root/gen60_strict_review`, same parent thread; source `637e833`, 2026-11-16.
- **Open risk:** [GEN-90](https://linear.app/gencberke/issue/GEN-90), one real
  ownership-lock failure during the unselected engine run. The reviewer found
  no confirmed introduced regression, but the retaining owner and cause are
  unknown. An exact-test pass and three baseline-suite passes do not clear it.

Current writer coordination and pending main integration remain in Linear.

## Assembled bridge review — 2026-11-16

The [assembled journey supplement](../journeys.md#assembled-mode-integration--2026-11-16)
records the later main fast-forward, preserved GEN-19 working changes and
captured-mode bridge. GPT-6.1 Sol, Codex strict-reviewer, same subagent and parent
thread, inspected the bridge and final native-test corrections on `1057c7b`
plus the preserved mode snapshot: **no new concrete blocker**. Fresh 42 focused
and 12 continuation passes, native FIFO trace and source/binary identities were
inspected; suites were not rerun. Recovery completed afterward under the
completion owner. GEN-90 remains an open acceptance risk, not an introduced
regression finding. Final artifacts name the reviewed file hashes. New code
changes require review again; original reviews and their limits above remain.

## Combined checkpoint verification — 2026-11-16

The owner authorized the joint mode/queue/tooling checkpoint. Source hashes are
unchanged from the assembled bridge review; both native provider-mode flows and
the full unselected engine command now pass on main. The
[combined record](../journeys.md#combined-gen-19-gen-60-gen-64-and-gen-61-checkpoint)
preserves exact checks and build identity. GEN-90 did not reproduce and remains
open. No product fix, new mode design or new live-provider claim was introduced.
