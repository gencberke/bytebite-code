# Status

Updated 2026-12-19. **ByteBite Code has shipped M2. Work can proceed on
[M3](https://linear.app/gencberke/document/m3-visibility-and-polish-798983430b30).**
See the [stabilization review](plans/m2-stabilization.md#implementation-review)
and the [performance decision](decisions.md#d-80-stabilize-m2-before-starting-m3).
For the first candidate, [section 1 of the Linear guide](https://linear.app/gencberke/document/m2-orchestration-0be2626c13ba)
groups the reviews. For one issue go straight to its [handoff](workflows/tracking.md#resuming-work).

## What is in the app

The December 9 release supports Codex, Claude Code, Antigravity and OpenCode.
Sessions have durable history, queues, archive, Activity, optional Git worktrees
and background work. Provider-native subagents and delegated child Sessions can
both appear in a parent chat. See the [communication map](architecture.md#communication-paths)
and [domain specs](specs/README.md) for provider differences.

- M1 installed acceptance closed on November 29 ([GEN-29](https://linear.app/gencberke/issue/GEN-29)).
  The [M2 delivery record](archive/m2-delivery-2026-12-09.md) covers the signed
  0.2.16 tag at `ca9de4cd`, schema 12 → 16 and the same-version reinstall at
  `c4ff0122` with grouped subagents. Version alone cannot identify that build.
- The release passed the nine M2 native cases. Two physical pickers still
  needed a person. Live Antigravity on the release tree, live work modes,
  live Claude compaction and the planned outside review were not covered.
  The later grouping change's quick run passed 14/15. A Codex launcher test
  was blocked by folder access. Do not transfer passes between builds.
- The release excluded [fork](specs/session-fork.md), a delegated child's own
  worktree, sender presentation in [agent messages](specs/session-delegation.md)
  and [pre-expiry compaction](specs/idle-compaction.md). OpenCode's
  [plan](plans/opencode-adapter.md) distinguishes built and missing cases.

## Before resuming

On December 16 the signed private macOS arm64 install in
`/Applications/ByteBite Code.app` advanced from 0.2.20 (`ea242db9`) to
0.2.21 (clean `c8515aa3`, 16/16 package checks; 15/15 quick checks on
`6bd7a923`, schema 16 unchanged). It adds the archive tray, Activity
quick archive and ID copy actions ([GEN-334](https://linear.app/gencberke/issue/GEN-334)),
independent archive and deletion timers ([GEN-335](https://linear.app/gencberke/issue/GEN-335)),
observed turn progress, OpenCode Manual mode and provider question/approval
fixes ([GEN-306](https://linear.app/gencberke/issue/GEN-306)), plus the
December 16 review fixes (`6bd7a923`). Visual/physical acceptance and
live provider checks remain open on GEN-306, GEN-328, GEN-329, GEN-334
and GEN-335.

The Mac installation checked on December 19 is `0.2.22`. Stable `0.2.24`
was published at `3f35b869` with known engine check failures
([GEN-338](https://linear.app/gencberke/issue/GEN-338)). Stable includes the
Akıntı hammerhead icon and sent-image previews. Local main also contains
the [Codex idle exit fix](https://linear.app/gencberke/issue/GEN-344),
which is absent from both builds, and the
[whole-app review of December 22](https://linear.app/gencberke/issue/GEN-348),
pending owner review. See the [release workflow](workflows/release.md) for signed Stable and Beta updates.

The installed build guards against repeated agent messages and quota
retries without progress, handles uncertain Steer receipts and withdraws
stale provider readiness. Usage includes complete local Antigravity and
OpenCode prompt reports. Settings → Archive offers independent archive
and deletion presets (both Off by default). See the
[review and limits](plans/m2-stabilization.md#implementation-review).
Use the [development app with its own store](README.md#development-commands)
for isolated testing.
See [GEN-70](https://linear.app/gencberke/issue/GEN-70) for the candidate
and [overnight preparation](working-agreement.md#preparing-a-night-shift)
for the next batch.

- [Live conversation](plans/live-conversation.md) covers Stop, navigation,
  reading position, long child lists, tool output and usage limits.
- [Delivery recovery](plans/delivery-recovery.md) covers interrupted results,
  replay and confirmation.
- [GEN-330](https://linear.app/gencberke/issue/GEN-330) tracks the
  [experimental Windows port](plans/windows-phase.md) on `windows-phase-w0`.
  The [platform table](platforms.md) separates Windows evidence from the
  installed Mac build. Run `pnpm check --quick --all` on macOS before merging
  the port into `main`.

Recheck `git worktree list`, `git status -sb` in each relevant checkout and
branch ancestry. Match [checks](testing.md#command-routes) and
[visual comparisons](workflows/ui-parity.md) to the assembled revision.
Local evidence and retired manifests under `artifacts/recovery/` may be absent.
