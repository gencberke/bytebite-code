<p align="center">
  <img src="apps/desktop/src-tauri/icons/icon.png" width="84" alt="">
</p>

<h1 align="center">ByteBite Code</h1>

<p align="center">
  A desktop workspace for coding agents. Pick a project, run a session, and review the diff alongside the conversation.
</p>

<p align="center">
  <a href="#install-bytebite-code">Install</a> ·
  <a href="docs/platforms.md#rust-desktop-candidate">Rust candidate</a> ·
  <a href="#your-first-session">First session</a> ·
  <a href="#find-your-way-around">Code map</a> ·
  <a href="https://github.com/gencberke/bytebite-code/issues/new/choose">Give feedback</a> ·
  <a href="LICENSE">MIT</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/new-session-dark.png">
  <img src="docs/images/new-session-light.png" alt="ByteBite Code with projects and open sessions in the sidebar and the new session composer on the main branch of ledger-api." width="100%">
</picture>

## Install ByteBite Code

Download the [latest Stable release](https://github.com/gencberke/bytebite-code/releases/latest)
or choose a Beta marked **Pre-release** in [Releases](https://github.com/gencberke/bytebite-code/releases).
Compare the download's SHA-256 with the matching checksum file. Quit an existing
copy before a manual install.

| System | First installation from a published release |
| --- | --- |
| macOS on Apple silicon | Extract `ByteBite-Code-macos-arm64.app.tar.gz` and move ByteBite Code to Applications. |
| Windows 11 x64 (experimental) | Run `ByteBite-Code-windows-x64-setup.exe` for your user. WebView2 setup may need internet access. |
| Debian 13 and Ubuntu 24.04 or newer, x86_64 (experimental) | Run `sudo apt install ./ByteBite-Code-linux-x64.deb`. In-app updates require a graphical polkit agent and `pkexec`. |
| Arch Linux x86_64 (experimental) | On an up-to-date system, run `sudo pacman -U ./ByteBite-Code-linux-x64.pkg.tar.zst`. In-app updates use pacman, `pkexec` and a graphical polkit agent. |

The app verifies signed updates. On Arch the `.updater.sig` file is for ByteBite Code. Pacman uses its own signature policy. The preview lacks Apple notarization and Windows Authenticode, so Gatekeeper or SmartScreen may warn or block launch. Use only the official release files. Choose **Settings → General → App updates** for Stable or Beta. The app checks at startup and every six hours. Finish active work before choosing **Update & restart** in the updates menu.

ByteBite Code works with **Codex, Claude Code, Antigravity and OpenCode** through their local command-line tools. Bring your own provider account. Each session keeps its own provider, conversation and work history.

- **Work in parallel.** Open sessions in tabs and use a separate Git worktree when two tasks need to edit the same project.
- **Stay in control.** Queue a follow-up, respond to approval requests, or stop a running task. Available controls depend on the provider.
- **Review the work.** Open the Changes panel beside the conversation to inspect staged, unstaged and untracked files. Follow delegated work in the Subagents panel.

<details>
<summary><strong>Preview the Changes panel</strong></summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/changes-dark.png">
  <img src="docs/images/changes-light.png" alt="A session beside the Changes panel with a staged edit, an unstaged deletion and a new file." width="100%">
</picture>

</details>

<details>
<summary><strong>See a task passed from Codex to Claude Code</strong></summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/delegation-dark.png">
  <img src="docs/images/delegation-light.png" alt="A Codex session in the macOS app showing the result of a file edit delegated to Claude Code." width="100%">
</picture>

Captured in the macOS app with scripted providers. The other screenshots use sample projects from the [desktop gallery](apps/desktop/src/components/app-shell/app-shell.fixture.tsx).

</details>

## Connect another device

[Remote access](docs/remote-access.md) is optional. Leave the host running, sign in
on both devices and approve a pairing on the host. Choose the computer below the
New Session composer or use the same workspace in a mobile browser. A terminal
runs as the host user. Grant it only to a device you control.

## Build from source

**Working on the Rust desktop?** Use the [`rust` branch](https://github.com/gencberke/bytebite-code/tree/rust)
and [GPUI build and test instructions](docs/platforms.md#rust-desktop-candidate)
for macOS, Windows and Linux. The 0.5.0 candidate uses a separate application
and data directory. Keep your installed copy for daily work.

The instructions below run the Tauri desktop from `main`. On either branch,
`pnpm dev` opens Tauri.

For Windows, follow [Building on Windows](docs/platforms.md#building-on-windows).
For Linux x86_64, follow [Building on Linux](docs/platforms.md#building-on-linux). Locally built packages use manual updates. To enable in-app updates, install an official release once.
For macOS, use the steps below. Installed builds need no development toolchain.

## Run on macOS

Use Git, Xcode, [rustup](https://rustup.rs/), Node.js and pnpm. The tested setup is Apple silicon, Node.js 26.9.0 and pnpm 12.18.0. Rustup reads the [pinned Rust toolchain](rust-toolchain.toml) on the first build.

Clone this repository using the **Code** button on GitHub. In the project root, run the following commands.

```sh
pnpm install --frozen-lockfile
pnpm dev
```

The first launch compiles the Rust engine and opens the desktop app. The development build uses its own data directory, separate from the installed application.

**Just exploring?** After installing dependencies, run `pnpm --dir apps/desktop fixtures` to browse the interface with sample data and no provider account.

## Your first session

1. Install and sign in to one supported CLI in your terminal. In ByteBite Code, check its status under **Settings → Providers**.
2. Choose **New session** and select a folder you trust. Start with a disposable Git project. Choose a model and review its permission mode before sending anything.
3. Try “Find the entry point and explain how to run the tests. Leave the files unchanged.” Then ask for a small edit and open **Changes** to inspect it.

Session history is stored locally. Your chosen provider can receive prompts and project context, use your quota, run commands and change files. **OpenCode defaults to Full access; choose Manual when you want permission prompts.**

## Give feedback

**Update failed or history looks missing?** Keep your project and app data
intact. If the app opens, check the version and channel under **Settings →
General → App updates**. Check whether you opened a development build with
a separate store. Avoid deleting data, restoring over the current store or
downgrading. An older build may be unable to read migrated history.

[Search existing reports](https://github.com/gencberke/bytebite-code/issues)
or [open an issue](https://github.com/gencberke/bytebite-code/issues/new/choose) with the task you were trying to finish, where you got stuck and what you expected. A redacted screenshot helps. Remove private code, account details, local paths and secrets before posting.

For update problems include the OS, previous and target versions, channel,
failure step and whether the app still launches. Keep databases, transcripts
and raw logs private. For security concerns use the [security policy](SECURITY.md).

## Find your way around

| If you want to… | Start here |
| --- | --- |
| Work on the Rust desktop | [GPUI window](apps/native/src) · [Client](crates/bytebite-code-native-client/src) · [Ownership](docs/reference/native-rust-ownership.md) |
| Change a Tauri screen or component | [React screens](apps/desktop/src/screens) · [UI components](apps/desktop/src/components) |
| Follow a Tauri command to Rust | [Desktop connection](apps/desktop/src/real-source) → [Tauri host](apps/desktop/src-tauri/src) → [Engine](crates/bytebite-code-engine/src) |
| Understand a provider | [Provider interface](crates/bytebite-code-provider) · [Adapter boundaries](docs/architecture.md) |
| Inspect the data shared with the UI | [Rust contracts](crates/bytebite-code-contracts/src) · [Generated TypeScript](apps/desktop/src/generated/contracts.ts) |
| Reproduce a bug or propose a change | [Contributing](CONTRIBUTING.md) · [Tests](tests) · [Documentation map](docs/README.md) |

## License and credits

ByteBite Code is available under the [MIT License](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.md) for adapted materials, sources and licenses.
