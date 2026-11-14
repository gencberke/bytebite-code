# Status

Updated: 2026-11-14. Current handoff only; [open work](backlog.md),
[delivery order](roadmap.md) and [journey evidence](journeys.md) own the detail.

## Now

- **Run paused by the owner, 2026-11-14.** The
  [mock-first M1 plan](plans/mock-first-app.md) remains active; completion owner:
  coordinating Codex session. **R4 complete at `bc81003`: engine foundations integrated and verified.**
  R2 is recorded at `1d5fbc7`, R3 at `bbdee78`. No implementation, subagent or
  native acceptance continues. Resume only after an explicit owner request; the
  [current pause handoff](journeys.md#owner-requested-pause-after-mounted-consumer-checks)
  records completed preparation and remaining integration.
- `pnpm dev:mock` opens the shared-screen mock at
  `http://127.0.0.1:5177/mock.html` (responding). It uses an isolated in-memory
  world; no real provider, app store or workspace.
- J09's native flow and final focused regressions pass. Independent review
  closed storage/provider fences, empty-history model and narrow composer
  overlap. The [board](journeys.md#r2-revert-breadth) owns identities and limits.
  Physical real aggregate PJ2/PJ5/PJ6 chooser gaps remain explicit.
- All ten breadth/depth dossiers and E1–E6 are integrated. Final engine suite,
  all ten mock cases, real restart and real main pass; R4-INT1–INT5 are closed.
  The [board](journeys.md#r4-engine-foundations) retains failures, identities,
  visual comparison and limits. Foundations are not complete connected journeys.
- R5 first J01 slice is committed at `e02c173`: automatic default Codex checks, real provider
  Settings and a labelled transient catalog after failed refresh. R5-J01-R1/R2
  are fixed and independently closed. Complete J01 still needs instance
  management, account identity and Claude support.
- Durable queue controls are committed at `b91292e`. The conditional Codex
  question source/UI is committed at `c78501b` after selected scripted-native answer, Stop, host-loss,
  preclosure, adjacent and mock checks; independent code/design review has no
  open finding. R5-J05-R1 is closed. General question availability and installed
  app-mode fidelity remain unverified; PC-14 keeps outcome-less delivery uncertain.
  J06 paging is next: reconcile the current schema/queue/question contract and
  implement bounded engine reads in an isolated checkout before the shared UI cutover.
  Mock selection/reset and stale-read fencing are committed at `9c89044` after the history walkthrough;
  independent native Sol review has no open finding on that mock slice. Isolated
  engine stage A is checkpointed separately at `d7caedb`; R5-J06-R1/R2 are independently
  closed and 18 focused history checks pass, including genuine native v6 migration
  and rollback. Production remains v6 until the runtime and shared UI cutover.
  Isolated text-cache preparation is checkpointed at `6774f08`; six focused tests,
  typecheck, lint and formatting pass. Neither isolated checkpoint is integrated.
  The board owns the evidence and remaining gaps.
- PC-01 keeps `0b2c1e7` as the working fixture baseline. Existing fixtures are
  unchanged; pending in-scope composites and provisional choices await owner review.
  D-41 defers Session-to-Project move and exact Revert beyond M1 (backlog
  PAR-2-MOVE/U-16); C3 is closed by deferral and PC-03/PC-04 no longer gate M1.
  Managed projectless launch, ordinary organization, checkpoints and diffs remain
  required. Specs remain draft; packaging is unauthorized.

## Active ownership

| Owner | Exclusive writes | Current work |
| --- | --- | --- |
| Coordinating session | Paused; no active writes | Engine preparation checkpoint `a1c1e08`; shared consumer checkpoint `7f04f26`. R13–R17 have source/controlled-browser closure. Large-output/diff UI, nested anchors and combined native evidence remain open. |
| Terra max paging engine delegate | Rust engine/contracts and host in `/tmp/sphyrna-r5-paging-engine` only | Released Rust ownership after R7 correction/review. Staged engine coverage is complete through exact-binary reuse plus remaining checks; isolated host compiles. Shared UI/native integration remains. |

Ordinary-text, child-page and mock-delay delegates released ownership. Sol xhigh
closed R8–R17 at their recorded source/headless/controlled-browser boundaries.
Root's current 55 selected checks, app typecheck, focused lint and Vite build pass.
Exact clipboard contents, native paging and visual parity remain unverified.
Terra high released the isolated streaming diff parser; root owns its later integration. It is not connected UI.
The separate owner-requested architecture chat has completed its queued post-M1
planning edits; they remain separate from this run's product work.
Question-source and mock bounded-event delegates released product ownership; B2 independent review completed. Root owns their combined inspection and integration.
The board owns exact checks, failures, build identities and visual limitations.
No native acceptance or delegate is active. New refs `codex/r5-paging-runtime-pause`
and `codex/r5-paging-consumer-pause` retain the reviewed preparation; earlier refs
are preserved. The temporary port-5181 probe server is stopped. The
[current pause handoff](journeys.md#owner-requested-pause-after-mounted-consumer-checks)
owns the restart steps and limits. Neither checkpoint is integrated in the main app.
Two staged runs exposed obsolete SQL fault-injection table names; corrected probes and remaining executables now pass with hash-verified prior evidence. Failed runs remain recorded, and stages were removed. The intermediate cold-start pass does not close B2 or production paging. One
delegate-run self-spawning test bypassed prescribed staging; its result is not
process acceptance. The board records the scope and evidence limitation.

Owner direction: use native collaboration only; do not use HB.

Native acceptance never overlaps. Coordinator inspects decisive evidence and
assembled source before local commits. No push/tag/PR. Checkpoints: `1fd09b7`
(docs), `0b2c1e7` (product); R0: `bc31d07`; R1: `141b480`. Historical parity
records remain in [archive](archive/README.md) and the
[parity checkpoint](design/ui-implementation-checkpoint.md).
