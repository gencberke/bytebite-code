# Status

Updated 2026-12-24. [Stable **0.3.1**](https://github.com/gencberke/bytebite-code/releases/tag/v0.3.1)
(`ea0d0b57`) and [Beta **0.3.2-beta.1**](https://github.com/gencberke/bytebite-code/releases/tag/v0.3.2-beta.1)
(`3fa7aa87`) shipped for macOS arm64 and Windows x64. The [release workflow](workflows/release.md) covers signed
Stable and Beta updates. Check the installed version separately from the tag
and the development checkout.

## What is in the app

ByteBite Code supports Codex, Claude Code, Antigravity and OpenCode.
Sessions have durable history, queues, archive, Activity, optional Git worktrees
and background work. Provider-native subagents and delegated child Sessions can
both appear in a parent chat. See the [communication map](architecture.md#communication-paths)
and [domain specs](specs/README.md) for provider differences.

- M1 installed acceptance closed on November 29 ([GEN-29](https://linear.app/gencberke/issue/GEN-29)).
  The [M2 delivery record](archive/m2-delivery-2026-12-09.md) covers the signed
  0.2.16 tag at `ca9de4cd`, schema 12 → 16 and the same-version reinstall at
  `c4ff0122` with grouped subagents. Version alone cannot identify that build.
- The [stabilization review](plans/m2-stabilization.md#implementation-review)
  and [OpenCode plan](plans/opencode-adapter.md) distinguish shipped behavior,
  scripted checks and live evidence. For the next milestone see
  [M3](https://linear.app/gencberke/document/m3-visibility-and-polish-798983430b30).

## Before resuming

The Windows port is integrated into main. See the [platform table](platforms.md)
for checks tied to specific builds. Publication and download checks do not
exercise the installed updater. Stable 0.2.26 opens schema 16, which migrates
to 17 with WAL on 0.3.0. Beta 0.3.0-beta.1 already uses schema 17. Track both
in-place upgrades, relaunch and retained history on
[GEN-338](https://linear.app/gencberke/issue/GEN-338).

Use the [development app with its own store](README.md#development-commands)
for isolated testing. See [live conversation](plans/live-conversation.md)
for Stop, navigation and usage limits, and [delivery recovery](plans/delivery-recovery.md)
for interrupted results and replay. Check the issue's
[handoff](workflows/tracking.md#resuming-work) before continuing.

Recheck `git worktree list`, `git status -sb` in each relevant checkout and
branch ancestry. Match [checks](testing.md#command-routes) and
[visual comparisons](workflows/ui-parity.md) to the assembled revision.
Local evidence and retired manifests under `artifacts/recovery/` may be absent.
