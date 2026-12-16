# J08 — Git and changes findings

D-43 update, 2026-11-14: the owner selected current uncommitted workspace Changes,
without a per-Turn rollup/scope picker; detailed Git/branch work is later. The
checkpoint-oriented findings below remain historical research, not current scope.
A provider-card Pierre trial is the first assigned slice; the real workspace
query/panel is still unconnected. Preserve staged/unstaged/nonignored untracked
semantics, including staged changes canceled in working-tree bytes; the old mock
checkpoint read model and standalone capture writes cannot substitute for it.

Breadth ready for the M1 mock; depth is source research, not an agreed checkpoint
spec. Research date: 2026-11-14. **Read** means inspected,
**observed** means run during this investigation, **inferred** means a conclusion
or recommendation. No Git or provider behavior was run for this dossier.

Sources: ByteBite Code `0b2c1e79371260b101d9bf5bf71d806b987c17e9`;
T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`;
Orca `668089d638c0b72ddf43384696438f61b3b72193`. Both reference checkouts
matched their pins; reference paths are relative to the checkout.

The cited T3 `feature-lifecycles.md` declares **target V2 behavior**, not a claim
that every described path is implemented. Its design is read evidence for breadth;
real packages require implementation/provider traces in depth. Where code and
that document differ, the concrete implementation is recorded separately.

## Rows and scope

- **Read:** C1, C2 Turn diff, G1 and O4 in
  [inventory](t3code-inventory.md) and J08 in
  [the plan](../archive/mock-first-m1-run.md) require initial and post-Turn checkpoints
  where Git is available, per-Turn and aggregate workspace diffs, explicit
  capture failure and continued Session use without Git. Initialize Git starts
  tracking from that point; it does not reconstruct pre-Git checkpoints.
  C2's line comments are M3, outside this journey ([roadmap](../roadmap.md)).

## Breadth: states, transitions and presentation

- **Read:** T3 `docs/orchestration-v2/feature-lifecycles.md` describes a
  pre-Turn baseline and post-provider-terminal stream flush, checkpoint capture
  and diff before settlement. `docs/internals/overview.md` distinguishes
  provider duration from late finalization and describes hidden Git refs, not
  commits on the user's branch. Diff is from checkpoints, not provider reports
  (C2).
- **Read:** Orca
  `src/renderer/src/components/native-chat/tools/diffs/NativeChatTurnDiffRollup.tsx`
  renders file counts, additions/deletions, collapsible file rows and partial
  indication; `NativeChatDiffView.tsx` presents add/delete/context/meta lines.
  ByteBite Code's [surface choices](../design/surfaces.md) and
  `apps/desktop/src/components/changes-panel/` use a right-side Changes panel,
  scope picker, file disclosure, counts, wrapping, and load-large-diff action.
- **Inferred:** Mock flow: run Turns in a Git folder; open the panel, inspect
  aggregate changes, select one Turn and expand a file's hunks; switching scope
  changes files/counts coherently. During capture show finalizing separately from
  provider work, then ready. A non-Git Session can still run; panel explains
  why no checkpoints exist and Initialize Git starts future tracking.
- **Read:** Existing `changes-panel.fixture.tsx` samples ready with files,
  empty, loading, error and no Git; `changed-file-section.tsx` supports added,
  modified, deleted, renamed and on-demand large diffs. These are fixture
  behaviors, not connected Git evidence.

## Provider constraints

- **Read:** C1/C2 derive workspace state from Git checkpoints, independent of
  provider-reported file edits. **Inferred:** Both Codex and Claude can display
  checkpoint-derived changes when the workspace is eligible; neither provider's
  native file-change messages prove a complete workspace diff. Execution and
  finalization integration with each provider remains unverified.

## ByteBite Code today

- **Read:** [the plan](../archive/mock-first-m1-run.md) says there is no Git/checkpoint
  engine yet. `changes-panel.tsx`, `changes-view.ts` and fixtures provide
  presentation only. [Engine reuse findings](engine-reuse-findings.md) records a
  previous disposable Git experiment and explicitly does not establish production
  size/performance budgets or restore safety.

## Proposed source read model and actions

- **Inferred:** Read Git eligibility and initialization/capture status, scope
  identity and boundary, file path/prior path/change kind/counts, diff availability
  (ready, empty, loading, too large, binary, error), and Turn finalizing/settled
  state with checkpoint result. Actions: select scope, load file diff, retry,
  Initialize Git. A scope should communicate its actual available baseline.
- **Inferred:** Checkpoint attribution needs boundaries and concurrency policy:
  workspace changes between snapshots can include user/other-process edits, so do
  not label every line as an agent-authored change.

## Open choices and recommendation

- **Inferred:** Recommend snapshot-to-snapshot language such as workspace changes,
  with explicit unavailable/partial state instead of treating missing capture as
  an empty diff. Alternative per-provider edit reporting can omit external effects.
- **Inferred:** Recommend Initialize Git create an explicit new baseline and mark
  earlier Turns untracked; exact baseline capture, ignored files, binary/large
  handling, shared workspace concurrency and retention require a spec and owner
  review.

## Depth: failure, recovery and provider semantics

- **Read:** T3 lifecycle docs say interrupted/failed work may still have a
  meaningful checkpoint; otherwise an error/missing summary is stored. The
  overview requires provider duration not to include late checkpoint work.
- **Inferred:** Capture failure must settle visibly as a checkpoint failure rather
  than claim no changes or strand the Turn indefinitely; retry semantics and
  durable evidence require a ByteBite Code spec. Initializing Git may fail or be
  cancelled without retroactively asserting historical checkpoints.
- **Read:** At the pinned T3 commit,
  `apps/server/src/orchestration-v2/CheckpointService.ts` returns a `missing`
  checkpoint for a non-checkpointable workspace or an unsupported operation,
  and `error` when capture fails. `CheckpointCaptureService.ts` records that
  result with the Turn and completes a normally finished Turn; a stopped Turn
  remains stopped. Its replay guard recognizes an already-settled capture, and
  a rollback in the same workspace lane can make a later capture retry obsolete.
  `RunFinalizationService.ts` logs a workspace display-refresh failure after
  durable capture rather than retrying it ahead of the next Turn.
- **Read:** T3 `apps/server/src/vcs/GitVcsDriver.ts` captures with a separate
  `GIT_INDEX_FILE`, Git staging, `write-tree`, `commit-tree` and a hidden ref,
  without advancing the user's branch. Normal untracked files are included by
  `git add -A` subject to ignore rules; sparse/index details and uncommitted
  nested repositories have special handling. `CheckpointDiffQuery.ts` reads
  ready end checkpoints for completed Turns, can compare against the previous
  scope checkpoint even if it was a stopped Turn, and bounds patch bytes with a
  truncation marker. Its authored-path filter excludes paths it classifies as
  Git imports to limit pull/rebase noise; this is T3's attribution policy, not
  an agreed ByteBite Code rule.
- **Inferred:** Test pre-existing tracked and untracked changes, ignored files,
  binary/oversized patches, external concurrent edits, missing baseline, capture
  failure, reload during finalization and the first post-Initialize-Git Turn.
  The result should identify unavailable or partial data rather than treating a
  missing checkpoint as an empty diff. No such Git test ran in this dossier.
