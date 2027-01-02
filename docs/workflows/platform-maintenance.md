# Maintaining ByteBite Code across platforms

Maintain **three desktop platforms** from one codebase. For each shared
change, trace what a user does on macOS, Windows and Linux. Test on the
machine you have and record any checks that need another OS. Daily work
can land without access to all three machines. Each target catches up
from its own last verified revision before release.

## During development

Keep one Cargo workspace across platforms. During the migration use the
[shared Rust candidate](../platforms.md#rust-desktop-candidate) on `rust`
for all GPUI work and `main` for the released Tauri desktop. Follow the
[Git workflow](../working-agreement.md#git) and compare the same source
revision on each target. Packaging and acceptance remain per platform.

| Platform | What to preserve |
| --- | --- |
| macOS | The daily app, its native behavior, installed identity and existing user data. |
| Windows 11 x64 | The experimental port. Preserve working paths and record missing behavior or checks for the next Windows batch. |
| Linux x86_64 | Keep Unix code shared. Isolate Linux process ownership, GTK/WebKitGTK integration and Debian, Ubuntu and Arch packaging. See [local verification and limits](../platforms.md#building-on-linux). |

1. **Trace the change.** Identify the user action and what it touches on
   each platform. A queue rule belongs in the shared engine. A notification
   needs a host implementation. A new CLI argument may affect discovery,
   quoting, process ownership and shutdown on all three systems. Check
   the same Stop and Quit guarantees for launchd jobs on macOS, Job Objects
   on Windows and subreapers on Linux.
2. **Keep the difference local.** Share the UI, Rust contracts and engine
   rules. Use the owning module's platform implementation for OS calls
   and target-specific dependencies. Reserve `cfg(unix)` for behavior shared
   by Unix systems and `cfg(target_os = "macos")` for Apple APIs. Use native
   path operations and explicit program arguments. Keep shell commands,
   path separators and executable suffixes out of shared logic.
3. **Give partial support a safe outcome.** If one OS lacks the operation,
   report the capability and reason through the contract. Hide or disable the
   action and reject unsupported calls in the engine. For example, an OS
   without worktrees can still offer ordinary sessions. Preserve cancellation,
   process ownership and data integrity even when a feature is deferred.
4. **Verify locally.** Run `pnpm check --quick` and the focused checks called
   for by the [testing policy](../testing.md#select-checks-by-change-impact).
   The integrated port also checks the allowed locations of OS-specific Rust
   code with `pnpm check:platform-seams`. Keep its list narrow. Cross-compilation
   can catch type errors. Only execution on the target proves its behavior.
   Open test windows only when necessary and follow [AGENTS](../../AGENTS.md#core-rules).

A failure confined to another OS affects that target. Keep the local checks
green and record the gap. A Windows CI job, when available, provides
early feedback during Mac development. It need not be green to merge a
Mac change. If the failure exposes a shared defect, fix or
isolate it before landing the affected change. For example, a missing Windows
notification can wait. A migration that could erase history needs attention
before any affected build goes out.

## Record only outstanding work

For an ordinary shared change, the commit and local test results are enough.
For a known limitation, failed target check or specific work left for another
machine, add a short line to the existing issue or commit body. Include the OS,
affected flow, what remains and how to verify it. Use the commit body when
there is no issue. No separate task per change is needed.

> Platform follow-up — Windows 11 x64 · CLI updates · Verify npm discovery
> under a profile path with spaces, then restart the provider and check its version.

> Platform follow-up — Linux x86_64 · Window restore · Check saved size and
> panel widths under Wayland and X11. Record the compositor and WebKitGTK version.

Use this convention in any direction. For Linux, name the distribution and
package format when they matter. Keep observed behavior and limits in
[Platforms](../platforms.md). Record the build and OS tested there and keep
temporary work lists on the issue or commit.

## Catch up before a release

The person preparing a target reviews **all changes since that target's last
verified commit**, including intervening releases for other systems. For a
first release, start from the port's recorded baseline, include the outstanding
port checklist and verify the full promised scope. If no trustworthy baseline
exists, review the full candidate. A skipped release never advances the baseline.

For example, if Windows last shipped at `v0.3.0` and only macOS received
`v0.3.1` and `v0.3.2`, review the entire range from the Windows baseline to
the next candidate, including both Mac updates.

1. Compare the two commits. Replace the names below with the recorded Git
   revisions. The full diff catches changes that have no follow-up note.

   ```sh
   git log --oneline BASE..CANDIDATE
   git log --format=full --grep="Platform follow-up" BASE..CANDIDATE
   git diff --stat BASE CANDIDATE
   ```

2. Combine outstanding issues and diff findings by flow. Check provider
   launch and stop, paths and Git, attachments and history, window behavior,
   UI layout, dependencies and packaging where affected. Fix shared causes
   once. Keep platform fixes in the same repository.
3. Use the candidate's per-target [release evidence](release.md#verify-each-package).
   Count matching CI results once. Use focused CI only under the documented
   owner authorization and local coverage rules. Exercise affected behavior there. Record failures, skipped cases, OS,
   architecture and exact SHA in the release evidence. If a fix changes
   the candidate, update the SHA and recheck affected targets.
4. Apply the [release checklist](release.md#verify-each-package). Carry open
   items forward for omitted targets. Advance the target's baseline only
   after its release checks pass and the evidence is recorded.

For a new platform, name the first OS and CPU, define the supported flows,
implement the native differences and provide a reproducible package and
upgrade test before advertising support.

## Platform seams

A platform seam is a named place where behavior differs by operating system.
Conditional compilation, `std::os::*`, `libc`, operating system APIs and
absolute system paths belong only inside a seam; everything else stays
platform-neutral. Each seam exposes one platform-neutral interface describing
behavior and guarantees, with one file per platform (`macos.rs`, `windows.rs`,
`linux.rs`, or `unix.rs` where shared) and a typed unavailable result where
unimplemented.

The enforced file allowlist and remaining debt ledgers live in
[`scripts/platform-seam-list.mjs`](../../scripts/platform-seam-list.mjs).
Run `pnpm check:platform-seams` to verify changes (`node scripts/platform-seams.mjs --list`
lists files with platform markers). This includes `apps/native` and the
Linux helper in `apps/native-page`. A view listed under `testGatesOnly`
may gate a test with `#[cfg(all(test, …))]`. A platform reference in the
view's production code still fails. Keep the allowlist narrow and remove
debt entries once code becomes platform-neutral. The original 17-seam
design table is preserved in the [Windows phase plan](../plans/windows-phase.md#platform-seams).
