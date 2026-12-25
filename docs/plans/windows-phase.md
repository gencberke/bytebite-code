# Windows phase

Status: active. The owner started the phase on 2026-12-14
([D-86](../decisions.md#d-86-windows-is-a-separate-phase-on-the-same-codebase))
as unattended work on a Windows 11 machine, with leave to install the compiler
and what the build needs. Work is on the branch `windows-phase-w0`, cut from
`main` `4d74d7f9` and pushed to the remote on the owner's word on 2026-12-15;
[progress](#progress) says what it holds.
Written 2026-12-13 from `main` `9d7bbbbb`. Everything under "proposed" is
still a recommendation: starting the work accepted none of the
[owner decisions](#owner-decisions) but the first. [GEN-330](https://linear.app/gencberke/issue/GEN-330) tracks integration with
ByteBite Code 0.2.20. [GEN-37](https://linear.app/gencberke/issue/GEN-37)
records the former macOS-only process ownership limitation.

This is a phase plan, larger than a package plan: it holds the rules for
maintaining several platforms, the slices, the probes and the owner decisions.
Each slice becomes a package issue, and a risky slice gets its own plan.

## Goal and user outcome

A person installs ByteBite Code on Windows from one installer and does the same
daily work as on macOS: start a Session, watch a Turn, answer Requests, stop,
quit and find the history after a restart. Each capability works on Windows or
says it is unavailable there. From then on the same codebase serves both
platforms, and a change made on one does not silently break the other.

Done when:

- (a) An installed Windows build passes the Windows acceptance list with Codex
  and Claude Code, on evidence recorded for that build.
- (b) One tag yields a macOS package and a Windows package from the same commit.
- (c) The platform rules below are in their permanent homes and checks enforce
  the mechanical ones.
- (d) The platform table states each capability's Windows state and matches
  the app.

**Scope:** Windows 11 on x64, the four providers (each works or is reported
unavailable), packaging, the checks and rules that keep macOS and Windows
together.
**Not in scope:** Linux (kept possible, not built), Windows on ARM, the
Microsoft Store, an in-app updater (separate [distribution work](../workflows/release.md#signed-app-updates)),
providers hosted in WSL, any change to macOS behavior.

**Completion owner:** unassigned until the phase starts. **Dependencies:** none
on M3. [Stabilization](../roadmap.md#stabilization-before-m3) keeps its order
and its claim on `main`; see [Working on two machines](#working-on-two-machines).
**Path owners:** none until the phase starts; each slice then names its seam
files. **Checks:** each slice selects by impact under [testing](../testing.md):
`pnpm check --quick` on both platforms for shared code, the Windows engine
suites for seams 1 to 11, native cases for visible or lifecycle changes. This
draft grants no test budget, live run or push.

## Where the code stands

Read from source at `9d7bbbbb`. No workspace crate was compiled on Windows
(see [Measured on Windows](#measured-on-windows)), so "does not compile" below
is read from the gates, not reported by a compiler.

| Part                     | On Windows today                                                                                                                                                                                                                                                    | Evidence                                                                                         |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| UI                       | Modifier keys and font fallbacks already branch by platform. The window frame assumes macOS traffic lights. 15 places in 11 files split or join paths on `/`. Rendering was never tried in WebView2.                                                                | `src/lib/platform-keys.ts`, `components/app-shell/window-controls-inset.tsx`, `tauri.conf.json`  |
| Contracts                | Platform-neutral.                                                                                                                                                                                                                                                   | `sphyrna-contracts`                                                                              |
| Tauri host               | Written to compile elsewhere, with stubs: links and editor links return "supported on macOS", notifications are `Unavailable`, keep awake is a no-op. No `icons/icon.ico`, no `windows_subsystem`, no single-instance guard. Data lives under `app_local_data_dir`. | `external_link.rs`, `editor.rs`, `notifications.rs`, `keep_awake.rs`, `main.rs`                  |
| Owned provider processes | Every spawn returns "supported only on macOS". The macOS implementation is a private launchd job, a kernel coalition, Unix sockets and a launcher binary.                                                                                                           | `sphyrna-runtime/src/lib.rs` (`mod mac`, `mod unsupported`)                                      |
| Provider executables     | Searches `HOME`, `/opt/homebrew/bin`, `/usr/local/bin` for a name without extension. Install and update detection knows brew, mise, npm and pnpm by POSIX paths.                                                                                                    | `executable_search.rs`, `provider_installation.rs`                                               |
| Workspace and Git        | Turn Changes, Session worktrees, branch switching, workspace Changes and the Files browser are compiled out or return `Unsupported`.                                                                                                                                | `sphyrna-checkpoint/src/lib.rs`                                                                  |
| Engine                   | Uses unix-only checkpoint items without a gate, so it does not compile.                                                                                                                                                                                             | `sphyrna-engine/src/lib.rs` (`turn_checkpoint_store`), `turn_changes.rs`, `session_worktrees.rs` |
| History store            | The ownership lock returns "not supported on this platform", so history does not open.                                                                                                                                                                              | `sphyrna-engine/src/history_store.rs` (`lock_owner`)                                             |
| Agent endpoint           | Transport is portable (HTTP on `127.0.0.1`). The check of which process holds a connection is macOS-only.                                                                                                                                                           | `sphyrna-agent-endpoint`, `sphyrna-runtime/src/connection_owner.rs`                              |
| Scripts                  | PATH joined with `:`, `pnpm` spawned without a shell, executable names without `.exe`, `TMPDIR`. `pnpm package` throws off macOS. The agent guard hook line is POSIX shell, so the guard is silently off. No `win32` branch anywhere.                               | `scripts/*.mjs`, `.claude/settings.json`                                                         |
| Tests                    | About half of the Rust integration test files are gated to macOS or Unix; scripted peers and many tests use `/bin/sh`, `/bin/sleep`, `python3`, `ps`. About half of the native cases call macOS tools (Swift helpers, `pbcopy`, `pmset`, `launchctl`).              | `crates/*/tests`, `tests/native`                                                                 |

### Measured on Windows

Windows 11 Pro 26300, Git 2.53.0.windows.3, Node 24.15, WebView2 159.

- `cargo check --workspace` stops in `windows-sys` (no `dlltool.exe`) and
  `libsqlite3-sys` (no `gcc.exe`) before any workspace crate: the machine has
  the GNU Rust host and no MSVC Build Tools. Tauri supports only the MSVC
  target ([prerequisites](https://v2.tauri.app/start/prerequisites/)).
- `tauri-build` 2.7.4 falls back to `icons/icon.ico`; the repo has none.
  `titleBarStyle` is documented as macOS-only in `tauri-utils`.
- Git for Windows honors the hardening strings as written:
  `core.hooksPath=/dev/null` disabled a hook that ran in the control;
  `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM=/dev/null` left only the
  repository config; `core.excludesfile` and `core.attributesfile=/dev/null`
  and `GIT_CEILING_DIRECTORIES=/` were accepted.
- Claude Code 2.1.346 from npm is `%APPDATA%\npm\claude.cmd`, a batch shim that
  runs `node_modules\@anthropic-ai\claude-code\bin\claude.exe`. Beside it sits
  an extensionless `claude` shell script, which today's search would pick and
  Windows cannot execute. `HOME` is unset; `.codex` and `.claude` are under
  `%USERPROFILE%`.
- The checkout has CRLF line endings (`core.autocrlf=true`, no
  `.gitattributes`). Developer Mode is off, so creating a symlink needs
  elevation.
- A Git read that ignores system and global configuration, as the hardened
  reads do, sees 1458 of this checkout's 1470 tracked files as modified
  against a fresh index; with the normal configuration it sees none.
  `core.autocrlf=true` comes from Git for Windows' system configuration.
  Measured with Git commands, not through the engine.
- `@wdio/tauri-service` 1.5.1 lists Windows with the `embedded` driver the
  native runner already uses. Not run.

Vendor documentation states native Windows support for
[Codex](https://developers.openai.com/codex/windows) and
[Claude Code](https://code.claude.com/docs/en/setup). Antigravity and OpenCode
on Windows are not verified.

## Maintaining several platforms

[Platform maintenance](../workflows/platform-maintenance.md) governs current
work. The proposals below record the initial design and remain subject to
that policy. Crate and executable names in the original baseline and progress
records predate the rename from `sphyrna-*` to `bytebite-code-*` (D-84).

### One codebase, one version

One repository, one `main`, one version and one tag. A platform package is a
build output of a commit; it is never a branch, a fork or a second source
tree. [Long-lived side branches](../working-agreement.md#git) stay ruled out:
`main` moves too fast for a platform branch to survive.

### Support levels

| Level         | Meaning                                                                                                                                       | Proposed                          |
| ------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------- |
| Daily         | The owner works on it. Full checks, including native acceptance. A defect blocks a release.                                                   | macOS                             |
| Supported     | Compiles and passes the deterministic checks on every integration. Has an acceptance list that runs per release candidate. Its package ships. | Windows, at the end of this phase |
| Kept possible | Not built and not checked. Shared code must not make it harder.                                                                               | Linux                             |

The owner moves a platform between levels. Evidence never transfers between
platforms, as it never transfers between builds.

### Platform seams

A platform seam is a named place where behavior differs by operating system.
The rule: conditional compilation, `std::os::*`, `libc`, operating system
APIs and absolute system paths appear only inside a seam. Everything else is
platform-neutral.

Each seam has one interface that states behavior and guarantees in terms no
platform owns ("every descendant is owned", not "coalition" or "Job Object"),
one file per platform (`macos.rs`, `windows.rs`, later `linux.rs`; `unix.rs`
where two share code) and a typed "unavailable" result where a platform has no
implementation. Platform crates are target-specific dependencies; `libc`
moves under `cfg(unix)`.

| #   | Seam                                                                                     | Today                                                         | Windows, proposed mechanism                                                                       |
| --- | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| 1   | Owned process tree: spawn, identity, members, stop, crash cleanup, launch gate           | `sphyrna-runtime` `mod mac`                                   | A Job Object per runtime; see [slice W2](#w2-owned-provider-processes)                            |
| 2   | Process usage                                                                            | `process_usage.rs`                                            | Job accounting, process times and memory counters                                                 |
| 3   | Connection owner                                                                         | `connection_owner.rs`                                         | The TCP table's owning process, accepted when it is a member of the runtime's job                 |
| 4   | Provider executable and PATH                                                             | `executable_search.rs`, `shell_path.rs`                       | `PATHEXT`-aware search; a shim resolves to its real executable; no login-shell PATH needed        |
| 5   | Provider install and update detection                                                    | `provider_installation.rs`                                    | npm and native installers first; others report "update manually"                                  |
| 6   | Starting helper processes (Git, editors, openers)                                        | `Command::new` in 22 source files, test modules included      | One constructor that hides console windows and never goes through `cmd.exe`                       |
| 7   | Store ownership lock                                                                     | `history_store.rs`                                            | An exclusive byte-range lock on a handle children do not inherit                                  |
| 8   | Pinned workspace access: no-follow opens, folder identity                                | checkpoint, `cfg(unix)` modules                               | Open handles that pin a folder, file identity from the volume; see [W4](#w4-workspace-and-git)    |
| 9   | Git invocation                                                                           | `git_process.rs`, `git_read.rs`, `read_context.rs`            | Same hardening strings (measured); working directory, line endings and tree stop differ           |
| 10  | Path spelling and display                                                                | `path_spelling.rs`, contracts, UI                             | Case-insensitive resolution; no `\\?\` prefix leaves the engine; workspace-relative paths use `/` |
| 11  | Private files                                                                            | `local_errors.rs`, `provider_profiles.rs`, `session_title.rs` | The profile's own access control; no mode bits                                                    |
| 12  | Open a link or an editor                                                                 | `external_link.rs`, `editor.rs`                               | Shell open; the editors' real executables                                                         |
| 13  | Notifications and badge                                                                  | `notifications.rs` (`NotificationSink`)                       | Toasts from an installed build, with activation; taskbar overlay                                  |
| 14  | Keep awake                                                                               | `keep_awake.rs`                                               | A power request                                                                                   |
| 15  | Window: frame, material, close and quit, single instance                                 | `window_appearance.rs`, `window_close.rs`, `tauri.conf.json`  | Owner decisions; see [W5](#w5-host-and-appearance)                                                |
| 16  | Package and its contract                                                                 | `scripts/package.mjs`                                         | An installer and a Windows file allowlist                                                         |
| 17  | Test drivers: quit, window visibility, clipboard, liveness, a child that refuses to stop | `tests/native`, `sphyrna-provider-test-support`               | One driver interface per action                                                                   |

Seam 1 already has this shape: `mod mac` and `mod unsupported` expose the same
`Job` methods. Windows work is therefore mostly additive. Where a seam must
first be cut out of shared code, that cut is a separate commit that changes no
macOS behavior and is verified on macOS before it lands.

### Honest capabilities

A capability a platform lacks is reported through the contracts as unavailable
with a reason, and the UI presents it as it presents a provider that lacks a
capability. `WorkspaceChangesData::Unavailable` is the existing pattern.
Error strings such as "currently supported on macOS" are replaced by it.

### The platform table

One table of capability by platform: works, limited (how), unavailable (why)
or unverified. It becomes `docs/platforms.md` when slice W0 starts and is the
only home of that fact. Release notes quote its changes.

### Checks that keep it true

| When                                    | Check                                                                                                                                                                                 | Cost                                                      |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| Before a commit, on any machine         | Seam confinement: an extension of `pnpm check:rust-boundaries` that rejects platform conditionals outside the seam list. A lint that rejects POSIX tools in tests outside seam tests. | Seconds                                                   |
| Before a commit, on the Mac             | Compile and lint the engine crates for the Windows target. Feasibility is probe P5.                                                                                                   | Minutes, if feasible                                      |
| On integration                          | A Windows job in GitHub Actions: compile, clippy, engine suites with scripted peers, UI tests. Latest push only. Both platforms on a tag.                                             | Runner minutes; the repository is private, see decision 8 |
| Per release candidate, on each platform | The deterministic native cases and the acceptance list against the installed build.                                                                                                   | A person or an agent at that machine                      |

A red Windows job does not stop macOS work. It blocks a release tag and
further changes to the seam that broke. The session that broke it fixes it
when still active; otherwise it is filed.

### Done, with two platforms

- A platform-neutral change is done as today, plus a green Windows job.
- A change inside a seam, or a new seam, implements every Daily and Supported
  platform, or the platform table says unavailable or limited with a reason
  and an issue.
- Visible work is compared in each platform's webview before a release:
  WebKit on macOS, WebView2 on Windows.
- New behavior tests are platform-neutral: scripted peers sleep and spawn
  children in Rust. Tests of one platform's mechanism sit with its seam.

### What each later change pays

| Kind of change                     | Extra cost                                                |
| ---------------------------------- | --------------------------------------------------------- |
| Platform-neutral engine or UI work | None beyond runner time                                   |
| Seam change                        | One implementation per Daily or Supported platform        |
| Visible change                     | One more comparison per platform at the release candidate |
| Release                            | One acceptance list and one package per platform          |
| Toolchain or Tauri upgrade         | Verified on each platform                                 |

### Releases

`pnpm package` builds and verifies the package contract on the platform it
runs on. A release is one tag, each platform's verified package, a
`SHA256SUMS` file and the platform table's changes, attached to one GitHub
Release on the owner's word. Signing identities stay on the owner's machines;
the runners check and do not publish. While Windows is Supported and not
Daily, a version may ship for macOS alone, with Windows marked "not released
for this version".

### Working on two machines

Windows behavior can be verified only on Windows and macOS behavior only on
macOS. A Windows-phase change that touches shared code therefore reaches
`main` in one of two ways: through a short-lived branch that the runners build
on both platforms, or after a macOS session ran `pnpm check --quick` on it.
Either needs the owner's standing word to push phase branches, since pushing
is otherwise only when asked. A change confined to `windows.rs` files, Windows
script branches and Windows configuration cannot change the macOS build and
lands directly.

### Linux later

Kept cheap by three habits: seams are named by concept, shared Unix code stays
`cfg(unix)` rather than macOS-only, and seam interfaces promise behavior, not
a mechanism. The store lock and the checkpoint crate already carry Linux
branches. Linux would need seam 1 (control groups or a subreaper), the host
seams, a WebKitGTK visual pass and packaging. None of it is built or checked.

### Alternatives rejected

- **A Windows branch or fork.** It would drift within days and double every
  fix.
- **The engine in WSL.** Providers, repositories and paths would live in
  Linux; it is not a Windows app.
- **Plain child processes without ownership.** Quit awaiting owned runtimes,
  orphan cleanup and the agent endpoint's origin check all depend on it.

## Slices

Sizes are relative: S, M, L, XL. "macOS risk" is the chance of disturbing the
daily app.

| Slice | Outcome                                                                  | Size   | macOS risk |
| ----- | ------------------------------------------------------------------------ | ------ | ---------- |
| W0    | A Windows machine builds, checks and opens the app; the engine compiles  | M      | Low        |
| W1    | History persists; a second launch focuses the first                      | S      | None       |
| W2    | Provider processes are owned and always cleaned up                       | L      | Low        |
| W3    | First real Turns with Claude Code and Codex, proven by the native runner | M      | Low        |
| W4    | Workspace and Git capabilities                                           | XL     | Medium     |
| W5    | Host capabilities and appearance                                         | M to L | Low        |
| W6    | An installer and a release procedure                                     | M      | Low        |
| W7    | Remaining providers, test debt, rules moved to their homes               | L      | Low        |

Order: W0, W1, W2, W3. Then W4, W5 and W6 in any order; W7 last. A throwaway
unsigned installer is built at the end of W3 so packaging problems appear
early. That build is the first usable one: Sessions that persist with Claude
Code and Codex, and everything else honestly unavailable.

### W0: development and compile

- Prerequisites written down: MSVC Build Tools, the pinned Rust toolchain for
  the MSVC target, Node and pnpm, Git long paths.
- `.gitattributes` with `* text=auto eol=lf`; the format, contract and docs
  checks pass on a Windows checkout.
- Scripts: `path.delimiter`, a `pnpm` spawn that works with shims, `.exe`
  names, a temp folder mechanism that does not rely on `TMPDIR`, a hook line
  that runs without a POSIX shell.
- `icons/icon.ico` from the icon build; `windows_subsystem`.
- The engine compiles: the checkpoint-backed capabilities sit behind seam 8
  and report unavailable; `sphyrna-scripted-opencode` drops its Unix-only call.
- The seam confinement check, the platform table and the Windows runner job.

Acceptance: `pnpm check --quick --all` runs on Windows with every exclusion
named; `pnpm dev` opens a window that states what is unavailable;
`pnpm check --quick --all` on macOS is unchanged.

### W1: durable store and single instance

The store lock (seam 7), private files (seam 11) and a single-instance guard:
on Windows a second launch is a second process, which would otherwise meet
"History is already open". Acceptance: history survives a restart and a kill;
two launches show one window; the store suites run on Windows.

### W2: owned provider processes

The guarantees are those in [architecture](../architecture.md): the record is
committed before the provider can execute; cleanup removes a record only after
confirmed cleanup and its failure blocks new work; a job is asked to end before
it is ended; startup reaps what a crash left; an identity survives PID reuse.

| Guarantee                    | macOS                                           | Windows, proposed                                                           |
| ---------------------------- | ----------------------------------------------- | --------------------------------------------------------------------------- |
| Every descendant is owned    | Coalition inherited from a launchd job          | Job Object; children cannot break away                                      |
| Cannot run before its record | Launcher handshake over a private socket        | Born inside the job or created suspended, then released; no launcher binary |
| Survives PID reuse           | Unique id, pid version, boot UUID               | PID with creation time                                                      |
| Nothing outlives a crash     | Reaped at next start                            | The kernel ends the job when the app's handle closes; next start verifies   |
| Asked before ended           | Input closed, SIGTERM, then stop and kill sweep | Input closed, bounded wait, then the job is terminated at once              |
| Transport                    | Unix sockets with peer credentials              | Anonymous pipes                                                             |

Also here: seams 2 to 6, environment names compared without case, and Windows
twins of the kill-sweep and orphan tests with a liveness helper that needs no
`ps`. Acceptance: the scripted engine suites for one provider pass; no process
remains after Stop, Quit, or killing the app.

### W3: first Turns and the native runner

The native runner starts, drives and quits the Windows app (seam 17, first
actions only). Claude Code and Codex: checks, sign-in, models, a Turn with
file work, approvals, Stop, restart and continue. Deterministic cases first,
then live cases under the standing permission in
[D-63](../decisions.md#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission).
The window uses the system frame until the [Windows frame](windows-frame.md) lands. External links
(seam 12) come here because sign-in needs them.

### W4: workspace and Git

The largest and least certain slice, and decision 2. If ported, in this order:
Files browser and workspace Changes (read only), Turn Changes, branch
switching, Session worktrees. Known Windows differences to design for:

- Holding a folder handle open appears to prevent renaming it or its
  ancestors, which would pin a workspace more simply than on Unix. Probe P13.
  A library such as `cap-std` may supply descriptor-relative access; it is a
  dependency with weight and the owner's choice.
- The hardened Git reads ignore system and global configuration, and Git for
  Windows sets `core.autocrlf` there. Nearly every file of a CRLF checkout
  then reads as modified ([measured](#measured-on-windows)), so seam 9 must
  carry the user's line-ending settings into those reads. Probe P6 settles
  which ones.
- A running process locks its working folder, so deleting a workspace or
  worktree under a live runtime fails. Probe P10.
- No executable bit; symlinks need privilege; paths are case-insensitive and
  limited to 260 characters unless long paths are on; reserved names exist.

### W5: host and appearance

Notifications with activation and a taskbar overlay, keep awake, editor links,
close and quit on every path (the close button, Alt+F4, the end of the
Windows session) per the
[window close spec](../specs/window-close-and-quit.md), which already says a
platform without a background surface confirms or shuts down. Then the window
frame and material (decisions 3 and 4), scrollbars, fonts, dropped
attachments, and a comparison of every approved composite in WebView2.

### W6: package and release

`tauri.windows.conf.json`, a per-user installer that needs no administrator,
the WebView2 bootstrap, the Windows package contract in `pnpm package` (file
allowlist, no test hooks or acceptance code, version, signature when there is
one), `SHA256SUMS` and the release procedure. Acceptance runs against the
installed build.

### W7: remaining providers, test debt, closeout

Antigravity and OpenCode work or are reported unavailable. Each gated test
file is classified: platform-neutral (ungate and fix), macOS mechanism (stays),
or needs a Windows twin. The remaining native cases are ported through the
driver interface. The rules move to their homes
([What moves where](#what-moves-where)) and this plan is archived.

## Probes

Cheap experiments that can change the plan. Run P1 to P4 before W2 is sized.

| #   | Question                                                                                                                                                                                                                                                                                                               | Changes              |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------- |
| P1  | Do `claude.exe` and `codex.exe` run inside a Job Object that forbids breakaway, including Codex's own Windows sandbox and a browser a provider opens?                                                                                                                                                                  | W2                   |
| P2  | Does closing input end each provider cleanly, and what is lost when the job is terminated?                                                                                                                                                                                                                             | W2 stop mapping      |
| P3  | Is `codex app-server --stdio` the same protocol on Windows, and what do its sandbox modes ask for?                                                                                                                                                                                                                     | W3                   |
| P4  | Claude Code's `stream-json` on Windows: path forms in events, JSON arguments passed without `cmd.exe`                                                                                                                                                                                                                  | W3, seam 10          |
| P5  | Can the Mac compile the engine crates for a Windows target? Measured the other way: a Windows machine type-checks the macOS target for crates without a C build (contracts, queue, provider, runtime, checkpoint, ACP, agent endpoint) and cannot for the engine, the adapters' tests or the host, which build SQLite. | The pre-commit check |
| P6  | Hardened Git reads show phantom modifications in a CRLF checkout (measured). Which line-ending settings must they carry over, and do the engine's own reads agree? Answered below.                                                                                                                                     | W4, seam 9           |
| P7  | One native case end to end through the embedded driver in WebView2                                                                                                                                                                                                                                                     | W3                   |
| P8  | The window frame options, as pictures                                                                                                                                                                                                                                                                                  | Decision 3           |
| P9  | Runner minutes per Windows job with a cache, and current private-repository pricing                                                                                                                                                                                                                                    | Decision 8           |
| P10 | Deleting a workspace or worktree while a runtime works in it. Answered below.                                                                                                                                                                                                                                          | W4, Session deletion |
| P11 | Do `agy` and `opencode` exist for Windows and speak ACP over stdio?                                                                                                                                                                                                                                                    | W7                   |
| P12 | Toasts from a development build and from an installed build; activation                                                                                                                                                                                                                                                | W5                   |
| P13 | Does an open folder handle pin the folder and its ancestors against rename? Answered below.                                                                                                                                                                                                                            | W4 design            |

### Answers for the workspace slice (P6, P10, P13)

Measured on Windows 11 with Git 2.53 for Windows, with Git and Win32 calls
in temporary folders, not through the engine.

**P6, line endings and the hardened reads.**

- Only `core.autocrlf` has to come from the user's configuration, and only
  for a repository without line-ending attributes; with `text=auto`,
  `eol=lf` or `eol=crlf` attributes the hardened answer already equals the
  user's. The Changes read already copies it; the phantom rows come from
  entries whose stat data is stale, so they flicker rather than stay.
- Reading configuration values runs nothing from it (tested with a
  configuration full of program settings). Values that are safe to carry:
  `core.autocrlf`, `core.eol`, `core.safecrlf`, `core.longpaths`,
  `core.ignorecase`, `core.symlinks`, `core.filemode`, `safe.directory`.
  Never carried: anything that names a program.
- Two faults block workspace Changes on Windows whatever is carried. The
  read refuses any repository when a filter driver is configured anywhere,
  and a stock Git for Windows configures `filter.lfs` for the whole
  system; the same holds on a Mac after `git lfs install`. And a read fails
  on anything Git writes to its error stream, while `git diff` warns "LF
  will be replaced by CRLF" as soon as an agent writes an LF line into a
  CRLF checkout; `-c core.safecrlf=false` removes the warning and leaves
  the counts as they were.
- Also on Windows: a path over 260 characters is left out with a warning
  unless `core.longpaths=true` is forced; the hardened reads lose the
  user's global `safe.directory` entries, which work when passed as `-c`.
- The private Git directory can be built without the symlink privilege:
  junctions for `refs` and `info`, a copy of `packed-refs`.
- Turn capture hashes raw bytes. In an `autocrlf` checkout without
  attributes every text file then differs from its LF blob, which inflates
  counts and cost; hashing through Git's built-in conversion under a
  private configuration is the candidate fix (read from the code, not run).

**P10, a folder in use.** A process whose current directory is the folder,
or that holds any file open below it, blocks renaming the folder and every
ancestor. Deleting such a folder is destructive: the recursive delete
removes the contents and then fails, leaving the empty folder.
`git worktree remove` drops its registration and deletes the files before
it fails, and `--force` then answers that it is not a working tree. Once
the processes are gone everything succeeds at once, with no retry. So a
workspace or worktree is removed only after its runtime's job is empty,
and "in use" can be asked without side effects by renaming the folder to a
sibling name and back. `session_worktrees.rs` starts the removal right
after the deletion is committed; nothing was seen waiting for the
runtime (read, not run).

**P13, pinning by handle.** A directory handle opened without delete
sharing pins the folder more strongly than Unix does: while it is open
nobody can rename, move, delete or replace the folder or any ancestor, so a
path names the pinned folder for as long as the handle lives. It does not
protect what is inside: a folder inside can still be swapped for a
junction, and a relative open follows a junction in a middle component, so
reads walk one component at a time and refuse reparse points. Relative
opens refuse `..`. With delete sharing the folder can be renamed and the
handle follows it, as on Unix, and a swap shows in the file identity.
`windows-sys`, already a dependency, has every call needed.

**Design these answers support.** Seam 8: a pin per operation without
delete sharing, compared with the Session's remembered folder identity (a
volume serial and a 128-bit file id, so the engine's two-number identity
widens), Git started at the pinned path, files read by a per-component
relative walk. The user cannot rename the project folder or a parent
during an operation; a running provider already blocks that during a Turn.
Seam 9: one Git constructor without a console window and inside a job,
`core.safecrlf=false` and `core.longpaths=true` on reads, the user's
`safe.directory` passed on, and the filter refusal narrowed to the paths
that really use a configured filter. Order by least new mechanism: Files
browser, workspace Changes, Turn Changes, branch switching, Session
worktrees. `object_store.rs` is not called by the engine and stays
unsupported.

**For the owner in W4:** Windows cannot ask a windowless Git to stop
gently. A checkout or worktree command that runs past its limit either
runs to its end or is ended and its `index.lock` reported.

Not measured: Explorer's own dialogs, the standard library's recursive
delete itself, ReFS, network and OneDrive folders, real symbolic links,
and what narrowing the filter refusal and forcing `core.safecrlf` change
on macOS.

## Risks

1. **Ownership cannot be matched.** A provider that needs to break away from
   its job would force a weaker guarantee. P1 answers it.
2. **Pinned workspace access is expensive on Windows.** W4 may be cut to
   "unavailable" for a first release (decision 2).
3. **Upkeep slows the macOS course.** Contained by the support levels and the
   rule that a red Windows job does not stop macOS work; measured by P9.
4. **A seam cut regresses macOS.** Additive first; a cut is its own
   behavior-neutral commit verified on macOS.
5. **Windows file semantics**: locked files and folders, line endings, long
   paths, case. P6 and P10.
6. **Unsigned packages.** SmartScreen warns on a download, and Smart App
   Control on Windows 11 blocks unsigned apps
   ([signing](https://v2.tauri.app/distribute/sign/windows/)). Decision 7.
7. **Test debt.** Without W7 Windows would ship with little evidence.
8. **Provider differences.** Paths in events, sandbox prompts, missing CLIs.
   P3, P4, P11.
9. **Two machines.** Without push authority for phase branches every shared
   change waits for a manual hand-over (decision 9).

## Owner decisions

Recommendation first. None blocks this draft; decisions 1 and 2 block sizing.

| #   | Question                                                                                          | Recommendation                                                                                                        |
| --- | ------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| 1   | When does the phase start, and may the probes run earlier?                                        | Run the probes when convenient: they change nothing in the repository. Start W0 on its own word.                      |
| 2   | Does the first Windows release include workspace and Git capabilities?                            | No. Ship W3's build for the owner's use, then do W4. The phase is not done until W4 is delivered or deliberately cut. |
| 3   | Window frame: the system title bar, or a frame the app draws                                      | Decided, owner 2026-12-25: the app draws it. See the [Windows frame](windows-frame.md).                               |
| 4   | Translucency on Windows                                                                           | Unavailable in the first release; the setting says so.                                                                |
| 5   | Windows versions                                                                                  | Windows 11 on x64. Windows 10 untested; ARM not built.                                                                |
| 6   | Closing the last window                                                                           | As the spec already says: confirm or shut down. No tray icon.                                                         |
| 7   | Distribution and signing: the repository is private, so only collaborators can download a Release | Unsigned while only the owner installs it; decide access and signing before a friend does.                            |
| 8   | Runners: GitHub Actions on the private repository, a public repository, self-hosted, or none      | GitHub Actions with the Windows job on the latest push and both platforms on tags, after P9 shows the cost.           |
| 9   | May Windows-phase sessions push short-lived branches without asking each time?                    | Yes, for branches named for a phase issue only.                                                                       |
| 10  | When do the seam and test rules bind macOS sessions?                                              | At W0, not before, so the current course is undisturbed. Until then more macOS-only tests accrue.                     |
| 11  | New dependencies                                                                                  | The `windows` crate, a single-instance plugin and a toast mechanism, each confirmed in its slice.                     |

## What moves where

On acceptance of the rules, and again at closeout:

| Fact                                                                 | Home                                                                   |
| -------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| Supported platforms and levels                                       | [Product](../product.md), a decision                                   |
| Seam rule and seam list                                              | [Architecture](../architecture.md), with its planned structure changes |
| Platform-neutral tests; evidence does not transfer between platforms | [Testing](../testing.md)                                               |
| Two-machine hand-over, push authority                                | [Working agreement](../working-agreement.md#git)                       |
| Capability by platform                                               | `docs/platforms.md`                                                    |
| Windows prerequisites and commands                                   | The [map](../README.md)                                                |
| New terms                                                            | [Glossary](../glossary.md)                                             |
| The milestone and one package issue per slice                        | Linear                                                                 |

## Progress

State of the branch `windows-phase-w0` on 2026-12-15: W0 to W3 and three of
the five parts of W4 are committed and pushed; the worktree is
`../sphyrna-w0` on the Windows machine. Nothing here was run on macOS: every change to
shared code is unverified there, and the branch must pass
`pnpm check --quick --all` on the Mac before it merges.

| Slice | Item                                                                                                   | State                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ----- | ------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| W0    | Prerequisites                                                                                          | Installed on the Windows machine and written in [platforms](../platforms.md#building-on-windows).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| W0    | Line endings                                                                                           | Done. A fresh checkout is LF; the format and documentation checks pass on it. A checkout made earlier keeps CRLF until it is checked out again.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| W0    | Scripts and the agent guard                                                                            | Done. The guard runs under Git sh, PowerShell and `cmd`, and reads PowerShell commands.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| W0    | Icon and `windows_subsystem`                                                                           | Done.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| W0    | The workspace compiles                                                                                 | Done: `cargo clippy --workspace --all-targets --all-features` passes on Windows.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| W0    | Seam check and platform table                                                                          | Done: `pnpm check:platform-seams` and [platforms](../platforms.md). The check is not part of `pnpm check` until decision 10 is made.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| W0    | Windows runner job                                                                                     | Not started: it costs runner minutes (decision 8).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| W0    | Acceptance                                                                                             | Met in part. `pnpm check --quick --all` passes all 15 steps on Windows, with what it leaves out named below. The development app opened through `tauri dev`; `pnpm dev` and what the window states as unavailable were not looked at. macOS: not run.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| W1    | Local error log                                                                                        | Fixed: its lock failed on Windows, so no error was ever written there.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| W1    | Store lock                                                                                             | Done. The development app opened its store with it, and its test passes on Windows: one owner, a refused second owner and hard-link alias, reopen after close.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| W1    | Single instance                                                                                        | Written with `tauri-plugin-single-instance`. A second process ended and one remained; whether the first window came to the front was not checked.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| W1    | Private files                                                                                          | No change: app data lies under the user's profile.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| W2    | Owned provider processes (seam 1)                                                                      | Done in `sphyrna-runtime/src/windows.rs` with 19 tests of real processes; reviewed independently and the findings fixed. Probe P1 with Claude Code: `claude.exe --version` and `--help` ran as job children with no breakaway; the only other member was the hidden console host.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| W2    | Provider executable search (seam 4)                                                                    | Written: `.exe` before a `.cmd` shim, an npm shim resolved to its real executable, no `\\?\` prefix in the result. Found the real Claude Code on the Windows machine.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| W2    | Connection owner (seam 3)                                                                              | Done: the TCP table names the process that opened a connection, and the root's descendants are walked by parent and creation time, with the bounds macOS uses. With it the engine's tests of the agent endpoint's gate, Session tools and delegated tasks run on Windows (350 engine unit tests, 204 before). Reviewed independently and the findings fixed; one limit stays open below.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| W2    | Process usage (seam 2)                                                                                 | Done for provider processes: CPU time and private committed memory of each owned job's members, and battery or mains. The app is read as its own process only; its WebView2 processes are not counted. Memory is the commit charge, which can read above what Task Manager shows by default. Reviewed independently and the findings fixed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| W2    | Sign-in without a POSIX shell                                                                          | Written: on Windows the sign-in command's two output streams share one pipe, so no shell joins them. Four tests with real processes (both streams in order, the failure line, cancel and the limit ending the whole job). No real sign-in ran.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| W2    | Install and update detection (seam 5)                                                                  | Written for npm: the global layout is recognized by the provider's own shim beside `node_modules`, and npm is started as `node.exe` on its entry script, never through its `.cmd` shim. On the Windows machine the installed Claude Code resolved as npm's with its installed and latest versions; no update was run. pnpm, bun and volta installs get a truthful manual command; the providers' native Windows installers and yarn are not recognized, which shows no update notice.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| W3    | The Claude adapter against the scripted provider                                                       | Done: a test stages a scripted provider through one description, a shell script on Unix and the peer itself with a sidecar on Windows, and the adapter's suites run on Windows: 106 tests of Turns, approvals, questions, steering, limit recovery, the agent endpoint and inherited environment pass. Five tests stay Unix-only because their script does what no Windows provider does (a re-pointed symlink, job control, a trapped SIGTERM). No product defect appeared. The generated Unix scripts were compared with the old texts and run under Git's `sh`; not run on macOS.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| W3    | The built app with scripted providers (native acceptance)                                              | Runs on Windows. Skeleton cases A2 and A5 pass. All 14 scripted Claude cases pass in the built app (Turns, approvals, questions, Skills, subagents, a background task's continuation, hosted tools). Scripted Codex: C1 to C5 and C9-subagents pass, 15 cases; C6 to C8 need the window, quit and notification behavior of W5 and the runner's window tool; Then history 11 of 11; foundation 6 of 8 (N4 fails, N7 unverified); continuation 7 of 8 (T5 unverified); projects 5 pass, PJ7 fails, 4 unverified at the native folder chooser as on macOS; paged history 12 of 14. Work modes not run: they need the hidden background window, and starting the app that way was refused to the agent by the permission system. The six failures are the product's and are listed below.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| W3    | Path spelling (seam 10)                                                                                | Done in the engine: `path_spelling` in the contracts crate owns the canonical path in the spelling the app stores, shows and passes on, and how a reported path is shown beside the workspace (case-insensitive on Windows, joined with `/`). Verified in the built app that no `\\?\` path is shown. The UI still took a file's name by splitting on `/`; its own concept for Windows absolute paths is in work. Sessions saved on Windows before this hold verbatim paths and read as changed folders; only test stores exist.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| W3    | A missing provider executable                                                                          | Fixed: where the start itself fails because the provider is not there, the check reports the provider as not available, as on macOS, instead of a failed start.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| W3    | Adapter suites on Windows                                                                              | Claude: 106 tests and sign-in. Codex: 149 tests over 13 targets, none ignored for a Windows difference. Unix-only with reasons in the seam list: crashed-host recovery (the Job Object leaves nothing to recover), the two-step runtime record, symlink cases, `discovery_lifecycle`. OpenCode and Antigravity not started.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| W3    | Starting an npm-installed Codex                                                                        | Done in source and checked by hand. A provider whose npm shim runs a Node script is found as that script and started as `node.exe` on it, the `node.exe` the shim would choose; Node is the job's root and `codex.exe` its child on the same pipes. T3 Code starts the same shim through `cmd.exe`. By hand with Codex 0.177.4, a fresh `CODEX_HOME` and no sign-in: the version through the owned probe, npm recognized as the installer, `codex app-server` answered `initialize` and ended with its input. Not run: a Turn, sign-in, Stop, an update, the agent endpoint with Node as root. Open: a profile's executable set to `codex.cmd` is still refused. An npm update replaces `codex.exe`, which Windows locks while it runs, so the update gate must end every runtime of that install first; unchecked.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| W3    | A real Turn with Claude Code                                                                           | Not run: the installed Claude Code is not signed in on the Windows machine. The existing live test (`live_claude_calls_capabilities_as_its_own_session_without_a_request`, Haiku 5.5 at medium, no window) compiles on Windows and is the first run to make once it is.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| W3    | Codex, OpenCode and Antigravity against their scripted providers                                       | Not started; their suites still stage shell scripts. Codex's scripted provider does not apply a sidecar yet.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| W2    | One constructor for helper processes (seam 6)                                                          | In source: `sphyrna-owned-process` is the app's one process constructor on Windows. A process it creates is in its Job Object from creation, inherits only its three standard handles, has no console window, is a `.exe` named by its full path, never runs through `cmd.exe`, and is resumed through the primary thread its creation returned. Needs Windows 10. Providers (with their probes, sign-ins and installers) and Git reads start through it; Git no longer uses the standard library's start, a thread snapshot of the system or a later job assignment. One limit fixed before creation bounds Git's run, and ending it and collecting its output take at most one second more. `git` is the first `git.exe` in an absolute PATH entry. The editor keeps its own detached start: it inherits no handle and runs outside every job so it outlives the app. A guard test fails when Git is started by an inheriting start. Test code still starts helpers with the standard library. Not reviewed independently.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| W4    | Saying what is unavailable                                                                             | Done and seen in the built app: the Changes panel says workspace changes are not available on Windows yet, New session offers no worktree, and a Turn records an unsupported workspace instead of a failed capture. Native cases N4 and PJ7 report unverified with that reason.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| W4    | Files browser and the pinned folder                                                                    | In source: `pinned_folder` in the checkpoint crate pins a workspace per read, walks one component at a time refusing reparse points, and identifies folders by volume and file id. Checkpoint (21) and engine `workspace_files` (10) tests pass on Windows, with the 100,001-entry folder run once. Not seen in the built app: the native Files case first waits on workspace Changes. Unverified: network drives, OneDrive, ReFS, FAT, real symbolic links. The Git marks read starts Git with the standard library and no window, ends only `git.exe` on a timeout and restricts no handles (seam 6, open). An absolute path whose letter case differs from the workspace's is answered as outside the workspace.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| W4    | Workspace Changes (read only)                                                                          | In source: the Changes read runs on pinned folders on Windows. Git runs in a Job Object ended on a timeout, with `core.safecrlf=false`, `core.longpaths=true` and the user's `core.autocrlf` carried. A system or global filter refuses the read only when a listed path requests it; macOS still refuses every definition (owner's choice whether macOS follows). A file whose size changed but whose converted content is equal is no longer an error on any platform. Checkpoint tests (27 unit, 15 shared with Unix, 9 Windows) and the engine's `workspace_changes` (1) and `workspace_files` (11) pass on Windows.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| W4    | Review of the Files browser                                                                            | Done once on `77c42a08`: no read left the workspace. Fixed with tests: `.git` reached by its 8.3 short name, a Git timeout that ended only the launcher, inherited `GIT_*` names in another letter case, an unbounded `packed-refs` copy, crash leftovers holding junctions into the repository. Fixed without a test (no such volume here): a mapped network drive, an empty FAT root folder. The listed folder is closed while Git runs; no test can pause Git there. Open: no explicit inherited-handle list (seam 6), `safe.directory` for the marks read, OneDrive placeholders read as special entries so a workspace under OneDrive is likely unavailable (unmeasured).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| All   | Outside assessment (Codex, GPT 6.3 Astra, high effort, read only, on `43606fbf` plus the Changes work) | Verdict: keep the structure, settle process creation, Git containment and operation lifetime before Turn Changes, branches and worktrees. Confirmed by reading and open: (1) Git's own status walk enters junctions, so names outside the workspace appear as unsupported rows and the walk can be large; a stamp taken before Git diffs a path does not prove Git read that file. (2) Git starts through the standard library: inheritable provider pipe ends can leak into it, the job is assigned after creation, and each start snapshots every thread of the system to resume one. (3) Deadlines start after the process is created and after the workspace is opened; waits after a kill and the untracked loop have none. (4) The crash sweep scans the whole temporary folder on the first read and trusts a name prefix and an age. (5) Files marks parse deletions under the Changes limit of 200 entries. Reported and not yet checked here: an update may run against a provider executable that is still running (owner's product choice on Windows); Changes trusts the saved path while Files binds the folder's identity (both platforms); 10 to 13 Git starts per Changes refresh; `packed-refs` copied per read; `owned_jobs` scans all jobs per lookup. Its order of work: one Windows process constructor for providers and Git (seam 6), then workspace identity and Git containment, then an operation barrier before any destructive Git, a Mac run, and measurements on a release build with large repositories. |
| W4    | Acting on the outside assessment                                                                       | (2) is settled by seam 6, reviewed independently with its gaps closed. (1) Junction containment is in source: an exclude pathspec does not stop Git entering a tracked folder replaced by a junction (measured), so on Windows Git runs `status --untracked-files=no` and the read lists untracked entries itself through pinned handles, asking `git check-ignore` once per nesting level; this costs one index listing and those queries more per read (debug build, 3,300 untracked files: 914 to 1,275 ms; no release build or large repository measured). Tried and taken back: holding a file open while Git diffs it, because an atomic save onto that file, or a rename of any folder above it, would fail at random while the panel refreshes. So a file swapped away and restored within one diff can feed that patch wrong content undetected; a swap still present when the diff ends is refused. (4) Private Git folders sit in one app-owned temporary folder, swept only there and only when no read holds them. (5) Files marks have no row cap. Still open: (3) deadlines measured from admission; the Changes read keeps the workspace root pinned while Git runs, so the project folder cannot be renamed during a read; a Git read can wait behind a slow provider creation inside its own limit; processes the web view or the shell's open create are outside the creation lock.                                                                                                                                   |
| W4    | Turn Changes                                                                                           | In source: Turn checkpoints are captured and compared on Windows by the same code as macOS, with the working tree read and listed through pinned handles, every Git process started through `sphyrna-owned-process` under the capture budget, and writes going only to the checkpoint store (a test compares every file under `.git` before and after). The root pin is held for one capture: at most the budget, 2 s before a Turn and 8 s after, plus one second. Checkpoint tests (24) and the engine's Turn Changes tests (8) pass on Windows. In the built app the native case `turn-changes` passes. Open fault: under `core.autocrlf=true` a converted text file never matches its index blob, so every capture stages and hashes all of them (50 files: 0.78 s on a debug build against the 2 s limit before a Turn) and each counts toward the 4096 changed-path limit; a checkout of ordinary size then records no Turn Changes. The fix is reuse keyed by a file's stamp rather than its index blob, not built. Also under conversion, the filter that drops clean imports after HEAD moved compares against HEAD and may keep imported files as Turn changes. A file held without sharing fails that capture. Worktrees, branch switching and checkpoints published into the repository stay unavailable.                                                                                                                                                                                                                    |
| W5    | Web links, editor links, keep awake                                                                    | In source with tests; no real browser or editor was started and `powercfg /requests` was not read. The System editor is not offered on Windows yet (owner's choice).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| All   | Independent review of the product changes, read as macOS compiles them                                 | Done once (through `fa8acde0`); it found a Unix-only test that would not have compiled on macOS and three smaller faults, fixed in `fe364fc6`. The Files browser change is not reviewed. Open from it: a workspace on a mapped network or `subst` drive is stored under its share or target path, so a provider naming the drive letter is shown with its whole path.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

What a Windows run leaves out is listed by reason in
`scripts/platform-seam-list.mjs`: 54 Rust files hold tests for one platform
family, most of them because they start a provider (W2, W3) or need pinned
workspace access (W4).

Compiling and tests ran at the lowest priority on one core, because the
owner was using the machine. One test,
`measured_send_and_stop_record_locks_commits_and_events`, failed once under
that load and passed on every later run: its scripted runtime ends without
a Turn end, and the engine's late "failed" commit can land between the two
readings the test compares. It is unchanged.

Open questions from the review of the owned process tree:

- A browser or editor a provider opens itself is started from the
  provider's process on Windows, so it would join the job and be ended with
  it: a sign-in would close the user's browser when it finishes. Not run,
  because the probe opens a browser. Proposed: the app opens the sign-in
  address itself and the provider is told not to (W3). This extends probe
  P1 and risk 1.
- Any process of the same user, the provider included, can open the named
  job and change its limits. The job is not a boundary against the
  provider, as the coalition is not on macOS.
- The agent endpoint's check of which process holds a connection is weaker
  on Windows than on macOS, by the review's reading of Win32 and not by a
  run: a process of the same user that can open the provider's process can
  start a connector with the provider as its recorded parent, or duplicate
  the provider's open socket, and then pass the check with a stolen token.
  The check still keeps out other users and sandboxed or low-integrity
  processes. Hardening the provider process's access list is possible and
  needs its own compatibility check. The owner decides whether this limit
  is acceptable for a personal app.
- An update replaces the provider's executable, which Windows keeps locked
  while any process from that install runs. Whether the update gate ends
  every runtime of that install first was not checked.

The earlier Windows acceptance runner, before GEN-336:

- WebView2's embedded driver reads a stale element as an empty value
  without an error. The runner confirms each element read and click on
  Windows so the lookup is repeated as on macOS
  (`tests/native/webview2-stale-elements.mjs`). The lasting fix is in the
  WebDriver plugin, by treating a script that threw as an error.
- Hiding, restoring and quitting from the menu are not driven on Windows.
  The host window's state is read through user32; hiding it does not hide
  the page (below), so the cases built on a hidden window are unverified
  there, as are Codex's C6 to C8.
- The runner still says "native WebKit".

Findings in the earlier build. For history and Copy, see GEN-333 below.

- A 200 KB message of one paragraph blocks the page for about 25 seconds
  when its Session opens (history-traversal). The time is Markdown's GFM
  autolink pass: outside the app, in the same JavaScript engine,
  `remark-parse` takes 0.4 s on that text and 20 s with `remark-gfm`.
  Whether macOS's engine is as slow was not measured; the cost is in the
  algorithm. Candidates: no autolink pass above a size, or parsing off the
  main thread.
- Copy puts CR LF line ends on the clipboard, because the web view
  converts lone LF when it writes text (large-content expects the exact
  bytes). Either the host writes the clipboard itself or Windows line ends
  are the Windows behavior: the owner's choice.
- Capabilities of W4 read as failures or offers: the Changes panel says
  "Workspace previews require Unix file APIs" with Retry (N4), and the
  workspace menu offers "New worktree", which then fails on Send (PJ7).
- An idle provider keeps its workspace as its working folder, so the folder
  cannot be removed while the app runs (PJ6, and P10 above).
- Hiding the host window does not hide the WebView2 page: it stays
  "visible" and keeps drawing frames (N7). W5 decides whether a hidden
  window should stop its page.
- Every console provider has a `conhost.exe` in its job, which the Codex
  adapter records as an owned child. It ends with the job.

Windows differences found by the tests and not fixed:

- The agent endpoint answers a refused request and closes while a large
  body is still unread. Windows then resets the connection and the client
  loses the 401. The fix is a bounded graceful close in the listener; its
  test is gated on Windows with that reason (W3).
- A running provider keeps its workspace folder open, so deleting the
  folder fails on Windows (probe P10 answered for a plain child process;
  W4, Session deletion).
- Every Turn on Windows shows Turn Changes as "capture failed", because the
  engine drops the reason the checkpoint store gives for not opening. It
  should answer that the workspace is unsupported (W4).
- A helper the app starts with the standard library's process start
  inherits every inheritable handle open at that moment, among them the
  pipe ends of a provider being created. A long-lived helper then holds
  that provider's output open after the provider ends. Seen in the
  adapter tests, where it timed out 13 cases until the test's own sleeper
  was started without inherited handles. The fix is seam 6, one helper
  constructor that lists its handles; it should not wait for W5.
  Fixed for the app's own starts by seam 6; test code still starts
  helpers with the standard library.

Limits found while building:

- Windows has no request to end a windowless process short of ending it. On
  Windows "asked before ended" is therefore closed input and the bounded wait,
  then the job ends; there is no second, gentler step as on macOS.
- Linux: `cargo clippy --target x86_64-unknown-linux-gnu -p sphyrna-checkpoint`
  fails on an unnecessary cast in `repository_identity.rs`. It predates this
  branch and is untouched.

### Windows branch switching on December 16 (GEN-331)

The local Windows branch now has four of the five W4 capabilities. The
assembled app passed `branch-switching`, `workspace-files`, `workspace-changes`
and `turn-changes` with a scripted provider. The branch case used a real
repository and verified HEAD, file contents, creation and refusal over a
local edit. Session worktrees remain unavailable.

Files and Changes count queue time in their deadlines. A switch claims
the checkout, waits for blocking reads to close and refuses if they do
not drain in 15 seconds. Windows Git can write through a junction. A real
checkout reproduced this before the changed-path check and refused after it.
The check does not prevent an external replacement after the final probe.
Git writing past two minutes reports interruption and keeps its claim
until the Windows job empties. Closing the job no longer kills a writer.
The guard is in memory and does not carry over to a new app process.

### Windows Session worktrees on December 16 (GEN-332)

All five W4 capabilities now have Windows implementations. In the assembled
app PJ7 started scripted Codex in a new and an existing worktree, checked
the working directories and main branch, kept one folder by default and
removed the other after showing the loss count. Its branch stayed.
Engine coverage includes Stop, recovery, provider changes while provisioning
and waiting for readers. Live providers and a real Mac run remain unverified.

An isolated forced Git removal followed a junction and deleted the outside
test file. A separate locked-file regression lost the checkout marker
before Git reported failure. Windows now refuses deletion when the scan
finds reparse points or a conflicting open handle, even in ignored folders.
This can keep a worktree containing pnpm junctions. A large tree may exceed
the scan budget. The checks cannot prevent changes made by another process
after the final scan. See [Session worktrees](../specs/session-worktrees.md#removal-and-windows-file-access).

### Windows history, Session controls and packaging on December 16 (GEN-333)

The 0.2.20 acceptance build passed `history-traversal` after the plain
paragraph renderer learned to strip a continuation tab and accept emoji.
The stored and copied text stays unchanged. `large-content` checked exact
clipboard text including mixed line endings. C7 confirmed Cancel and Quit
during a scripted Turn. AG1 and AG2 passed with the staged Antigravity
provider. See [platforms](../platforms.md#capability-by-platform) for limits.

OpenCode passive checks and usage reads share one neutral project directory.
On Windows it belongs to the current account and grants access only to that
account. Tests covered a restart, a usage refresh, an ordinary directory
without that protection and a junction. The eight scripted adapter suites
passed 119 tests across OpenCode and Antigravity. Six live tests stayed
disabled. The OpenCode child test checks the parent process ID reported
by Windows. No signed-in CLI was used.

The release checkpoint library read an isolated 100,000-file repository
at one and four concurrent readers, clean and with one edit, with one and
50,001 packed refs. Files root listing and Git marks took 200–306 ms.
A single Changes result took 3.3–4.3 s. Four simultaneous Changes reads
all hit the five-second Git subprocess deadline. Each batch released the
root handle by the time it returned, verified by opening it with delete
access. These are library timings, excluding rendering and IPC.

### Windows 0.2.21 on December 17 (GEN-336)

Integrated `4850d9e3`. See [platforms](../platforms.md#capability-by-platform)
for archive, progress and scripted provider checks. C6 verified shutdown
of both provider children and survival of an unrelated process. T5 verified
the Windows job ended work on host loss before restart, a second store
remained usable and the interrupted Session resumed on a new runtime.
N4 covered two Sessions in a shared Project. N7 checked that WebView2 stops
drawing while minimized and resumes after restoration. C8 ran with recorded
delivery, including activating the waiting Session without answering it.

A separate release-library run on a linked worktree with 100,000 empty
ignored files under `target/` reported a clean preview in 144 ms. Removal
finished in 22.8 s and left no worktree folder. No provider held it open.

The native fixture collector records Windows junction names and never copies
their targets. The app uses its normal system frame. Windows has no Dock or
application-menu Quit, so those macOS interactions remain platform-specific.

## Next step

In order:

1. Reduce the cost of converted checkouts. The Windows integration now
   counts exact LF-to-CRLF conversions separately from the 4,096 changed
   paths. The 4,200-file regression detects an edit even when its size and
   write time are restored. A file stamp alone cannot prove equality. Each
   capture still reads and hashes converted files within its byte and time
   limits. Measure before adding any reuse of verified content.
2. When live runs are authorized, check removal with an idle provider
   holding the worktree open. Keep the folder on a sharing violation.
3. Trace Git starts and first visible row in the app. Investigate four
   simultaneous Changes reads on the 100,000-file fixture without relaxing
   the safety limits.
4. Verify the [Windows installer](../workflows/release.md#build-by-target)
   and notifications on an authorized clean profile. Check the remaining
   W5 window and taskbar behavior and compare the frame in WebView2.
5. Check the remaining native picker and physical-input cases and review the
   platform-specific test inventory before closing W7.

Not started and waiting on the owner: a real Turn with Claude Code or Codex
needs the installed CLI signed in (also answers probe P2).

The owner:

- A run of the branch on the Mac before it merges and, better, before items
  2 and 5 add more shared-code change: nothing has been compiled there. The
  edits that change behavior on macOS, beyond moved code, are named in the
  commit messages of `4c79c22b`, `a12bf598` and the Turn Changes commit.
- Decisions 2 and 8 to 11 below (9: this branch was pushed once on the owner's word,
  which is not yet a standing answer; 11 covers what was added: `windows-sys` in the engine, runtime,
  checkpoint and desktop host, `tauri-plugin-single-instance`, and the new
  workspace crate `bytebite-code-owned-process`).
- Product choices found on the way: whether a provider update waits for that
  provider's running processes to exit on Windows; whether a workspace under
  OneDrive must work (its placeholder folders read as links today); the
  System editor on Windows; clipboard text with CR LF; whether macOS takes
  the narrower filter refusal and `core.safecrlf=false`.

## Implementation review

- **State:** review required for the guard fixes and for everything outside
  the three reviewed parts; no blocking findings in the store lock and the
  single-instance guard.
- **Session worktrees review, 2026-12-16:** Independent read-only Opus
  5.5 review of GEN-332 on `e8ce2e5c`. Junction handling stays conservative
  after the forced-removal experiment above. Reads use the canonical
  Session binding. External replacements after a scan remain a risk.
  Review required for the later delete-access checks, private Git folder
  check and holding the removal claim for late Git exit.
- **Branch switching review, 2026-12-16:** Independent Opus 5.5 review
  of the GEN-331 changes over `f369cf00`, read-only. The checkout job
  originally killed a writer when the app quit. Fixed and covered by a
  child surviving supervisor handle closure. Corrected the Windows grace
  description and refusal mapping. If Windows cannot confirm job exit
  the claim stays held. The fixes and the changed-path check still need
  independent review. No macOS run.
- **Earlier review:** 2026-12-14, an independent strict-review subagent of the
  Windows phase's lead session (Claude Code, Opus 5.5 at high effort),
  read-only, against the dirty tree of `windows-phase-w0` on `ff0c4064`.
  Scope: the agent guard on Windows, the store ownership lock, the
  single-instance guard. It ran the guard's tests and about 75 hand-written
  inputs through the real guard, and read the Tauri, single-instance plugin
  and SQLite sources; it ran no Rust and nothing on macOS.
  - Guard: four confirmed defects, all fixed afterwards with a test each that
    fails without its fix: a Bash call on Windows passed unread when
    `shell-quote` was not installed; `$out = git stash` hid the command;
    `Pop-Location` was not followed; text written and a link's target were
    taken for written paths. No regression of the macOS behavior was found.
    The fixes are not reviewed.
  - Store lock: sound. The locked byte lies beyond every byte SQLite locks
    or stores, the handle is not inherited, and the lock covers the file, so
    a hard-link alias conflicts.
  - Single instance: sound. The second process ends while plugins load,
    before the store opens; the development and the installed app have
    separate identities.
    A second review on the same day, by another strict-review subagent of the
    same session, read the Windows owned process tree and the executable
    search (`sphyrna-runtime`, dirty tree on `ace47f42`) against the seven
    guarantees of slice W2, with the tokio, mio and `windows-sys` sources; it
    ran nothing. It found ownership, the launch gate, identity, reap, the
    pipes, the command line and the environment sound, and the macOS paths of
    the shared files unchanged. Fixed afterwards, each with a test that fails
    without its fix unless noted: verbatim `\\?\` paths reached the provider
    as its working folder and directory variable; cleanup could be confirmed
    before every member had ended (the retry itself has no failing-first
    test); a batch file named with a trailing dot or space passed the
    refusal; an empty PATH entry searched the app's working folder; withheld
    variables compared with case; the launch-gate test could pass without
    proving anything; a wait blocked an async worker (no test); the job's id
    was not unique. The fixes are not reviewed.
    A third review, on 2026-12-15 by another strict-review subagent of the
    same session, read the Windows connection owner and process usage
    (commit `b2244ea4`) and the engine's connection holder for tests; it ran
    nothing. It found no way in the source for a process outside the root's
    tree to be accepted, the readings attributed to the right job, and the
    job registry free of lock and lifetime faults. Fixed afterwards: equal
    creation times are accepted at both comparisons (measured: creation
    times and connection timestamps are precise 100 ns values on the Windows
    machine, so the case is theoretical); the table read is bounded by its
    own buffer; rows without an owner or not established are passed over;
    the bounds tests of the shared walk run on every platform; the decision
    is tested with made-up rows and times; a dual-stack client is tested
    (Windows lists it as an IPv4 connection); the CPU reading has a lower
    bound; a member that ends during a pass counts as unread, as on macOS;
    the holder's accept in the engine's tests is bounded. Not fixed: the
    same-user limit named under the open questions above, and a test of it.
    The fixes are not reviewed.
    Later on 2026-12-15, four more reads, each by a separate reviewer that
    ran nothing: the six product commits through `fa8acde0` as macOS
    compiles them (one Unix-only test that would not have built, three
    smaller faults; fixed in `fe364fc6`); the Files browser `77c42a08`
    (no read left the workspace; eight faults fixed in `4c79c22b`); the
    process constructor `da7201f4` (no defect in production paths; gaps
    closed in `9ef45a21`); and an outside assessment of the whole structure
    by Codex with GPT 6.3 Astra, recorded in the Progress table. Not
    reviewed: the junction containment `a12bf598` and Turn Changes.
- **Open findings:** none filed, because Linear was unreachable. Recorded
  here instead: (1) settled by seam 6: every process the app starts on
  Windows has no console window; a release build is still to be looked at. (2) A second launch during the first
  one's shutdown ends silently and shows nothing; accepted. (3) An elevated
  and a normal copy do not see each other; the store lock still refuses the
  second. (4) Outside the plan's rules a determined agent can evade the
  guard, as on macOS; it is a seat belt.
