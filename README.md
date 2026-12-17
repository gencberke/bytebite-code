<p align="center">
  <img src="apps/desktop/src-tauri/icons/icon.png" width="84" alt="">
</p>

<h1 align="center">ByteBite Code</h1>

<p align="center">
  A desktop workspace for coding agents. Pick a project, run a session, and review the diff alongside the conversation.
</p>

<p align="center">
  <a href="#run-on-macos">Run on macOS</a> ·
  <a href="#your-first-session">First session</a> ·
  <a href="#find-your-way-around">Code map</a> ·
  <a href="https://github.com/gencberke/bytebite-code/issues/new/choose">Give feedback</a> ·
  <a href="LICENSE">MIT</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/new-session-dark.png">
  <img src="docs/images/new-session-light.png" alt="ByteBite Code with projects and open sessions in the sidebar and the new session composer on the main branch of ledger-api." width="100%">
</picture>

**Early preview** · Look for a published Stable build in [Releases](https://github.com/gencberke/bytebite-code/releases). Until one is published, use the [macOS source instructions](#run-on-macos).

| System | First installation from a published release |
| --- | --- |
| macOS on Apple silicon | Extract `ByteBite-Code-macos-arm64.app.tar.gz` and move ByteBite Code to Applications. |
| Windows 11 x64 (experimental) | Run `ByteBite-Code-windows-x64-setup.exe` for your user. WebView2 setup may need internet access. |

The app verifies signed updates. The preview lacks Apple notarization and Windows Authenticode, so Gatekeeper or SmartScreen may warn or block launch. Use only the official release files. Choose **Settings → General → App updates** for Stable or Beta. The app checks at startup and every six hours. Finish active work before choosing **Update & restart** in the updates menu.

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

[Open an issue](https://github.com/gencberke/bytebite-code/issues/new/choose) with the task you were trying to finish, where you got stuck and what you expected. A redacted screenshot helps. Remove private code, account details, local paths and secrets before posting.

## Find your way around

| If you want to… | Start here |
| --- | --- |
| Change a screen or component | [React screens](apps/desktop/src/screens) · [UI components](apps/desktop/src/components) |
| Follow a command from the window to Rust | [Desktop connection](apps/desktop/src/real-source) → [Tauri host](apps/desktop/src-tauri/src) → [Engine](crates/bytebite-code-engine/src) |
| Understand a provider | [Provider interface](crates/bytebite-code-provider) · [Adapter boundaries](docs/architecture.md) |
| Inspect the data shared with the UI | [Rust contracts](crates/bytebite-code-contracts/src) · [Generated TypeScript](apps/desktop/src/generated/contracts.ts) |
| Reproduce a bug or propose a change | [Contributing](CONTRIBUTING.md) · [Tests](tests) · [Documentation map](docs/README.md) |

## License and credits

ByteBite Code is available under the [MIT License](LICENSE). The project draws on T3 Code’s session behavior, Orca’s UI primitives and Capy’s window layout. See [third-party notices](THIRD_PARTY_NOTICES.md) for the materials used and their licenses.
