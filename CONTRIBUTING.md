# Contributing to ByteBite Code

Start with the [macOS setup](README.md#run-on-macos). Feedback on a real task is useful even if you have no code to contribute. You can use [GitHub Issues](https://github.com/gencberke/bytebite-code/issues/new/choose) without access to the maintainer’s Linear workspace.

## Before you change code

Search existing issues for the same behavior. For a larger change, describe the user experience you want and the tradeoffs first. For a bug, include the smallest reproduction you can share. Keep secrets, private repositories, provider transcripts and raw logs out of public reports.

Work on a branch in your fork or local clone. The [architecture guide](docs/architecture.md) explains which layer owns a change. For UI work, start with the [style guide](docs/design/STYLEGUIDE.md). Edit shared types in Rust and run `pnpm contracts` to regenerate the TypeScript definitions.

If you use a coding agent, review the repository’s [Codex](.codex/config.toml) and [Claude Code](.claude/settings.json) hooks and Linear permissions before trusting the checkout. These integrations are optional.

## Verify the change

| Goal | Command |
| --- | --- |
| Check affected paths without opening windows | `pnpm check --quick` |
| Check links and documentation structure | `pnpm docs:check` |
| Inspect sample screens with no account | `pnpm --dir apps/desktop fixtures` |
| Run one scripted desktop session on macOS | `pnpm test:native --codex --case C1` |

The native case opens an app window and uses a scripted provider in a temporary workspace. Run one native case at a time. Live tests use your provider account and may incur charges. See the [testing guide](docs/testing.md) for focused checks.

## Open a pull request

Describe the problem, the change, how you verified it and any gaps. Include before and after screenshots for visible changes, using sample data. Keep unrelated formatting out of the diff. If you adapt third-party material, update the [notices](THIRD_PARTY_NOTICES.md).
