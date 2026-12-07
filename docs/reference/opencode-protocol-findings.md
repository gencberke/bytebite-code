# OpenCode protocol findings

Investigation of 2026-11-30 for [GEN-288](https://linear.app/gencberke/issue/GEN-288), the OpenCode provider package. It
records what the installed OpenCode offers the engine and what was observed
through its Agent Client Protocol server. It is evidence behind the
[OpenCode spec](../specs/opencode.md), not an implementation and not
acceptance.

Every finding carries one of three labels:

- **Read:** stated in a document or source file named next to it.
- **Observed:** run locally in this investigation, as described.
- **Assumed:** a conclusion not yet backed by a run.

## Baselines

- Installed OpenCode: `~/.opencode/bin/opencode`, version `2.4.2` (observed
  with `opencode --version`).
- Probes ran from a throwaway Python client against `opencode acp` in an empty
  workspace under `/private/tmp`. The probe script is not kept. The sessions
  the probes opened were deleted with `opencode session delete`, the workspace
  was removed and the background service was stopped.
- Live Turns used `opencode/deepseek-v4.1-flash-free`, the model the owner
  allowed for these probes on 2026-11-30, at the `low` effort. Two early runs
  did not hold that: the first plain Turn ran at `default` because the effort
  option only exists after the model is set, and in one write probe the prompt
  was written before the `low` setting was confirmed. Every later prompt was
  preceded by a `config_option_update` reporting `low`.
- T3 Code drives OpenCode over the HTTP API of `opencode serve` with OpenCode's
  TypeScript clients (inventory row P12; read, not re-read for this file). It
  does not use ACP for OpenCode.
- Permission documentation: `https://opencode.ai/docs/permissions/` and
  `https://opencode.ai/docs/config/`, read 2026-11-30.

## Interfaces the CLI offers

| Interface | What it is | Verdict |
| --- | --- | --- |
| `opencode acp` | ACP stdio server. Its only own flag is `--login`. | Chosen candidate: the shared ACP client built for Antigravity completed every probe below unchanged (observed). |
| `opencode serve` | "The v2 API and web server", the interface T3 Code uses over HTTP. | Not probed. It would need an HTTP client the app does not have. |
| `opencode run` | Runs OpenCode with one message. | Not probed. |
| `opencode models` | Prints one `provider/model` id per line; eleven `opencode/…` ids on this machine. | Candidate for the model check. Whether it proves a sign-in is not known. It starts the background service (see below). |
| `opencode auth` | Manages integrations and credentials. | The app starts no login (D-10). |
| `opencode session` | Lists, deletes and exports sessions. | Used here only to delete the probe sessions. |

## Processes (Observed)

- `opencode acp` starts one child, `opencode serve --stdio --port 0`, a private
  server of its own. A shell command of a Turn ran below it:
  `acp` → `serve --stdio` → `opencode-pty` (from `~/.cache/opencode/bin`) →
  the command. The whole tree hangs off the process the client started.
- `opencode acp` exits with code 0 when its input closes, and its child with
  it.
- OpenCode 2.x also has a background service, `opencode serve --service`, a
  detached process (parent process 1) on a local port. `opencode acp` did not
  start it and did not use it: `opencode service status` printed `stopped`
  before and after live ACP Turns. `opencode session list` and
  `opencode session delete` did start it, and it kept running until
  `opencode service stop`. Whether `opencode models` and `opencode --version`
  start it was not separated in these runs (the first command of the
  investigation started it; which one was not recorded).
- The root command has `--standalone` and `--server <url>`. `opencode acp`
  accepts neither: `opencode acp --standalone` printed the usage text.

## Handshake (Observed)

- `initialize` with protocol version 1 returns protocol version 1,
  `agentInfo {name: "OpenCode", version: "2.4.2"}` and:
  - `loadSession: true`; `sessionCapabilities` with `additionalDirectories`,
    `close`, `delete`, `fork`, `list` and `resume`;
  - `promptCapabilities {embeddedContext: true, image: true}`;
  - `mcpCapabilities {http: true, sse: false}`;
  - `_meta {steering: {supported: true}}` on the result and
    `_meta {"opencode/child-session-updates": true}` on the capabilities;
  - one `authMethods` entry, `opencode-login`: "Run `opencode auth login` in
    the terminal".
- `session/new {cwd, mcpServers: []}` succeeded without an `authenticate`
  call. Its result holds `sessionId` (`ses_…`) and `configOptions`, and no
  `models` or `modes` fields:
  - `model`: a select of `provider/model` values, here the eleven
    `opencode/…` models, with `opencode/big-pickle` current;
  - `mode`: `build` ("the default agent; executes tools based on configured
    permissions") and `plan` ("read-only agent for exploring the codebase").

## Settings (Observed)

- `session/set_config_option {sessionId, configId, value}` answers with the
  full `configOptions` and is followed by a `config_option_update`.
- After the model was set to `opencode/deepseek-v4.1-flash-free`, a third
  option appeared: `effort`, category `thought_level`, values `low`, `high`,
  `max` and `default`, with `default` current. `opencode/big-pickle` offered no
  such option. The effort values are per model.
- The reply to an `effort` change sent straight after the model change still
  reported `default`; the `config_option_update` that followed reported `low`.
  With a pause between the two calls the reply itself reported `low`. A client
  that waits for the requested value must accept it from either message.
- An invalid value is refused with JSON-RPC error `-32602`.

## A Turn (Observed)

- Text arrives as `agent_message_chunk` with a `messageId`; reasoning as
  `agent_thought_chunk`.
- `usage_update {used, size, cost {amount, currency}}` arrives before the
  result.
- The prompt result is `{stopReason, usage {inputTokens, outputTokens,
  totalTokens, cachedReadTokens, thoughtTokens?}, _meta: {}}`.
- `available_commands_update` lists `init`, `review`, `goal`, `automation` and
  `compact`.
- A file write is a `tool_call` named `write`, kind `edit`, status `pending`
  with an empty `rawInput`, then `in_progress` with `locations` and
  `rawInput {path, content}`, then `completed` with a text content block
  ("Created file successfully: …"). The completed update carries no diff block.
- A shell command is a `tool_call` named `shell`, kind `execute`, with
  `rawInput {command, timeout, cwd}`; its `title` becomes the command line.

## Permissions

- **Read:** every agent starts from a policy that allows every action and asks
  only for reading `.env` files. Rules are an ordered `permissions` list of
  `{action, resource, effect}` in `opencode.json(c)`, effect `allow`, `ask` or
  `deny`, last match wins. Actions include `edit`, `shell`, `read`, `question`
  and `external_directory`. Configuration is merged from the user's global
  file, project files and a system file.
- **Observed:** with no configuration, a file write in `build` mode ran with
  **no permission request**. Out of the box OpenCode does not ask.
- **Observed:** with `edit` and `shell` `ask` rules, OpenCode sent
  `session/request_permission` before the write and before the command. The
  rules worked from a project `opencode.json` in the workspace and equally from
  the environment variable `OPENCODE_CONFIG_CONTENT` on the `opencode acp`
  process, with no file written anywhere.
- **Not known:** how rules from `OPENCODE_CONFIG_CONTENT` rank against the
  user's own global and project rules. The binary also names
  `OPENCODE_CLI_CONFIG_CONTENT`, `OPENCODE_CONFIG` and
  `OPENCODE_DISABLE_PROJECT_CONFIG`; none was tried.
- The request (number id `0`) holds `sessionId`, `toolCall {toolCallId, name,
  title, kind, status: "pending", locations, rawInput, content}` and three
  options: `once` (`allow_once`), `always` (`allow_always`) and `reject`
  (`reject_once`). For a write, `content` holds a `diff` block with `path`,
  `oldText: null` and `newText`. For a command it has no `content`.
- **Allow once:** the tool call completed and the Turn ended `end_turn`.
- **Reject:** the tool call became `failed` with "The user declined this tool
  call", and the prompt ended with stop reason `cancelled`. A rejected approval
  ends the Turn; the model gets no further step.

## Questions (Observed)

Asked to use its question tool, the agent sent a `tool_call` named `question`
(kind `other`, `rawInput {questions: [{question, header, options: [{label,
description}]}]}`) and then `elicitation/create` with `mode: "form"`,
`sessionId`, `toolCallId`, `message: "Questions"` and a schema holding `q0`
(a string with `oneOf` choices of `const`, `title` and `description`) and
`q0_custom` (a string, "Type your own answer"). The client had offered
`clientCapabilities.elicitation.form`. This is the request Antigravity sends,
with two differences: keys count from `q0`, and the own-words field ends in
`_custom` instead of `_other`. Answering the form was not tried, and neither
was a client without the form capability.

## Stop (Observed)

- **During a pending approval:** `session/cancel` was followed by
  `$/cancel_request {requestId}` from the agent for the open permission
  request, a `failed` tool call update and the prompt result `cancelled`. The
  client had sent no answer to the request.
- **During a pending question:** the same, with "The user dismissed this
  question".
- **During a running command** (`sleep 90`, approved once): the tool call
  became `failed` with "Command interrupted by the user", the prompt result was
  `cancelled`, and the command's process was gone afterwards. The `acp`
  process stayed up and usable.

## Loading a session (Observed)

`session/load {sessionId, cwd, mcpServers: []}` in a fresh `opencode acp`
process, for a session whose first process had exited:

- replayed the saved history before its reply: `user_message_chunk`, the
  `tool_call` with its completed update, and `agent_message_chunk`, with the
  original message and tool call ids;
- returned `configOptions` with the model and the effort the session last
  used (`opencode/deepseek-v4.1-flash-free`, `low`). Antigravity resets both.

A follow-up prompt after a load was not sent.

## Child sessions (Observed, 2.4.5)

Run on 2026-12-07 for GEN-302 slice 4b with OpenCode 2.4.5, a throwaway
client (`python3 -I`, kept outside the repository) and `opencode acp` in an
empty `/tmp` folder, with `HOME` and every `XDG_*` folder in a fresh temp
folder and the app's ask rules in `OPENCODE_CONFIG_CONTENT`. Model
`opencode/deepseek-v4.1-flash-free` at `low`. The client opted in with
`clientCapabilities._meta["opencode/child-session-updates"]: true` and
answered every permission request Allow once. Each run once: a delegation
that completes, a delegation stopped while its child runs, and a
`session/load` of the first. The conversations were deleted with
`session/delete` (the list was then empty) and the folders removed.

- **Observed:** the `initialize` reply echoes
  `agentCapabilities._meta["opencode/child-session-updates"]: true`.
- **Observed:** the model delegates with a tool named `subagent`, kind
  `think`. Its input, first reported in the `in_progress` update, is
  `{agent, description, prompt}` (2.4.5 also accepts `model` and a
  `sessionID` for a follow-up, read from the bundle). The call completes at
  once with `rawOutput.metadata {sessionID, status: "running"}` and text
  saying the subagent works in the background.
- **Observed:** `opencode/session/child_update` params are `{rootSessionId,
  childSessionId, parentSessionId, depth, title, type, …}`; `title` is the
  launch's `description`. Order: `created` while the call runs, the call's
  completion, then `running`; at the end `completed`. A `failed` status
  carries `error` (read from the bundle, not observed).
- **Observed:** a child's updates are `type: "update"` with its message,
  thought and tool call updates. Each carries
  `_meta["opencode/child-session"] {id, parentID, depth, title}`; tool call
  ids are `<child>:<id>` and titles `<child title>: <title>`.
- **Observed:** a child's permission request is an ordinary
  `session/request_permission` with the root `sessionId`, the prefixed
  `toolCallId`, its own unprefixed title and the child's `_meta`. A child's
  question form carries the prefixed `toolCallId` and the root `sessionId`
  (read from the bundle, not observed).
- **Observed:** the prompt does not wait for its children. It ended
  `end_turn` 1.7 seconds after the launch while the child had not yet run
  its command; the child's command, its request, its reply and its
  `completed` status all came after the prompt result.
- **Observed:** `session/cancel` while the child ran ended the prompt
  `cancelled` at once, and the child went on: it asked, ran `sleep 60` to
  the end, replied and reported `completed`. No `interrupted` status came.
- **Observed:** after a child ended, the parent session woke on its own (the
  child's last reply delivered to it, read from the bundle) and sent
  reasoning and a reply as ordinary `session/update`s with no prompt
  running; nothing marked the end of that run.
- **Observed:** `session/load` of the parent replayed only the parent's
  history (its `subagent` call and both replies), none of the child's work.
- **Observed:** `session/list` lists the child beside its parent, with the
  child's `_meta`; each was deleted on its own.

## Compared with Antigravity

| Point | Antigravity 1.5.20 | OpenCode 2.4.2 |
| --- | --- | --- |
| ACP handshake, `session/new`, `configOptions` | observed | observed, same client code |
| Model catalog without a session | `agy models`, grouped by thinking level | `opencode models`, plain `provider/model` ids, no effort values |
| Thinking level | named levels in the model id | an `effort` option that exists only after the model is set, per model |
| Permission modes | `default`, `accept-edits`, `auto`, `plan` | `build` and `plan`; asking is decided by OpenCode's permission rules, and the default rules never ask |
| Rejected approval | the Turn goes on | the Turn ends `cancelled` |
| Questions | form elicitation, `q1` and `q1_other` | form elicitation, `q0` and `q0_custom` |
| Open request on Stop | the client answers it | the agent withdraws it with `$/cancel_request` |
| `session/load` | replays history; resets model and level | replays history; keeps model and effort |
| Steering a running Turn | no | advertised in `_meta.steering` (not tried) |
| Fork | no | advertised (not tried) |
| Where work runs | the `agy acp` process tree | the `opencode acp` process tree |

## Not observed

- answering a question form, and a question without the form capability;
- a follow-up Turn after `session/load`, and a second Turn on a live runtime;
- steering and fork;
- an edit of an existing file (whether the diff carries the old text);
- how environment rules rank against the user's own rules;
- what a missing sign-in looks like, and whether `opencode models` proves one;
- which informational commands start the background service;
- models of other providers configured in OpenCode: this machine lists only
  the `opencode/…` models.
