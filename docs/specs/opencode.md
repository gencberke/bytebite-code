# OpenCode

Status: agreed; the ACP client additions and the adapter's checks, descriptor
and work-mode catalog are on `main` (GEN-302 slice 2). Turns are not built,
and only acceptance builds register the provider until its visible rows exist
(slice 3). The adapter is in M2 (D-71, D-74,
[GEN-302](https://linear.app/gencberke/issue/GEN-302)); the owner settled its
three questions on 2026-12-06 as recommended and answered four more from the
build plan the same day, and the lead decided the last two on 2026-12-07 (see
[Owner decisions](#owner-decisions)). The probe was
[GEN-288](https://linear.app/gencberke/issue/GEN-288).
Source: the installed `opencode` 2.4.2 and the live ACP probes recorded in
[OpenCode protocol findings](../reference/opencode-protocol-findings.md).
T3 Code drives OpenCode over the HTTP API of `opencode serve` (inventory row
P12); this spec uses a different interface, which the owner approved (D-74).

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

(Correction from the GEN-302 build plan, 2026-12-06, [plan](../plans/opencode-adapter.md).) Reading the client shows three additions, not one.
The client already decodes `$/cancel_request` as an ordinary notification; it
needs a reader for the withdrawn request id. `session/set_config_option` must
also accept the requested value from the `config_option_update` that follows
its reply, as the Interface section requires (today it accepts only the
reply). And the launch must carry an environment value: the client and the
runtime pass only a configuration directory today, not a string such as
`OPENCODE_CONFIG_CONTENT`. The Turn loop, Request bookkeeping and question form
mapping are in the Antigravity crate, not in the client, so the plan decides
whether they are shared or adapted.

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
   before that. (Correction from the GEN-302 build plan, 2026-12-06, [plan](../plans/opencode-adapter.md).) A Turn without an effort, for a model that
   offers one, applies `default`, so an effort restored by `session/load` never
   carries over unasked.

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
| Subagents | yes (owner, 2026-12-06) | OpenCode delegates to child sessions. Their updates reach the client as described in [Subagents](#subagents) (read from the 2.4.2 source; not yet observed live). Shown as [provider subagents](provider-subagents.md) shows them for the other providers |
| Attachments | yes | `promptCapabilities.image` and `embeddedContext` (observed in `initialize`); mapping follows [message attachments](message-attachments.md) |

## Runtime modes

OpenCode has no permission modes of its own. Whether it asks is decided by
permission rules in its configuration, and its default rules never ask
(observed: a file write ran without a request). The owner approved this
mapping (D-74):

| App mode | Proposed OpenCode behavior |
| --- | --- |
| Manual (default) | Native mode `build`. The launch adds rules that ask before every edit and every shell command, then repeats the user's own `deny` rules (decision 8). Each request is shown. |
| Accept edits | The same launch. The adapter answers edit requests with `allow_once` itself; command requests are shown. |
| Full access | Native mode `build`, launched **without** the app's rules (owner, 2026-12-06): OpenCode's own policy and the user's rules apply. The adapter answers any approval that still arrives with `allow_once` itself. Questions still wait for the user. |
| Plan (engine interaction mode only) | Native mode `plan`, on Manual's launch. The app offers no Plan control (D-60). The launch value also carries `agents.plan.permissions` repeating Plan's own read-only policy (`edit *` deny, `edit ~/.opencode/plan/*` allow), because the app's `edit *` ask would otherwise come after Plan's denial and turn it into asking (P1, observed 2026-12-06 in the resolved rules; correction from the GEN-302 plan). |

The rules are passed in the `OPENCODE_CONFIG_CONTENT` environment variable of
the launched process (observed to work). No file of the user's is written.
Manual, Accept edits and Plan share one launch, so changing between them on a
live runtime needs no restart. Full access is a different launch: changing to
or from it starts a new runtime, which reopens the conversation with
`session/load`. (Correction after the owner's answer of 2026-12-06; the agreed
text said all modes share one launch.)

Rule ranking (P1, observed 2026-12-06 with temp configuration): the launch
value ranks after the user's global and project files, and the last matching
rule wins. In Manual, Accept edits and Plan the app's asks therefore come after
the user's own `deny` rules, so on their own they would make an action the
user's configuration denies ask instead. The launch value therefore repeats
the user's `deny` rules after the app's asks, read at launch from `opencode
--standalone debug agents`, so they stay denials (decision 8; P1 observed such
a value resolving with the denies last). See the
[plan](../plans/opencode-adapter.md#owner-answers-and-decisions).

The adapter never answers with the `allow_always` option and never shows it,
so no permission rule is saved. An approval offers Allow once and Deny.

## Subagents

Read from the embedded source of OpenCode 2.4.2 on 2026-12-06; not observed
live (see the [plan](../plans/opencode-adapter.md#subagents-on-opencode)).

- A child is an OpenCode session whose parent is the client's session or one
  of its children. Depth is 1 for a direct child.
- The client opts in with `clientCapabilities._meta["opencode/child-session-updates"]: true`
  in `initialize`. The adapter opts in. Every child then reports through the
  extension notification `opencode/session/child_update` with
  `{rootSessionId, childSessionId, parentSessionId, depth, title?, type, …}`:
  - `type: "status"` with `status` `created`, `running`, `completed`,
    `interrupted`, or `failed` with an `error`;
  - `type: "update"` with `update`, an ordinary session update of the child
    (message and thought chunks, tool calls), whose `_meta["opencode/child-session"]`
    names the child, whose tool call ids are prefixed `<childSessionId>:` and
    whose titles are prefixed with the child's title.
- Without the opt-in, only children started in the current Turn report, as
  ordinary `session/update`s of the parent with the same `_meta` and
  prefixes, and with no status changes.
- A child's permission request and question form are asked of the client like
  the parent's, while the child is open.
- The adapter maps a `created` status to a new subagent, later statuses to its
  state, and each update to that child's own work, as
  [provider subagents](provider-subagents.md) describes.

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
| Version | `opencode --version` prints `opencode v2.4.2`; the version is the part after `v` (observed 2026-12-06; corrected from "the bare version"). 2.4.2 is the floor. |
| Models | `opencode --standalone models` lists the `provider/model` ids (D-74); whether it proves a sign-in is not known. It gives no effort values: a model offers effort only after a first Session has reported its values in an ACP session. Until then a model is chosen without an effort, and an effort named for it is refused. The listing has no display names and no default marker: each model is labelled with its id until a Session reports more, and the first listed model is the default (assumption, as for Antigravity). Plain `opencode models` starts OpenCode's detached background service and leaves it running; with `--standalone` it lists the same ids and leaves no process (observed 2026-12-06; correction from the GEN-302 plan). |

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
| `available_commands_update` | Slash commands for the [Slash menu](slash-menu.md). `session/new` sends one without a prompt, and `session/close` then `session/delete` remove the conversation from OpenCode's list (observed 2026-12-06), so the menu's read leaves nothing behind |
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
| Not signed in | Not yet observed. Show the agent's own error; never start a login. The 2.4.2 source answers a prompt whose provider failed authentication with the ACP `authRequired` error "provider authentication required" (read 2026-12-06). With no provider set up, `models` still lists OpenCode's free models (P2), so the check cannot detect a missing sign-in. |
| Provider error during a Turn | Read from the 2.4.2 source: the prompt fails with JSON-RPC internal error `-32603`, the provider's message, and `data` holding `service`, `errorName` and, when known, the HTTP `status` and `retryAfterMs`. The Turn fails with that message. Whether a quota error arrives this way, and with which status, is not observed; until it is, no usage limit is detected (see the plan), and Resume after a usage limit is not offered for OpenCode Sessions, with no screen copy of its own (decision 9). |
| Older release | Dismissible warning; work proceeds under the protocol checks. |
| Malformed or oversized frame | Protocol error; the Turn fails; the process is cleaned up. |
| Process exits without a prompt result | The Turn fails ("ended without a result"); pending Requests expire. |
| Conversation missing on `session/load` | OpenCode answers `-32602` "Invalid params: session not found: <id>" with `data.sessionId` (observed 2026-12-06). The Turn fails as invariant 6 says. |
| App quits mid-Turn | On relaunch, the owned runtime is reaped before any send; the Turn is interrupted; the Session stays continuable through `session/load`. |

## Acceptance scenarios

To be written with the implementation, on the pattern of
[Antigravity](antigravity.md#acceptance-scenarios): a scripted ACP peer for
the adapter through a real process, then a few live cases against the
installed CLI on the model the owner allows.

## Owner decisions

Settled by the owner on 2026-12-06 (D-74), each as recommended:

1. **Interface.** `opencode acp`, because the shared ACP client already speaks
   it and the work stays in a process tree the app owns. T3 Code uses the HTTP
   API of `opencode serve` instead; this departure from the T3 Code default
   (D-50) is approved.
2. **Asking in Manual.** OpenCode's own default never asks. The app passes ask
   rules for the launched process through `OPENCODE_CONFIG_CONTENT`, writing
   nothing to the user's settings (see [Runtime modes](#runtime-modes)). How
   those rules rank against the user's own rules is still to be observed when
   it is built. (Correction from the GEN-302 build plan, 2026-12-06, [plan](../plans/opencode-adapter.md).) OpenCode's permissions documentation says rules
   from every source are appended in precedence order and the last match wins.
   If the launch value ranks above the user's files, its `ask` rules override
   the user's `deny` rules, and Full access would then allow what the user
   denied. The plan's probe P1 settles the ranking without a prompt; if it
   confirms the risk, the plan asks the owner how to keep the user's denials.
   Observed 2026-12-06 (P1, temp configuration): the launch value ranks after
   the user's global and project files, so the risk is real. It also comes
   after the `plan` agent's own edit denial, so the same rules would make Plan
   ask before edits instead of refusing them. The owner's answer 7 below
   settles Full access; Plan repeats its own policy (see
   [Runtime modes](#runtime-modes)); decision 8 keeps the user's denials in
   Manual and Accept edits.
3. **Model list and effort.** The ids come from `opencode models`; effort is
   offered for a model only after a first Session has reported it. The
   provider check opens no throwaway session.

Answered by the owner on 2026-12-06, after the GEN-302 build plan (relayed by
the coordinator):

4. **Mark.** OpenCode is shown with OpenCode's own icon, drawn monochrome like
   the other provider marks.
5. **Live model.** Live acceptance cases may use
   `opencode/deepseek-v4.1-flash-free` at `low` effort.
6. **Subagents.** The plan's "subagents unavailable on OpenCode" was rejected:
   OpenCode delegates to child sessions, so subagents work on OpenCode as
   [provider subagents](provider-subagents.md) shows them for the other
   providers (see [Subagents](#subagents)).
7. **Full access.** Full access is plain full access: it launches without the
   app's ask rules, and the owner accepts that it does not preserve the user's
   own deny rules. Manual still passes the ask rules. (As observed in P1, a
   launch without the app's rules leaves OpenCode itself enforcing the user's
   `deny` rules; what Full access gives up is the user's own `ask` rules, which
   the adapter answers with Allow once.)

Decided by the lead session on 2026-12-07 under the owner's standing
instruction for that run (the lead decides questions that follow from
existing rules and informs the owner):

8. **The user's denials.** In Manual and Accept edits the user's own OpenCode
   `deny` rules stay denials: the app adds them back after its ask rules (see
   [Runtime modes](#runtime-modes)). Plan shares that launch.
9. **Usage-limit resume.** Resume after a usage limit is not offered for
   OpenCode Sessions. This spec records it; no new screen copy is added.
