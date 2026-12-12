# Status

Updated 2026-12-12. **ByteBite Code has shipped M2. The current focus is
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

For [overnight preparation](working-agreement.md#preparing-a-night-shift),
propose the [first step](roadmap.md#delivery-sequence) in the
[development app with its own store](README.md#development-commands).
Check which window-opening tests fit the owner's availability.

At the December 12 checkpoint the following plans were **only in**
`codex/bytebite-night-1212`. The December 9 install and main lacked these fixes.

| Work | Plan under `docs/plans/` in that checkout |
| --- | --- |
| [Live conversation](https://linear.app/gencberke/issue/GEN-311) and [long subagent lists](https://linear.app/gencberke/issue/GEN-312) | `live-conversation.md` |
| [Interrupted delivery](https://linear.app/gencberke/issue/GEN-313) | `delivery-recovery.md` |

Recheck `git worktree list`, `git status -sb` in each relevant checkout and
branch ancestry. Match [checks](testing.md#command-routes) and
[visual comparisons](workflows/ui-parity.md) to the assembled revision.
Local evidence and retired manifests under `artifacts/recovery/` may be absent.
