# Contributing to ByteBite Code

Start with the [macOS, Windows or Linux setup](README.md#build-from-source). Feedback on a real task is useful even if you have no code to contribute. You can use [GitHub Issues](https://github.com/gencberke/bytebite-code/issues/new/choose) without access to the maintainer’s Linear workspace.

Use the bug report for a failure, usability feedback for a confusing step,
or a feature request for a new capability. Check [security reporting](SECURITY.md)
before sharing sensitive details. The maintainer decides product direction.
Discuss large changes and new visual directions before implementation.

## Before you change code

Search existing issues for the same behavior. For a larger change, describe the user experience you want and the tradeoffs first. For a bug, include the smallest reproduction you can share. Keep secrets, private repositories, provider transcripts and raw logs out of public reports.

Use a topic branch based on the original repository's latest `main`
(usually `upstream/main` for forks or `origin/main` for direct clones).
For an issue targeting the [GPUI desktop](docs/platforms.md#rust-desktop-candidate),
base your branch on `rust`, use the [native ownership map](docs/reference/native-rust-ownership.md)
and target `rust` in your PR.

The [architecture guide](docs/architecture.md) explains which layer owns a change. For UI work, start with the [style guide](docs/design/STYLEGUIDE.md). Edit shared types in Rust and run `pnpm contracts` to regenerate the TypeScript definitions.

### Working with a coding agent

Give your agent the public issue, expected outcome and boundaries. Start at
[AGENTS.md](AGENTS.md) on the contributor path. Use a topic branch. Skip
maintainer-only instructions about private tracking, direct commits to
`main`, publishing and live provider access. Check the diff yourself,
including generated files, dependencies and commands the agent ran.

Before starting your agent, review the repository’s [Codex](.codex/config.toml) and [Claude Code](.claude/settings.json) hooks and Linear permissions before trusting the checkout. These integrations are optional.

## Verify the change

Stage only the intended files and preview the selection with
`pnpm check --quick --dry-run`. Check the behavior that changed and report
any platform you could not exercise.

| Goal | Command |
| --- | --- |
| Check affected paths without opening windows | `pnpm check --quick` |
| Check links and documentation structure | `pnpm docs:check` |
| Check a GPUI workflow with scripted providers | [Rust driver](tests/native-rust/README.md#check-a-local-workflow) |
| Inspect sample Tauri screens with no account | `pnpm --dir apps/desktop fixtures` |
| Run one scripted Tauri session on macOS | `pnpm test:native --codex --case C1` |

The native case opens an app window and uses a scripted provider in a temporary workspace. Run one native case at a time. Live tests use your provider account and may incur charges. See the [testing guide](docs/testing.md) for focused checks.

## Open a pull request

Before opening a PR, check for upstream changes. Sync and recheck affected
behavior only if those changes affect your work.

Open a PR against the same base branch using the [template](.github/pull_request_template.md).
Normal merges require an approving review from someone other than the last
pusher. Address feedback on the same branch and request another review after
pushing changes. Include local results even if GitHub shows no check runs. Include before and after screenshots for visible changes, using sample data. Keep unrelated formatting out of the diff. If you adapt third-party material, update the [notices](THIRD_PARTY_NOTICES.md).
