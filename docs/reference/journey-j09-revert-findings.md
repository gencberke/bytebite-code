# J09 — Exact Revert feasibility findings

Breadth ready for a **mock only**; C3's owner cost/feasibility gate remains open.
Research date: 2026-11-14. **Read** means inspected, **observed** means run during
this investigation, **inferred** means a conclusion or recommendation. No files
were restored, provider called or implementation authorized by this dossier.

Sources: Sphyrna `0b2c1e79371260b101d9bf5bf71d806b987c17e9`;
T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`;
Orca `668089d638c0b72ddf43384696438f61b3b72193`. Both reference checkouts
matched their pins; reference paths are relative to the checkout.

The cited T3 `feature-lifecycles.md` declares **target V2 behavior**, not a claim
that every described path is implemented. Its design is read evidence for breadth;
real packages require implementation/provider traces in depth. Where code and
that document differ, the concrete implementation is recorded separately.

## Rows and scope

- **Read:** C3 in [inventory](t3code-inventory.md) and J09 in
  [the plan](../plans/mock-first-app.md) make exact restoration to before a
  selected Turn conditional on the owner accepting its cost and feasibility.
  It must coordinate workspace, provider conversation and Sphyrna history, back
  up affected current files first, and leave files/conversation unchanged on
  backup failure. Agent-assisted undo is an ordinary Turn, not exact Revert.
- **Read:** C1's Git baseline/checkpoint and P1's provider rollback are
  prerequisites; unsupported provider rollback must be surfaced. This research
  does not authorize a real implementation or freeze C3 as required M1.

## Breadth: states, transitions and presentation

- **Read:** T3 `docs/internals/overview.md` says a provider unable to rewind
  must be rejected before changing the filesystem.
  `docs/orchestration-v2/feature-lifecycles.md` outlines restoring workspace,
  provider rewind, history reconciliation and stale later checkpoints, but is
  not a proof of atomic recovery across those systems.
- **Read:** Sphyrna `apps/desktop/src/components/changes-panel/changes-panel.tsx`
  offers a Revert action for a revertible selected Turn, and
  `revert-dialog.tsx` confirms return to before that Turn. The current fixture
  copy says later changes are discarded; it does not explain backups or recovery
  and is not an approved detailed semantics. Orca's
  `src/renderer/src/components/native-chat/tools/diffs/NativeChatTurnDiffRollup.tsx`
  is a diff presentation reference, not evidence of exact coordinated rewind.
- **Inferred:** Mock happy path: inspect selected target and affected files/
  conversation, confirm; show backing up then restoring, display the restored
  history and workspace state, and permit subsequent work. Cancellation before
  confirmation leaves the mock world unchanged. Use one shared mock world so
  timeline and Changes reflect the same restored point.

## Provider constraints

- **Read:** T3 overview's capability rule above prohibits pretending a provider
  rollback exists. [Session continuation](../specs/session-continuation.md)
  records Codex's schema exposes `thread/revert`; exposure is not proof that
  exact cross-system recovery is implemented in Sphyrna.
- **Inferred:** Claude exact conversation rollback remains unverified pending the
  separate protocol findings. Unsupported or indeterminate rollback cannot
  satisfy exact Revert merely by starting a fresh conversation with a summary.

## Sphyrna today

- **Read:** [the plan](../plans/mock-first-app.md) records no checkpoint/Git
  implementation; `crates/sphyrna-provider/src/lib.rs` has no rollback action.
  The Revert control/dialog are fixture-only; exact effects and backups lack a
  spec. [Engine reuse findings](engine-reuse-findings.md) records the prior
  synthetic Git cost probe and its limitations.

## Proposed source read model and actions

- **Inferred:** Read target Turn and baseline, affected paths/change kinds,
  provider rollback support, current workspace conflict/risk, backup status,
  staged progress, result and actionable recovery record. Actions: preview,
  cancel, confirm, inspect backup/recovery, and retry only when the operation's
  durable phase and safe retry are known. Gate the mock action on capability
  profile; do not present the mock as real support.

## Open choices and recommendation

- **Inferred:** Recommend retaining the C3 gate: first compare end-to-end
  recovery cost and provider support against deferral, including backups,
  binary/large files, ignored/untracked files, concurrent modifications,
  interrupted rollback, retention and storage. Alternative defer C3 from M1;
  that is reversible when a supported design and owner approval exist.
- **Inferred:** Recommend a preview that names affected paths and backup
  destination/retention before confirmation, followed by explicit partial
  failure recovery. Exact backup policy, failure semantics and copy are open;
  current dialog is insufficient to approve them.

## Depth: failure, recovery and cost

- **Read:** [Engine reuse findings](engine-reuse-findings.md) reports a prior
  disposable synthetic probe: 16,642,560 source-like bytes packed to 6,217,531;
  20 small text checkpoints packed to 6,242,675; five independent 4 MiB binary
  versions brought it to 27,222,354. Median text capture was 39.3 ms in that
  run. The investigation explicitly excludes production budgets, retention,
  filters, backup representation and restore safety.
- **Inferred:** Backup failure before any restore is a no-change outcome; failure
  after one side has changed needs a durable, inspectable recovery state, and
  claiming success or silently retrying could compound inconsistency. The order,
  atomicity and repair strategy cannot be concluded from T3's happy-path outline.
  Verify provider rollback, native effect and interruption at each phase before
  choosing to implement. No such cross-system test ran here.
