# OpenCode

Status: draft. Nothing is built. The adapter is in M2 (D-71,
[GEN-302](https://linear.app/gencberke/issue/GEN-302)); the protocol choice and
three questions below wait for the owner. The probe was
[GEN-288](https://linear.app/gencberke/issue/GEN-288).
Source: the installed `opencode` 2.4.2 and the live ACP probes recorded in
[OpenCode protocol findings](../reference/opencode-protocol-findings.md).
T3 Code drives OpenCode over the HTTP API of `opencode serve` (inventory row
P12); this spec proposes a different interface and says so under
[Open questions](#open-questions).

## Purpose

The OpenCode adapter lets a Session use the user's installed OpenCode CLI as
its provider. It gives the guarantees the [Codex](codex.md),
[Claude Code](claude-code.md) and [Antigravity](antigravity.md) adapters give:
durable Sessions, explicit follow-ups, restart and resume, approvals,
questions, Stop and owned processes. It uses the providers and credentials the
user already set up in OpenCode. It does not install OpenCode, sign in or edit
the user's OpenCode settings (D-10).

Provider instances, their settings UI and the registry are covered by
[provider registry](provider-registry.md) and
[passive provider checks](provider-checks.md). This spec covers what an
OpenCode instance does.

## Structure

The adapter is a second user of the provider-neutral ACP client built for
Antigravity. It adds only what is OpenCode's own: executable search, checks,
the launch environment, modes, question fields and item mapping. It depends on
neither the engine, Tauri nor UI types.

The client needs one addition: OpenCode withdraws an open request with a
`$/cancel_request` notification, which the client must accept without treating
it as a protocol error.

## Interface

The adapter runs the installed `opencode acp` as a child process in the
Session's workspace. Every launch:

1. sends `initialize` with protocol version 1, no file system or terminal
   client capabilities, the form elicitation capability, and the app's name
   and version as `clientInfo`;
2. verifies protocol version 1 and `loadSession: true` in the reply;
3. opens the conversation with `session/new {cwd, mcpServers: []}` for a
   first Turn, or `session/load {sessionId, cwd, mcpServers: []}` for a
   replacement runtime;
4. applies the Turn's model, then its effort, then its mode with
   `session/set_config_option`. The effort option exists only after the model
   is set. Each setting counts as applied when the reply or the following
   `config_option_update` reports the requested value; no prompt is written
   before that.

`opencode acp` runs its own private server as a child, and a Turn's commands
run below it (observed). The adapter never calls a command that starts
OpenCode's shared background service during a Turn.

## Capabilities

| Capability | Value | Basis |
| --- | --- | --- |
| Continuation (follow-up, resume after restart) | yes | `session/load` in a fresh process replayed history and kept settings (observed); a follow-up prompt after it is not yet observed |
| Interrupt (Stop) | yes | `session/cancel` during a pending approval, a pending question and a running command (observed) |
| Approvals | yes, when a rule asks | `session/request_permission` with allow once and reject (observed) |
| Questions | yes | A form `elicitation/create` from the `question` tool (observed; answering not yet observed) |
| Steering a running Turn | later | Advertised in `initialize`; not tried |
| Rollback | no | Not offered over ACP |
| Fork | later | Advertised in `initialize`; not tried. Belongs to [Session fork](session-fork.md) |
| Attachments | yes | `promptCapabilities.image` and `embeddedContext` (observed in `initialize`); mapping follows [message attachments](message-attachments.md) |

## Runtime modes

OpenCode has no permission modes of its own. Whether it asks is decided by
permission rules in its configuration, and its default rules never ask
(observed: a file write ran without a request). The proposal, which waits for
the owner (question 2):

| App mode | Proposed OpenCode behavior |
| --- | --- |
| Manual (default) | Native mode `build`. The launch adds rules that ask before every edit and every shell command. Each request is shown. |
| Accept edits | The same launch. The adapter answers edit requests with `allow_once` itself; command requests are shown. |
| Full access | The same launch. The adapter answers every approval with `allow_once` itself. Questions still wait for the user. |
| Plan (engine interaction mode only) | Native mode `plan`. The app offers no Plan control (D-60). |

The rules are passed in the `OPENCODE_CONFIG_CONTENT` environment variable of
the launched process (observed to work). No file of the user's is written.
Because the three app modes share one launch, changing the mode on a live
runtime needs no restart.

The adapter never answers with the `allow_always` option and never shows it,
so no permission rule is saved. An approval offers Allow once and Deny.

## Entities

- **Conversation reference:** the `sessionId` from `session/new`. It becomes the
  Session's provider conversation reference when the first prompt is accepted.
- **Request:** an approval or question with its own app id. The adapter keeps
  the native JSON-RPC request id exactly as received (OpenCode sends numbers),
  the tool call id and the offered options.
- **Question:** as in [Antigravity](antigravity.md#entities): one form is one
  question card, a field with choices is one question, shown in key order
  (`q0`, `q1`, …). OpenCode's own-words field is `<key>_custom`. The
  `question` tool call is not shown as work.
- **Turn model selection:** a `provider/model` value, an effort where the
  model offers one, and the mode.

## Checks

| Check | How |
| --- | --- |
| Install | Search `PATH` and `~/.opencode/bin` for `opencode`, or use the instance's configured path. |
| Version | `opencode --version` prints the bare version. 2.4.2 is the floor. |
| Models | Open (question 3). `opencode models` lists `provider/model` ids without effort values, and whether it proves a sign-in is not known. Effort values are only known after a model is set in an ACP session. |

Checks never start a Turn, write a transcript or start a login.

## States and transitions

The states are those of [Antigravity](antigravity.md#states-and-transitions).
The differences:

| State | Trigger | Next state | Side effects |
| --- | --- | --- | --- |
| Waiting | User denies an approval | Running, then Ready | The response is written once. OpenCode then ends the prompt with stop reason `cancelled` although no Stop was asked. The Turn settles Interrupted with a notice that the denied step ended it |
| Running or Waiting | Stop | Stopping | `session/cancel` sent. OpenCode withdraws open requests itself with `$/cancel_request`; the adapter marks them cancelled and writes no answer to a withdrawn request |
| Waiting | `$/cancel_request` for a shown Request without a Stop | Running | The Request closes as withdrawn |

During `session/load`, OpenCode replays saved history as updates before it
replies. The adapter drops every update that arrives before the load reply.
Model and effort are applied again after a load even though OpenCode restores
them, so the acknowledged values are always the Turn's.

## Events

| OpenCode update | Item |
| --- | --- |
| `agent_message_chunk` | Assistant text, streamed |
| `agent_thought_chunk` | Reasoning |
| `tool_call` / `tool_call_update` with kind `edit` | File change. The diff comes from the permission request's `diff` block or, when no request was made, from `rawInput {path, content}`; the completed update carries none |
| `tool_call` / `tool_call_update` with kind `execute` | Command, titled from `rawInput.command`, with its output from the update's content |
| `tool_call` named `question` | No item |
| Other tool calls | Tool activity, titled from `title` |
| `usage_update {used, size, cost}` | Latest context usage. The cost is not shown |
| Prompt result `usage` | Turn usage |
| `available_commands_update` | Slash commands for the [Slash menu](slash-menu.md) when that lands |
| `config_option_update` | No item |

Tool text is bounded as for the other adapters.

## Invariants

1. No prompt is written before `initialize` was verified, the session was
   opened and every requested setting was acknowledged.
2. Every response to an agent request echoes that request's id unchanged and is
   written at most once. A withdrawn request gets no response.
3. Stop never answers a pending approval with allow.
4. The adapter never selects an `allow_always` option.
5. Updates replayed by `session/load` never become new history.
6. A missing conversation on `session/load` fails the Turn, keeps the user's
   text and creates no new conversation.
7. Checks create no conversation and start no login.
8. The adapter writes no OpenCode configuration file and leaves no process
   running that it did not start and own.
9. Saved history is readable without launching OpenCode.

## Failure modes

| Failure | Required behavior |
| --- | --- |
| Executable missing or not runnable | The check names the path or folders searched. Sending is refused. |
| Not signed in | Not yet observed. Show the agent's own error; never start a login. |
| Older release | Dismissible warning; work proceeds under the protocol checks. |
| Malformed or oversized frame | Protocol error; the Turn fails; the process is cleaned up. |
| Process exits without a prompt result | The Turn fails ("ended without a result"); pending Requests expire. |
| App quits mid-Turn | On relaunch, the owned runtime is reaped before any send; the Turn is interrupted; the Session stays continuable through `session/load`. |

## Acceptance scenarios

To be written with the implementation, on the pattern of
[Antigravity](antigravity.md#acceptance-scenarios): a scripted ACP peer for
the adapter through a real process, then a few live cases against the
installed CLI on the model the owner allows.

## Open questions

1. **Interface.** This draft uses `opencode acp`, because the shared ACP client
   already speaks it and the work stays in a process tree the app owns. T3
   Code uses the HTTP API of `opencode serve` instead. That is a departure
   from the T3 Code default (D-50) and needs the owner's word.
2. **Asking in Manual.** OpenCode's own default never asks. The proposal adds
   ask rules for the launched process through an environment variable. It
   writes nothing to the user's settings, but it does override how the user's
   OpenCode behaves inside the app, and how those rules rank against the
   user's own rules is not yet observed. The alternative is to follow the
   user's OpenCode settings as they are, in which case Manual asks nothing
   unless the user configured it.
3. **Model list and effort.** The ids come from the user's OpenCode providers
   and may be many; effort values are only known per model inside a session.
   Options: list the ids from `opencode models` and offer effort only after a
   first session has reported it, or open a throwaway session during the check
   (which creates a conversation and breaks the checks rule).
