# Status

Check [published builds](https://github.com/gencberke/bytebite-code/releases)
for Stable and Beta. Compare the installed version and revision separately
from the tag and development checkout. See the [release workflow](workflows/release.md)
for signed updates on macOS arm64, Windows x64 and Linux x86_64.

## What is in the app

ByteBite Code supports Codex, Claude Code, Antigravity and OpenCode.
Sessions have durable history, queues, archive, Activity, optional Git worktrees
and background work. Provider-native subagents and delegated child Sessions can
both appear in a parent chat. See the [communication map](architecture.md#communication-paths)
and [domain specs](specs/README.md) for provider differences.

The x86_64 [Linux packages](platforms.md#signed-linux-updates) cover
Debian, Ubuntu and Arch. The [Remote access pilot](remote-access.md) pairs
a browser or another desktop to a running host. Both are opt-in. Check the
[qualification record](plans/remote-access.md#evidence-so-far) for what has
been exercised before treating a build as a release.

Use [What’s New](../apps/desktop/releases/0.3.1.md) for the split-pane
release, [draft 0.4.0 notes](../apps/desktop/releases/0.4.0.md) for
the changes prepared on `main`,
[platform evidence](platforms.md) for tested revisions and
[the board](workflows/tracking.md#reading-the-board) for pending decisions.
For earlier releases see [M1](https://linear.app/gencberke/issue/GEN-29),
[M2 delivery](archive/m2-delivery-2026-12-09.md) and
[stabilization](archive/m2-stabilization.md#implementation-review).
See [M3](https://linear.app/gencberke/document/m3-visibility-and-polish-798983430b30)
for milestone scope.

The [native Rust desktop](plans/native-rust-desktop.md)
([GEN-410](https://linear.app/gencberke/issue/GEN-410)) is a separate test app,
"ByteBite Code Native", on the branch `gen-410-integrated`. It is installed
beside the beta on the owner's Mac and Windows PC and has its own store. The
beta stays until the owner accepts the replacement.

## Before resuming

For upgrades, compare the [installed build and store](workflows/release.md#verify-each-package)
on each target. A verified download alone cannot establish history retention
or successful relaunch. The earlier transition from schema 16 to 17 with WAL
and the Beta path already on schema 17 are tracked in
[GEN-338](https://linear.app/gencberke/issue/GEN-338).

Use the [development app with its own store](README.md#development-commands)
for isolated testing. See [delegation and delivery](specs/session-delegation.md) for
interrupted results and replay. Check the issue's
[handoff](workflows/tracking.md#resuming-work) before continuing.

Recheck `git worktree list`, `git status -sb` in each relevant checkout and
branch ancestry. Match [checks](testing.md#command-routes) and
[visual comparisons](workflows/ui-parity.md) to the assembled revision.
Local evidence and retired manifests under `artifacts/recovery/` may be absent.
