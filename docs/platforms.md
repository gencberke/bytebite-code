# Platforms

What ByteBite Code does on each operating system, and the only home of that
fact. A capability is **works**, **limited** (how), **unavailable** (why) or
**unverified**. Evidence never transfers between platforms or between builds:
a cell describes the build named under it.

We maintain three desktop targets in one codebase. Review changes against
the [platform maintenance workflow](workflows/platform-maintenance.md).
For build and runtime evidence, see the [macOS and Windows table](#capability-by-platform)
and the [Linux table](#linux-capabilities).

The [Windows port](plans/windows-phase.md) is integrated. Stable 0.3.0
(`34dfafc4`) shipped for macOS arm64 and experimental Windows x64.
Published assets and updater signatures do not establish an installed
upgrade on either platform. [Linux x86_64](#building-on-linux) has experimental
local packages for Debian, Ubuntu and Arch. For a new candidate use
[per-target package and installation checks](workflows/release.md#verify-each-package).

## Rust desktop candidate

Use the [shared `rust` branch](plans/native-rust-desktop.md#switching-development-machines)
for the GPUI app in [`apps/native`](../apps/native/src/main.rs). The Tauri development
commands later on this page start `apps/desktop`. For a first
behavior check, follow the [GPUI driver instructions](../tests/native-rust/README.md#check-a-local-workflow).
To compare with the Mac package, pin the [same revision](plans/native-rust-desktop.md#macos-050-candidate-2-january).

Use Git, Node.js and the [pinned Rust toolchain](../rust-toolchain.toml)
on the target host. From a clean repository root, choose **one** package
command for the platform. Run `node scripts/native-package.mjs --help`
to inspect the options without starting a build.

| Target | Build requirements | Local test package |
| --- | --- | --- |
| macOS arm64 | Xcode and the macOS SDK | `node scripts/native-package.mjs` |
| Windows x64 | [MSVC, Windows SDK and WebView2](#windows-build-prerequisites), Git Bash tools on PATH, NSIS (`makensis`) | `node scripts/native-package.mjs` |
| Arch x86_64 | [Linux prerequisites](#linux-build-prerequisites) plus the libraries below | `node scripts/native-package.mjs --format arch` |
| Debian / Ubuntu x86_64 | [Linux prerequisites](#linux-build-prerequisites) plus the libraries below and `dpkg-deb` | `node scripts/native-package.mjs --format deb` |

Linux also needs ALSA development headers, XKB, Wayland/X11 and a working
graphics backend. The separate page helper uses bubblewrap, Xvfb, GTK 3,
WebKitGTK 4.1 and libsoup 3. Check the [packager](../scripts/native-package.mjs)
for the runtime dependencies and library checks for each format.

The packager builds with the lockfile and the `native-release` profile.
Review `package.json`, the individual checks and `SHA256SUMS` under
`artifacts/native-packages/<timestamp>/`. The output is **ByteBite Code Native**
(`dev.bytebite.code.native`), a local test app with its own store, no driver
and manual updates. Packaging does not install or publish the app. Keep a
separate record of real-window, installation, upgrade and rollback checks
for each target. See [the release boundary](workflows/release.md).

## macOS performance baseline, 2026-12-25

[GEN-394](https://linear.app/gencberke/issue/GEN-394) compared 52 scenarios on
an M2 Mac with 16 GB RAM, AC power, a 1280 × 850 window at 2× and Full Motion.
Release measurement builds used scripted providers and 200 Sessions.
The baseline was `0b01fbaf`, compared with `c99a9a2f` for 50 scenarios and
`3836048f` for two search scenarios.

- **Activity at 40% transparency.** During scrolling, average app CPU fell
  from 110.8% to 37.5% and peak physical footprint from 593 to 399 MiB.
- **Sidebar at 80% transparency.** Repeat three rounds of scrolling and six
  hide/show pairs per round. Peak footprint during toggles rose from 725 to
  905 to 1,113 MiB before the changes and held at 625, 623 and 627 MiB after.
  After 30 seconds idle, the final five-second median fell from 799 to 401 MiB.
- **Cold search.** The first matching title became clickable 10.4× sooner
  (3,570 → 342 ms). Complete results still took about 3.6 seconds.
- **New Session.** Resizing the ocean canvas required 20 dimension writes,
  down from 448. Average CPU during resize fell from 52.7% to 49.4%.

For future comparisons, check both successive peaks and recovery. Projects
expansion showed a higher median peak across three runs (423 → 442 MiB).
The local report and replay scripts are in `artifacts/perf-394/GEN-394.zip`
alongside `GEN-394.html` and `comparison.csv`.

## Capability by platform

On December 27, Windows 11 Pro x64 (build 26300, WebView2 159.0.4402.78)
passed the locked offline desktop Cargo check, the platform boundary check
and 15 targeted tests on `329b5787`. The tests covered Remote, Activity,
Extensions and path handling. Focus and drops used simulated events.
Interaction in WebView2 and dragging from Explorer remain unverified.
Windows Skill links use junctions and require a local drive path. A UNC
share cannot serve as the junction target.

On December 23 a macOS arm64 acceptance build of `14e36278` with the usage
reader fixes passed `history-selection`, `multi-session`, `usage-providers`
and `dashboard` in WebKit with scripted providers. The engine, app, component
and tooling suites passed on the same tree. Physical dragging, translucent
windows with several panes and an installed package were not checked.

On December 23 the Windows WebView2 development build passed C7 with
keyboard resizing, narrow and wide layouts and maximized restore. These
automated checks do not cover physical dragging or switching monitors.

On December 22, the Windows 11 x64 0.3.0-beta.1 acceptance build with the
Windows fixes passed window layout and maximized restore, minimize during
streaming, confirmed Quit and interrupted history, System editor dispatch to
Notepad, local error log retry and provider checks. Provider update scenarios
used a disposable npm prefix, including failed installs, retry and Quit during
an install. No installed provider was updated. Live Codex H6 wrote a workspace
file and restored the same conversation without a second Turn. On the earlier
`bc6850ab` build Claude CL1 and Antigravity AL1 passed with explicit Windows
executable paths. Live OpenCode OL1 and OL2 passed at the engine level.

On December 17 the Windows 11 x64 0.2.21 acceptance builds integrating
`4850d9e3` passed the new archive settings and restore flow (`m2-parity`),
`questions`, `codex-progress`, `claude-progress`, `opencode`, `AG4-steer`
and `AG5-steps`. The archive run recorded no wrong behavior. It did not reach
older Activity groups or the loading, read failure, pagination and pending
restore fixtures. See [GEN-336](https://linear.app/gencberke/issue/GEN-336).

The December 16 [GEN-333](https://linear.app/gencberke/issue/GEN-333)
acceptance runs passed `history-traversal` on the large indented paragraph
and `large-content` with mixed LF and CRLF copied through the system clipboard.
The Windows clipboard writer preserves those line endings for plain text.
Embedded null characters cannot be represented and copying them fails.

On December 16, the 0.2.20 Windows 11 x64 acceptance build integrating
`1c9e79d6` into `windows-phase-w0` passed `turn-changes`, `workspace-changes`
and `workspace-files` with scripted Codex. Files used a real junction. The
clipboard test applied patches to another repository and verified executable
and link modes in the Git index. Windows file symlinks and executable bits
were not exercised. See [GEN-330](https://linear.app/gencberke/issue/GEN-330).

Unless dated separately, Windows cells describe a development build (`pnpm dev`) of the
`windows-phase-w0` branch on Windows 11 x64, 2026-12-15, and where a cell
says "built app", the acceptance build of that branch driven by the native
runner with scripted providers. Nothing here is from an installed Windows
build.

| Capability                                                                    | macOS                                                           | Windows                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | Windows slice |
| ----------------------------------------------------------------------------- | --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------- |
| Build, quick check and development app                                        | Works                                                           | Works: the workspace compiles and lints, the development app opens in WebView2 with the system title bar. See [the quick check on Windows](#the-quick-check-on-windows) for what it leaves out.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | W0            |
| History kept across restarts, one owner per store                             | Works                                                           | Works in the development build: the store opens, a second owner is refused and the lock is released by close or a kill.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | W1            |
| Opening the app again shows the running window                                | Works                                                           | Limited: a second launch hands over to the first and ends; that the first window comes to the front was not checked.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | W1            |
| Private app files                                                             | Works (owner-only mode bits)                                    | Works by location: app data and temporary files lie under the user's profile, which other users cannot read. No mode bits are set.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | W1            |
| Local error log                                                               | Works                                                           | Works: errors are written and read back across a restart.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | W1            |
| Finding an installed provider                                                 | Works                                                           | Limited: PATH, then the profile's install folders and the npm folder; `<name>.exe` before a `<name>.cmd` shim. An npm shim is resolved to what it runs: a native executable, or a Node script, which is then started as `node.exe` on the script, never the shim or `cmd.exe`. The script is the executable the app shows and stores, as on macOS. Without Node.js the check says so. Checked on one machine with Claude Code 2.1.346 and Codex 0.177.4 from npm: Codex was found, its version read, npm recognized as its installer, and `codex app-server` answered `initialize` and ended with its input. No Codex sign-in or Turn has run.                                                                                                                                                                                                                                                                  | W2, W3        |
| Provider update notice and update                                             | Works                                                           | Limited: an npm install is recognized, its installed and latest versions are read, and the update is started as `node.exe` on npm's own script. Seen for the installed Claude Code on one machine; no update was run. Other package managers get a manual command; a native installer's install shows no notice.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | W2            |
| Starting a provider (a Session's Turns, provider checks, sign-in, installers) | Works                                                           | Limited: owned provider processes exist and their tests pass on Windows (the start waits for its record, descendants are owned, nothing survives a crash of the owner, leftovers are ended at the next start), and `claude.exe --version` ran through them. The Claude adapter's tests run Turns, approvals, questions, steering and the agent endpoint against a scripted provider on Windows. Live Turns are recorded above for December 22. Real sign-in remains unverified. In the built app with scripted providers: Claude's 14 cases (Turns, approvals, questions, Skills, subagents, a background task's continuation, hosted tools) and Codex's setup, streaming, approval, file change, question, background task, failure and subagent cases pass.                                                                                                                                  | W2, W3        |
| Ending a provider                                                             | Asked through closed input, then a terminate signal, then ended | Limited: asked only through closed input and the bounded wait, then the whole job is ended. Windows has no request to end for a process without a window, and a runtime dropped uncleaned (a Quit cut short) is ended at once.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | W2            |
| A browser or editor a provider opens itself                                   | Not owned: it outlives the provider                             | Unverified, expected wrong: Windows starts such a program from the provider's own process, so it would belong to the provider's job and end with it, a sign-in's browser included, unless an already running browser takes the request.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | W3            |
| Agent endpoint (Session tools, delegated tasks)                               | Works                                                           | Limited: the check of which process holds a connection works, and the engine's tests of Session tools and delegated tasks pass on Windows with it. No real provider has called the endpoint. A rejected request with a large body can reach the caller as a reset connection instead of the refusal. A process of the same user that can open the provider's process may be able to pass the connection check with a stolen token; macOS has no such path.                                                                                                                                                                                                                                                                                                                                                                                                                                                      | W2, W3        |
| Usage of a running provider (CPU, memory)                                     | Works                                                           | Limited: CPU time and private committed memory are read for each provider's processes; not seen in the window. The app's own row counts the app process only, without its WebView2 processes. No thermal state.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | W2            |
| Paths shown and stored                                                        | Works                                                           | Works in the built app for a provider's file change: no `\\?\` spelling is stored, shown or passed on, a path inside the workspace is matched without regard to letter case and shown with `/`, and a file at a Windows absolute path is named by its file name. Limited: a Markdown link or image whose target is `C:\...` is not recognized as a file, and a side panel tab at such a path is kept across restarts.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | W3, W4        |
| Turn Changes                                                                  | Works                                                           | Works, seen in the built app for a Turn that created, edited and deleted files (three files, +3 and −3, opening Changes): capture reads the working tree through pinned, no-follow handles and lists it itself; Git never walks it. Junctions and other links are recorded as links and never entered. A file another program holds without sharing makes that Turn's changes unavailable. The December 15 build counted every converted file toward the 4,096 changed paths. The December 16 engine check on Windows 11 x64 passed with 4,200 converted files and a same-size edit with restored write time. Converted files are still hashed on each capture and subject to the byte and time limits. A Turn that only changes line endings counts every changed line.                                                                                                                                                           | W4            |
| Workspace Changes panel                                                       | Works                                                           | Works: lists changed files with counts and patches; seen in the built app for a shared edit in two Sessions. Line endings follow the user's `core.autocrlf`; files that differ only by line endings are not listed. A filter defined in system or global Git config (such as Git for Windows' LFS) makes the panel unavailable only when a listed file requests it; one defined in the repository's config always does. Neither the app nor Git enters a junction or other reparse point: Git lists no untracked files on Windows and the app lists folders itself, so a junction is one unsupported row without content, a tracked folder replaced by one shows its changed tracked files as deleted without content, and nothing behind it is named. Cloud placeholder folders (OneDrive) are treated the same way, unmeasured. Not measured: network drives, OneDrive, a workspace path over 260 characters. | W4            |
| Files browser                                                                 | Works                                                           | Verified in the December 16 acceptance build, including restoration of open tabs: lists, pages, expands and previews files with Git marks through pinned, no-follow handle reads; junctions are shown as links and never followed. Not available: a workspace on a share, UNC path or mapped network drive; Git marks for a workspace whose own path exceeds 260 characters. OneDrive cloud-only files show as special entries and do not open.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | W4            |
| Branch list, switching and creating a branch                                  | Works                                                           | Verified on December 16 in the Windows app. An idle Session listed branches, switched, created a branch from HEAD and kept a local edit when Git refused a switch. A slow checkout keeps the worktree claimed until Git and its children exit. The draft path is covered in engine tests only.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | W4            |
| Session worktrees                                                             | Works                                                           | Verified in the December 16 Windows app (PJ7). New and existing worktrees, keeping a folder on delete, and removal with an untracked-file warning and branch retention worked. Removal refuses reparse points including junctions in ignored folders, unverifiable paths and handles that deny deletion. Recovery and Stop were checked in engine tests.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | W4            |
| External links and editor links                                               | Works                                                           | System dispatch to Notepad passed on December 22. In source, web links open through the shell's open of the validated http(s) address; VS Code and Cursor open at the line and column from their install folder or a PATH entry (a `.cmd` launcher is read, never run, for the editor's own executable), started detached with no inherited handles. External browser and installed named editor launches remain unverified.                                                                                                                                                                                                                                                                                                                                                                                                                       | W3, W5        |
| Notifications and the app badge                                               | Works from an installed build                                   | Limited in source. Installed apps use Windows toasts with Session activation while running. Development builds report unavailable. The taskbar overlay counts Sessions. C8 checked completion, approval, activation and clearing with recorded notifications in a minimized window. Installed delivery and the overlay's appearance remain unverified. | W5            |
| Keep awake while work runs                                                    | Works                                                           | Unverified in the app, written and tested in source: a system-required power request with the same rules as macOS; the display may sleep. Checked through the API's results; `powercfg /requests` needs an administrator and was not read.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | W5            |
| Closing the last window                                                       | Hides the window while work continues, by preference            | Confirmed with scripted work in C7-window-close-confirm. Cancel kept the Session and provider running. Quit stopped both. Windows hides the unsupported background continuation setting. | W5            |
| Window frame and translucency                                                 | Approved design                                                 | Window bounds and maximized state passed on December 22. Visual parity of the system title bar and translucency remains unverified.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | W5            |
| Linked HTML pages in chat                                                     | Works                                                           | Works in the December 23 GEN-371 Windows x64 acceptance build on WebView2 159.0.4402.78. A failed isolation check keeps ordinary file links, as in Stable 0.3.0. See [the contract](specs/visual-replies.md#linked-pages).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | GEN-371       |
| Package and installer                                                         | Signed `ByteBite Code.app`                                      | Experimental unsigned per-user NSIS package. Installation, WebView2 setup, upgrade and removal remain unverified. See the [release procedure](workflows/release.md#build-by-target). | W6            |
| Antigravity and OpenCode                                                      | Works                                                           | Scripted Antigravity passed AG1 and AG2 in the assembled app. Scripted OpenCode checks and usage reads reuse one private folder across restarts. Windows verifies its owner and access list and refuses reparse points. See December 22 for live coverage. | W7            |

## The quick check on Windows

`pnpm check --quick --all` runs every step on Windows and passed all 15 on
2026-12-14. Three kinds of test do not run there, and their absence is not a
pass:

- Rust tests gated to Unix or macOS. `pnpm check:platform-seams` holds the
  list, grouped by reason, in `scripts/platform-seam-list.mjs`.
- `tests/app/claude-proxy.test.mjs`, whose recorder runs under the macOS
  system Python.
- Native cases are not part of the quick check. The native runner drives
  the built app on Windows for the skeleton, scripted Claude and scripted
  Codex, OpenCode and Antigravity suites. N7 verified that minimizing stops WebView2 frames and restoring resumes them. Cases that read process
  facts with macOS tools or require physical file symlinks remain unverified where Windows lacks those facilities. The
  [plan](plans/windows-phase.md#progress) holds the per-suite state.

## Building on Windows

### Windows build prerequisites

- Visual Studio 2022 Build Tools with the "Desktop development with C++"
  workload (MSVC and the Windows 11 SDK). Tauri supports only the MSVC target.
- `rustup` with `x86_64-pc-windows-msvc` as the default host. The pinned
  toolchain in `rust-toolchain.toml` then installs itself.
- Node and pnpm as on macOS; Git for Windows. WebView2 ships with Windows 11.

### Tauri on Windows

The checkout must have LF line endings, which `.gitattributes` sets for a new
clone. A checkout made before that file existed keeps CRLF files until it is
checked out again. The [development commands](README.md#development-commands)
are shared across all three desktop platforms. For runs on a second Windows
monitor, set `BYTEBITE_CODE_ACCEPTANCE_ORIGIN` to its desired top-left
coordinates as `x,y` in logical pixels before `pnpm test:native`.
Production builds ignore the variable. `node scripts/build-windows-icon.mjs` regenerates
`icons/icon.ico` from the tracked `icon.png` on any platform.

`cargo check --target aarch64-apple-darwin -p <crate>` on a Windows machine
type-checks the macOS variant of a crate without a C build dependency
(contracts, queue, provider, runtime, checkpoint, ACP, agent endpoint). It
cannot check the engine, the adapters' tests or the desktop host, which build
SQLite, and it runs nothing: macOS behavior is verified only on macOS.

## Building on Linux

### Linux build prerequisites

The experimental x86_64 targets are Debian 13, Ubuntu 24.04 and 26.04,
and current Arch Linux. Use a graphical user session with D-Bus, GTK 3,
WebKitGTK 4.1, OpenSSL 3, curl, Git, glibc 2.39 or newer, and a kernel with
pidfds and procfs. Launch the app as your desktop user. Only building
from source needs the development tools below.

Use rustup with the [pinned toolchain](../rust-toolchain.toml) and the
`x86_64-unknown-linux-gnu` host, Node.js 26.9.0 and pnpm 12.18.0.
Install the build dependencies for your distribution.

**Debian and Ubuntu**

```sh
sudo apt-get install build-essential git pkg-config curl file libssl-dev libdbus-1-dev \
  libgtk-3-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

**Arch Linux** on a fully updated system

```sh
sudo pacman -S --needed base-devel git curl file openssl dbus gtk3 webkit2gtk-4.1 \
  librsvg patchelf xdg-utils tar zstd
```

For GPUI, return to the [Rust package commands](#rust-desktop-candidate)
or the [driver](../tests/native-rust/README.md#check-a-local-workflow).

### Tauri on Linux

From the repository root, run `pnpm install --frozen-lockfile` and then
`pnpm dev`. Development uses the `dev.bytebite.code.dev` XDG data directory.
Both package formats use `dev.bytebite.code`.

### Signed Linux updates

The x86_64 release .deb supports Debian 13 and Ubuntu 24.04 or newer.
Install it with `sudo apt install ./ByteBite-Code-linux-x64.deb`. System
updates use pkexec and APT after normal shutdown. Canceling authorization
leaves the existing install in place. Reopen it manually.

For an existing user-only install, extract the verified .deb into a new
dedicated `~/.local/lib/bytebite-code` directory with `dpkg-deb -x`. Create
an empty `.bytebite-managed` file there and link both executables in its
`usr/bin` to `~/.local/bin`. Keep the desktop entry outside the tree pointing
to that stable link. Updates exchange the entire managed directory atomically.
Never put user files there. Other user layouts require manual updates.

On a current Arch Linux x86_64 desktop, install the official package with
`sudo pacman -U ./ByteBite-Code-linux-x64.pkg.tar.zst`. The app chooses the
format by looking up the owner of `/usr/bin/bytebite-code`. The Arch update
uses the same pinned Linux key as the Debian update. Its `.updater.sig` is
separate from pacman’s OpenPGP signature convention. Keep local signature
policy in place. A stricter policy may require a manual, administrator-managed
install. A first installation of a signed build enables future in-app updates.

Both system formats require `pkexec` and a graphical polkit agent. The Arch
installer checks the package name, version and architecture before asking for
approval. A pacman pre-transaction hook checks ownership, strictly increasing
version and a single ByteBite Code target under the transaction lock. If the
system needs other packages, update Arch normally, then retry. Canceling the
prompt or refusing a transaction leaves the installed release in place.

### Local Linux packages

Build as a regular user. Both commands package the production app and its
sibling process launcher. They check the binaries, menu, licenses and
production page and record the source revision and checksums in
`artifacts/package/<run>/package.json`.

| Target | Build | Output directory | Install or upgrade |
| --- | --- | --- | --- |
| Debian and Ubuntu | `pnpm package` | `target/release/bundle/deb` | `sudo apt install "./<filename>.deb"` |
| Arch Linux | `pnpm package --format arch` | `target/release/bundle/arch` | `sudo pacman -U "./<filename>.pkg.tar.zst"` |

In the output directory, run `sha256sum -c SHA256SUMS`. Quit the existing
app and use the exact filename in the install command. Updates are manual.
Build on the oldest target you intend to support and check the package on
each distribution. A newer build host can introduce newer library requirements.

Arch uses `makepkg` and `vercmp` from pacman. To reuse a verified Debian
build from the unchanged checkout, set `record` to the Debian run’s
`package.json` path and run
`pnpm package --format arch --from-deb "$record" --prepare-only`.
Copy the generated `PKGBUILD` and `bytebite-code.tar` from the Arch output
directory to a clean Arch build directory. Run
`makepkg --nodeps --cleanbuild --nosign` there as a regular user. Return
the package to the original Arch output directory and run
`node scripts/arch-package.mjs --verify` from the repository root with
GNU tar, zstd and `vercmp` on PATH. This checks all six payload files and
the package metadata. Packaging does not publish a release.

### Linux capabilities

These results cover Linux x86_64. The [verification record](#linux-verification)
identifies the tested builds and which checks used isolated user spaces.

| Capability | Status | Evidence or limit |
| --- | --- | --- |
| Start, reopen and hand off to the running app | Works | X11 activation and private history reopen passed. Native Wayland launch and close passed under Sway. |
| History ownership and recovery | Works | H4 rejected a second writer and recovered the store after a forced exit on Debian. |
| Provider lifecycle | Works | Scripted Codex streamed output, requested approval and stopped. Quit cleaned up a detached descendant. |
| Window and layout | Limited | Size and panel widths restore. The compositor controls placement. Closing the last window quits the app. |
| Workspace changes | Works | The Debian test exercised Git changes and the X11 clipboard. |
| Remote access | Limited | A paired phone sent a follow-up and started a separate Session on a running Linux host with Codex. See [device coverage](plans/remote-access.md#evidence-so-far). |
| Local packages | Limited | Debian and Ubuntu use a `.deb`. Arch uses a `.pkg.tar.zst`. Updates are manual. Installed upgrades remain unverified. |
| Desktop integration | Unverified | Check notification delivery, idle inhibition, assistive technology and hardware rendering on a physical desktop. |

### Linux desktop behavior

- The native frame owns move, resize and minimize. Closing the last window
  quits and asks before interrupting work. Use minimize to keep work going.
  The desktop has no macOS-style background window or app badge.
- Transparency offers the Windows levels. A Wayland compositor with
  `ext-background-effect-v1`, such as KWin, blurs the desktop behind the window
  and each level lets about five eighths of its named amount through. Elsewhere the desktop
  stays sharp and a quarter shows. X11 needs a running compositor. The app
  checks for blur when it starts.
- A second launch uses the desktop session bus to show the first window.
  Remote access on either the host or the desktop client also needs an
  unlocked Secret Service keyring such as GNOME Keyring or KWallet. Local
  Sessions work without a keyring.
- Provider discovery reads the login shell’s PATH. A remote terminal runs
  the host’s login shell from `$SHELL`, falling back to `/bin/sh`. WebKitGTK
  media playback depends on the installed GStreamer codecs.
- Linux runs one subreaper per owned process tree, with startup gated by
  the durable record. Losing the host closes its control channel. The supervisor stops
  descendants and recovery checks process identity before taking action.
  A simultaneous loss of the supervisor can leave detached descendants.
- The app caps itself and its WebKit processes at two glibc memory arenas.
  A `MALLOC_ARENA_MAX` set by the user wins. Agents, terminals, editors and
  browsers started from the app do not inherit the app's own limit. See the
  [memory measurements](#linux-memory-2026-12-27).
- The app uses GTK for plain text, GIO for system file handling, the desktop
  notification service for alerts and logind for idle inhibition. Delivery
  and inhibition depend on desktop policy. Linked HTML opens as a file link
  until isolation for embedded HTML is verified on WebKitGTK.
- For X11 native checks use `wmctrl`, `x11-utils`, `xdotool` and `xclip`,
  a window manager and an isolated desktop bus. Run `pnpm native:build`, then
  a focused scripted case such as `pnpm test:native --built --case C1-stream`.
  The X11 automation is separate from ordinary use.

### Linux verification

On 2026-12-27 the `d1084b52` Debian 13 x86_64 desktop ran in Xvfb with
WebKitGTK 2.52.6. A macOS arm64 client and a phone-sized Chromium client
shared the Linux host. Session controls, file transfer, shell reattachment
and revocation passed. The WebKitGTK browser also retained sign-in across
a reload. See [the paired run](plans/remote-access.md#evidence-so-far).

On 2026-12-26 the x86_64 Linux acceptance build based on `d9469ef1`
with the port changes passed scripted Codex streaming, approval, Stop,
shutdown with a detached grandchild, window quit, close confirmation,
layout restoration, workspace changes and history ownership (H4) on
Debian 13, WebKitGTK 2.52.6, Xvfb and Xfwm. Window placement belongs to
the compositor. The layout check verified restored dimensions and pane
sizes. The workspace check exercised the X11 clipboard and Git. H4
included a refused second writer and recovery after a killed host.

The integrated desktop and launcher from the local packages were byte-for-byte
identical across formats. The package managers resolved the dependencies in
Ubuntu 24.04.5, Ubuntu 26.04.1 and Arch Linux (2026.12.01 bootstrap) simulations.
On those three user spaces and Debian 13 the application opened natively in
headless Sway with Xwayland disabled, rendered the welcome screen and closed.
On Xvfb it handed off a second launch, closed and reopened the private store.
The acceptance build also passed C1-stream and C4 in all three isolated user
spaces. These checks shared the host kernel and used virtual displays.
The isolated Arch accessibility bus was unavailable.

The isolated runs used scripted providers. A separate [phone test](plans/remote-access.md#evidence-so-far)
used the packaged Linux desktop at `03d98075` with an existing Codex login.
Fresh provider sign-in and installed upgrades still need separate checks.

### Linux memory, 2026-12-27

Release measurement builds on `be7cb4d0`, Arch-based CachyOS, WebKitGTK
2.54.6, NVIDIA 620.85 and headless KWin at 1920 × 1080 and 60 Hz. Each run
used a copy of an existing history, opened eight Sessions and scrolled each
one for three seconds. Values are private memory of the host, page and
network processes in MiB, two runs each.

| Build | At start | After use | CPU for the work | Frame p95 |
| --- | ---: | ---: | ---: | ---: |
| No arena limit | 396 / 394 | 495 / 504 | 7.6 / 7.8 s | 17 ms |
| Two arenas | 348 / 347 | 446 / 431 | 8.2 / 7.8 s | 17 ms |
| Two arenas, `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` | 290 / 287 | 376 / 370 | 9.4 / 9.2 s | 17 ms |

- An empty WebKitGTK window on the same machine holds about 210 MiB of
  anonymous memory, about 130 of it the NVIDIA GL driver in two processes.
- The shared-memory transport keeps that driver out of the host. It costs
  about 1 ms of CPU per frame, so it is not the default. Other GPUs and
  higher refresh rates are unmeasured.
- Rejected: `WEBKIT_DISABLE_DMABUF_RENDERER=1` saved the most but hid the
  WebGL scenes and raised scroll p95 to 25 ms. A 600 MiB WebKit memory limit
  freed 7% of the page process and slowed opening a Session from 144 to
  184 ms. A smaller JavaScript heap, fewer painting threads and
  `malloc_trim` made no measurable difference.
- Five more rounds over the same eight Sessions left the live JavaScript heap
  at 35 to 39 MiB.

### Checking a Linux change

1. For a shared change, run the [focused checks](testing.md#select-checks-by-change-impact)
   and exercise the affected flow. For process ownership, include
   `cargo test -p bytebite-code-runtime --test linux_owned_processes`.
2. For native behavior, record the distro, display server, compositor and
   WebKitGTK version. Check the affected window behavior under X11 and
   Wayland separately. Exercise Stop and Quit with scripted work.
3. For packaging, verify the [local package](#local-linux-packages) on each
   affected distribution. Check a clean install and an upgrade with a
   disposable profile. Reopen a saved Session and verify launcher discovery.
4. For Remote, use the [isolated two-desktop test](../packaging/remote/README.md#verify-the-integrated-application).
   Record the desktop and web revisions separately. The gateway can run
   after logout, but the Linux workspace needs an awake computer, a graphical
   session and the running app.
