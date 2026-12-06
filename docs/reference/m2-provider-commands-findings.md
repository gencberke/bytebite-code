# Provider commands and Skills without a terminal: findings

Research for [GEN-75](https://linear.app/gencberke/issue/GEN-75), 2026-12-06.
Observations, not acceptance. Installed versions: codex-cli 0.172.0, Claude
Code 2.1.330, agy 1.5.24, opencode 2.4.2. T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.

Each statement is marked **verified** (the lead session ran the probe or read
the primary source itself) or **reported** (from a read-only subagent, not
repeated).

## Discovery and invocation

| Provider | Where the list comes from | How an entry runs | How it stays current |
| --- | --- | --- | --- |
| Claude Code | The `initialize` control response has `commands`, each `{name, description, argumentHint, builtin?, aliases?}`, with no prompt sent. The `system/init` frame of every Turn repeats the names as `slash_commands` and `skills`, and adds `terminal_slash_commands`. | A user message that starts with `/name args`. | Ask again; the list differs between processes. |
| Codex | `skills/list {cwds, forceReload}` for Skills. There is no list of commands. | A Skill is the input item `{type: "skill", name, path}`. An operation is its own request. | The `skills/changed` notification says to list again. |
| Antigravity | `available_commands_update` right after `session/new`, each `{name, description, input?}`. | The prompt text `/name args` (verified live for `/compact`). | The agent sends the update again. |
| OpenCode | Reported: `available_commands_update`, as above. | Reported: the prompt text `/name args`. | Reported: the update is sent on change. |

Verified details:

- **Claude Code.** One run listed 73 commands and 40 Skills; a subagent's run
  listed 90 commands, so the set is a snapshot. Plugin entries are named
  `plugin:name`. `/context` and `/model` ran with zero model turns and zero
  cost and returned their text in the `result` frame. `terminal_slash_commands`
  held `doctor`, `color`, `focus` and `reload-plugins`. A name that is not a
  command went to the model as an ordinary message. The adapter keeps only the
  model list from `initialize` today. `/compact` ran in a live Turn as a
  command: zero model turns in the `result` frame, a cost, and the frames
  listed in the [compaction findings](m2-compaction-and-fork-findings.md).
- **Codex.** The generated schema has 110 requests and none lists commands or
  custom prompts. Operations with their own request include
  `thread/compact/start`, `review/start`, `thread/goal/set|get|clear`,
  `thread/fork`, `thread/name/set` and `account/usage/read`. The Turn input
  variants are `text`, `image`, `localImage`, `audio`, `localAudio`, `skill`
  and `mention`. The adapter never calls `skills/list` today.
- **Antigravity.** A fresh session with no prompt listed 16 entries: `goal`,
  `compact`, `schedule`, `browser`, `plan`, `grill-me`, `teamwork`, `learn`,
  `boost`, and seven of the user's own Skills such as `obsidian-cli` and
  `find-skills`. So Skills arrive in the same list as commands. The ACP client
  maps the update to an ignored kind today
  (`crates/sphyrna-acp/src/session_update.rs`). The prompt `/compact` was
  handled as a command in a live Turn on Gemini 4 Hydrogen: it returned no
  text and the history was replaced.

Reported, not verified:

- Claude Code leaves commands that need a terminal out of the list, answers a
  known terminal-only command with "isn't available in this environment"
  without a model turn, and expands a slash only at the start of the message.
- A Claude Skill with `user-invocable: false` is absent from both lists.
- OpenCode lists the folder's commands, the built-in `compact` and the folder's
  Skills.

## Three kinds of entry

| Kind | Examples | What the app does |
| --- | --- | --- |
| Really a prompt | Skills, custom commands, plugin commands; Antigravity's `goal`, `plan`, `teamwork` | Send it to the provider as it is. |
| An operation | `compact`, `review`, `goal`, `clear`, `rename` | On Codex, call the matching request. On Claude Code and ACP, send the text. |
| A setting or a terminal screen | Claude's `model`, `effort`, `config`, `fast`, `color`; Codex's theme and key bindings | Hide it, or map it to the app's own control. |

How to tell them apart:

- On Claude Code and ACP the provider's own list already omits what cannot run
  without a terminal, and Claude names the rest in `terminal_slash_commands`.
- Codex reports no commands, so its operations need a short fixed table in the
  adapter. T3 Code does the same with three entries, `compact`, `goal` and
  `feedback` (verified at `apps/server/src/provider/CodexProvider.ts:871-879`).
- Nothing on the wire separates a Claude prompt from a Claude operation;
  `builtin` also marks bundled Skills. Commands that would break the app's own
  state need a short deny list: `model` and `effort` duplicate the composer,
  and `clear` and `rename` would change the conversation behind the Session.

## T3 Code

Reported: the server keeps `skills` and `slashCommands` per provider instance
and workspace. Claude's commands come from the same `initialize` list plus a
fixed `compact`, and its Skills are read from disk. Antigravity's commands are
the last `available_commands_update`. Choosing a provider command only inserts
`/name ` as text. It keeps the previous list when a new one is empty. It does
not offer `.claude/commands` files, Codex plugin commands or most of Claude's
operations, and its menu also holds app commands, which D-71 leaves out.

## What the app has today

Reported: no contract type carries commands or Skills. The presentational menu
(`apps/desktop/src/components/composer/slash-menu.tsx`) takes entries with a
kind of `skill` or `command`, a token, a label, a description and a scope, with
one loading flag for Skills. It has no argument hint and no field for where an
entry comes from.

## Still to probe

- Claude Code: a Skill in a real Turn; whether a slash in a later text block
  is expanded.
- Codex: a `skill` input item against `$name` text in a real Turn.
- Antigravity: a prompt-like entry such as `/goal` or a user Skill in a real
  Turn.
- OpenCode: the list from a real session.
