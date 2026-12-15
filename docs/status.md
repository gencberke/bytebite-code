# Status

Updated 2026-12-13. See the [combined candidate plan](plans/m2-stabilization.md). **ByteBite Code has shipped M2. The current focus is
[stabilization before M3](roadmap.md#stabilization-before-m3).**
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

The December 13 candidate builds on the December 12 conversation and delivery
changes. It integrates the [selected designs](design/ui-implementation-checkpoint.md),
sender navigation, and checks for duplicate or unintended provider work.
The signed daily install in `/Applications/ByteBite Code.app` was updated
on December 13 from clean `main` at `8b01fa81`, still numbered 0.2.16.
The schema remains 16. The installed build includes the Settings and
navigation changes and the delegated recovery safeguards. M3 readiness
remains open, including large-output memory and Settings dismissal latency.
Use the [development app with its own store](README.md#development-commands)
for isolated testing.
See [GEN-70](https://linear.app/gencberke/issue/GEN-70) for the candidate
and [overnight preparation](working-agreement.md#preparing-a-night-shift)
for the next batch.

- [Live conversation](plans/live-conversation.md) covers Stop, navigation,
  reading position, long child lists, tool output and usage limits.
- [Delivery recovery](plans/delivery-recovery.md) covers interrupted results,
  replay and confirmation.
- Handoff note, 2026-12-15, from a session on a Windows machine: the
  [Windows phase](plans/windows-phase.md) is active (D-83) on the
  branch `windows-phase-w0`, pushed on 2026-12-15, in the worktree `../sphyrna-w0` of that
  machine. Its [progress](plans/windows-phase.md#progress) table is the
  state and its [next step](plans/windows-phase.md#next-step) the order of
  what remains; nothing on the branch has run on macOS, and it must pass
  `pnpm check --quick --all` there before it merges. `main` holds none of it.
  The main checkout on that machine still has CRLF files, because it was
  checked out before `.gitattributes` existed. Linear was unreachable there,
  so no milestone or package issue exists and GEN-37 carries no note. Move
  this into Linear once access returns.

Recheck `git worktree list`, `git status -sb` in each relevant checkout and
branch ancestry. Match [checks](testing.md#command-routes) and
[visual comparisons](workflows/ui-parity.md) to the assembled revision.
Local evidence and retired manifests under `artifacts/recovery/` may be absent.
