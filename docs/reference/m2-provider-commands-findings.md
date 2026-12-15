# Provider commands and Skills without a terminal: findings

Research for [GEN-75](https://linear.app/gencberke/issue/GEN-75), 2026-12-06.
Observations, not acceptance. Installed versions: codex-cli 0.172.0, Claude
Code 2.1.330, agy 1.5.24, opencode 2.4.2. T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.

Each statement is marked **verified** (the lead session or the GEN-75
implementer session ran the probe or read the primary source itself) or
**reported** (from a read-only subagent, not repeated). The
[probes in real Turns](#probes-in-real-turns) were added the same day.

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
  (`crates/bytebite-code-acp/src/session_update.rs`). The prompt `/compact` was
  handled as a command in a live Turn on Gemini 4 Hydrogen: it returned no
  text and the history was replaced.

Reported, not verified:

- Claude Code answers a known terminal-only command with "isn't available in
  this environment" without a model turn. (The report also said Claude leaves
  terminal commands out of its list; the probes below found `color`, `focus`
  and `reload-plugins` in it, and that a slash expands only at the start of
  the last text block.)
- A Claude Skill with `user-invocable: false` is absent from both lists.
- OpenCode lists the folder's Skills. (The probe below found the folder's
  commands and `compact`, but not a Skill in `.agents/skills`.)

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

## Probes in real Turns

All verified by the GEN-75 implementer session on 2026-12-06, one short Turn
each in a fresh `mktemp -d` folder outside any repository. Each folder held a
project Skill `probe-echo` whose body asks for one line, a code word followed by
the arguments. A reply could only contain the code word if the Skill's body
reached the model. Models: Claude Haiku 5.5, GPT-6 Luna and Gemini 4 Hydrogen,
all at medium.

**Claude Code** (`claude -p`, stream-JSON input and output, Skill in
`.claude/skills/`):

| Message content | Result |
| --- | --- |
| One text block `/probe-echo alpha` | Expanded by Claude: one model turn, no tool call, correct reply. |
| Two text blocks: context, then `/probe-echo beta` | Expanded the same way. A slash at the start of the last block counts. |
| One block `Please handle this: /probe-echo gamma` | Not expanded. The model called its Skill tool itself (three model turns) and then answered correctly. |
| Two blocks: `/probe-echo delta`, then more text | Not expanded. The model called its Skill tool with both blocks joined, with no space, as the arguments. |

So only a slash that starts the last text block expands. Anywhere else the
Skill runs only if the model decides to call its Skill tool. This matches T3
Code's dispatch, which puts `/name` plus the arguments in the last text block
(`apps/server/src/provider/Drivers/ClaudeSkillDispatch.ts`).

Also seen on Claude Code:

- `initialize` has no separate Skills array. Skills are in `commands` without
  `builtin`; the project Skill's description ended in "(project)" and 13
  synced entries ended in "(claude.ai sync)". Only the `system/init` frame of a
  Turn names Skills apart, in `skills`.
- `initialize` also lists `color`, `focus` and `reload-plugins`, which
  `system/init` names in `terminal_slash_commands`. `doctor` is in both, and in
  `initialize` it is a bundled Skill with that name.
- Aliases: `clear` has `reset` and `new`, `rename` has `name`, `config` has
  `settings`, `usage` has `cost` and `stats`. `agents` is described as
  "(removed)".
- A `system/commands_changed` frame arrived during the Turn with the whole list
  in the `initialize` shape: 96 entries against 91 from `initialize`. The
  additions were MCP prompts named like
  `plugin:<plugin>:<server>:<prompt> (MCP)`, with a space in the name. The list
  can therefore change inside a running runtime, and this frame says so.

**Codex** (`codex app-server` driven by a small JSON-RPC script; ephemeral
thread, read-only sandbox, approval policy `never`):

- `skills/list {cwds, forceReload: true}` found Skills in both `.agents/skills`
  and `.codex/skills` of a folder that is not a repository, each with scope
  `repo`. Each entry has `name`, `description`, `shortDescription`,
  `interface`, `path`, `scope`, `enabled` and `pluginId`.
- Input `[{type: "skill", name, path}, {type: "text", text: "alpha"}]`: the
  Skill applied with no file read, and the reply was correct. The echoed user
  message keeps the `skill` item.
- Input text `$probe-echo beta`: the Skill also applied with no file read.
  Codex parses `$name` as a Skill mention, and the model still sees the
  `$probe-echo` text itself.
- Input text `/probe-echo gamma`: not a Skill mention. The model read
  `SKILL.md` with a shell command and then followed it.

**Antigravity** (`agy acp`, ACP JSON-RPC script, Skill in `.agents/skills/`):

- The project Skill appeared in `available_commands_update` beside the 16
  entries listed earlier, as name and description only; no entry had `input`.
  The update was sent again, unchanged, after each `session/set_config_option`
  and when the prompt started.
- `/probe-echo alpha`, `Please handle this: /probe-echo beta` and
  `$probe-echo gamma` behaved alike: the model read `SKILL.md` with a read
  tool call, which asked for no permission, and answered correctly. Antigravity
  does not expand a Skill itself; position and sigil make no difference.

**Antigravity without a prompt** (verified; `agy acp`, `session/new` in a
temporary folder, no prompt, then the agent stopped):

- `available_commands_update` arrived for the new conversation without any
  prompt.
- The conversation did not appear in a later `session/list`, so it adds no
  entry to the user's history. Antigravity still wrote its files under
  `~/.gemini/antigravity-cli/conversations` and `brain`.
- `initialize` advertised `session/close`.

**OpenCode** (`opencode acp`, a session with no prompt, no model):

- `available_commands_update` arrived once with 6 entries: `init`, `review`,
  `goal`, `automation`, the folder's `.opencode/command/probe-cmd.md` and
  `compact`, each name and description only. The Skill in `.agents/skills` was
  not listed.

## Still to probe

- Claude Code: what a message starting with `/doctor` does, a bundled Skill or
  the terminal command.
- Codex: when `skills/changed` arrives after a Skill file is added or edited.
- Antigravity: whether `/goal` starts work the provider continues on its own.
- OpenCode: where it reads Skills, and a command in a real Turn.
