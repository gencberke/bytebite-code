# Platforms

What ByteBite Code does on each operating system, and the only home of that
fact. A capability is **works**, **limited** (how), **unavailable** (why) or
**unverified**. Evidence never transfers between platforms or between builds:
a cell describes the build named under it.

macOS is the platform the owner works on. Windows is being built in the
[Windows phase](plans/windows-phase.md) and has no package yet. Linux is not
built or checked.

## Capability by platform

Windows cells describe a development build (`pnpm dev`) of the
`windows-phase-w0` branch on Windows 11 x64, 2026-12-15, and where a cell
says "built app", the acceptance build of that branch driven by the native
runner with scripted providers. Nothing here is from an installed Windows
build, because none exists, and no real provider has run a Turn on Windows.

| Capability | macOS | Windows | Windows slice |
| --- | --- | --- | --- |
| Build, quick check and development app | Works | Works: the workspace compiles and lints, the development app opens in WebView2 with the system title bar. See [the quick check on Windows](#the-quick-check-on-windows) for what it leaves out. | W0 |
| History kept across restarts, one owner per store | Works | Works in the development build: the store opens, a second owner is refused and the lock is released by close or a kill. | W1 |
| Opening the app again shows the running window | Works | Limited: a second launch hands over to the first and ends; that the first window comes to the front was not checked. | W1 |
| Private app files | Works (owner-only mode bits) | Works by location: app data and temporary files lie under the user's profile, which other users cannot read. No mode bits are set. | W1 |
| Local error log | Works | Works: errors are written and read back across a restart. | W1 |
| Finding an installed provider | Works | Limited: PATH, then the profile's install folders and the npm folder; `<name>.exe` before a `<name>.cmd` shim. An npm shim is resolved to what it runs: a native executable, or a Node script, which is then started as `node.exe` on the script, never the shim or `cmd.exe`. The script is the executable the app shows and stores, as on macOS. Without Node.js the check says so. Checked on one machine with Claude Code 2.1.346 and Codex 0.177.4 from npm: Codex was found, its version read, npm recognized as its installer, and `codex app-server` answered `initialize` and ended with its input. No Codex sign-in or Turn has run. | W2, W3 |
| Provider update notice and update | Works | Limited: an npm install is recognized, its installed and latest versions are read, and the update is started as `node.exe` on npm's own script. Seen for the installed Claude Code on one machine; no update was run. Other package managers get a manual command; a native installer's install shows no notice. | W2 |
| Starting a provider (a Session's Turns, provider checks, sign-in, installers) | Works | Limited: owned provider processes exist and their tests pass on Windows (the start waits for its record, descendants are owned, nothing survives a crash of the owner, leftovers are ended at the next start), and `claude.exe --version` ran through them. The Claude adapter's tests run Turns, approvals, questions, steering and the agent endpoint against a scripted provider on Windows. No Turn with a real provider and no real sign-in has run; the other adapters are untested there. In the built app with scripted providers: Claude's 14 cases (Turns, approvals, questions, Skills, subagents, a background task's continuation, hosted tools) and Codex's setup, streaming, approval, file change, question, background task, failure and subagent cases pass. | W2, W3 |
| Ending a provider | Asked through closed input, then a terminate signal, then ended | Limited: asked only through closed input and the bounded wait, then the whole job is ended. Windows has no request to end for a process without a window, and a runtime dropped uncleaned (a Quit cut short) is ended at once. | W2 |
| A browser or editor a provider opens itself | Not owned: it outlives the provider | Unverified, expected wrong: Windows starts such a program from the provider's own process, so it would belong to the provider's job and end with it, a sign-in's browser included, unless an already running browser takes the request. | W3 |
| Agent endpoint (Session tools, delegated tasks) | Works | Limited: the check of which process holds a connection works, and the engine's tests of Session tools and delegated tasks pass on Windows with it. No real provider has called the endpoint. A rejected request with a large body can reach the caller as a reset connection instead of the refusal. A process of the same user that can open the provider's process may be able to pass the connection check with a stolen token; macOS has no such path. | W2, W3 |
| Usage of a running provider (CPU, memory) | Works | Limited: CPU time and private committed memory are read for each provider's processes; not seen in the window. The app's own row counts the app process only, without its WebView2 processes. No thermal state. | W2 |
| Paths shown and stored | Works | Works in the built app for a provider's file change: no `\\?\` spelling is stored, shown or passed on, a path inside the workspace is matched without regard to letter case and shown with `/`, and a file at a Windows absolute path is named by its file name. Limited: a Markdown link or image whose target is `C:\...` is not recognized as a file, and a side panel tab at such a path is kept across restarts. | W3, W4 |
| Turn Changes | Works | Unavailable: Turn checkpoints need pinned workspace access. Each Turn records that its workspace is unsupported, not that capture failed; the transcript shows no Turn Changes. | W4 |
| Workspace Changes panel | Works | Unavailable: the panel says "Workspace changes are not available on Windows yet." with nothing to retry. Seen in the built app. | W4 |
| Files browser | Works | Unavailable. | W4 |
| Branch list, switching and creating a branch | Works | Unavailable. Whether a draft still shows its current branch name was not checked. | W4 |
| Session worktrees | Works | Unavailable: New session offers no New worktree (seen in the built app), and the engine refuses a worktree choice with "Worktrees are not available on Windows yet." | W4 |
| External links and editor links | Works | Unverified in the app, written and tested in source: web links open through the shell's open of the validated http(s) address; VS Code and Cursor open at the line and column from their install folder or a PATH entry (a `.cmd` launcher is read, never run, for the editor's own executable), started detached with no inherited handles. The System editor, the default setting, is not available yet and says to choose VS Code or Cursor. Not run against a real browser or editor. | W3, W5 |
| Notifications and the app badge | Works from an installed build | Unavailable. | W5 |
| Keep awake while work runs | Works | Unverified in the app, written and tested in source: a system-required power request with the same rules as macOS; the display may sleep. Checked through the API's results; `powercfg /requests` needs an administrator and was not read. | W5 |
| Closing the last window | Hides the window while work continues, by preference | Confirms when work is live, otherwise shuts down, as the [spec](specs/window-close-and-quit.md) says for a platform without a background surface. Not exercised on Windows. | W5 |
| Window frame and translucency | Approved design | Unverified: the system title bar is shown and the approved frame is not compared in WebView2. | W5 |
| Package and installer | Signed `ByteBite Code.app` | Unavailable: `pnpm package` builds on macOS only. | W6 |
| Antigravity and OpenCode | Works | Unverified: whether their CLIs exist for Windows is not established. | W7 |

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
  Codex suites; cases that hide, restore or quit the window, read process
  facts with macOS tools or need a symlink do not run there yet. The
  [plan](plans/windows-phase.md#progress) holds the per-suite state.

## Building on Windows

Prerequisites, once per machine:

- Visual Studio 2022 Build Tools with the "Desktop development with C++"
  workload (MSVC and the Windows 11 SDK). Tauri supports only the MSVC target.
- `rustup` with `x86_64-pc-windows-msvc` as the default host. The pinned
  toolchain in `rust-toolchain.toml` then installs itself.
- Node and pnpm as on macOS; Git for Windows. WebView2 ships with Windows 11.

The checkout must have LF line endings, which `.gitattributes` sets for a new
clone. A checkout made before that file existed keeps CRLF files until it is
checked out again. The [development commands](README.md#development-commands)
are the same on both platforms; `pnpm package` is macOS only for now. `node scripts/build-windows-icon.mjs` regenerates
`icons/icon.ico` from the tracked `icon.png` on any platform.

`cargo check --target aarch64-apple-darwin -p <crate>` on a Windows machine
type-checks the macOS variant of a crate without a C build dependency
(contracts, queue, provider, runtime, checkpoint, ACP, agent endpoint). It
cannot check the engine, the adapters' tests or the desktop host, which build
SQLite, and it runs nothing: macOS behavior is verified only on macOS.
