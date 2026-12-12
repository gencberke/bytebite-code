# Status

Updated 2026-12-12. **ByteBite Code has shipped M2. The current focus is
[stabilization before M3](roadmap.md#stabilization-before-m3).** Start from
the owner's request. Pick up only the work it covers.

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

1. Read the [Linear project](https://linear.app/gencberke/project/sphyrna-e25be85fa014),
   the relevant issue, its discussion and linked plan. Follow [tracking](workflows/tracking.md)
   for conflicting records, ownership and handoff. A release can leave review open.
2. Check `git status -sb`, `git worktree list` and the actual branch differences.
   At this checkpoint the December 12 [live conversation](https://linear.app/gencberke/issue/GEN-311),
   [long subagent lists](https://linear.app/gencberke/issue/GEN-312) and
   [delivery recovery](https://linear.app/gencberke/issue/GEN-313) changes were
   in `codex/bytebite-night-1212`, outside the December 9 install and main.
   Read their plans in the checkout that contains them. Verify ancestry again
   before claiming integration or asking the owner to try a fix.
3. Match the [check record](testing.md#command-routes) to the source and local
   changes. For visible work compare the [design revision](design/ui-implementation-checkpoint.md)
   with the assembled app using [UI parity](workflows/ui-parity.md).
   Local artifacts and retired worktree manifests under `artifacts/recovery/`
   may be absent elsewhere. Follow the [Git rules](working-agreement.md#git).
