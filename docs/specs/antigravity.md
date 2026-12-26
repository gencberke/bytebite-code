# Antigravity

Status: agreed

[D-70](../decisions.md#d-70-antigravity-starts-before-the-remaining-m2-packages) and [GEN-287](https://linear.app/gencberke/issue/GEN-287).

Source: the installed `agy` 1.5.20, the live ACP probes and the live
acceptance observations recorded in
[Antigravity protocol findings](../reference/antigravity-protocol-findings.md).
T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:
`docs/user/providers-antigravity.md`,
`apps/server/src/orchestration-v2/Adapters/AntigravityAdapterV2.ts`,
`apps/server/src/provider/acp/AntigravityAcpSupport.ts`,
`AntigravityProtocol.ts`, `AntigravityTurnOutcome.ts`.

## Purpose

The Antigravity adapter lets a Session use the user's installed Antigravity
CLI (`agy`) as its provider. It gives the guarantees the [Codex](codex.md) and
[Claude Code](claude-code.md) adapters give: durable Sessions, explicit
follow-ups, restart and resume, approvals, questions, Stop and owned processes.
It uses the sign-in the user already made in the CLI. It does not install
Antigravity, sign in or edit the user's Antigravity settings (D-10). Provider
updates follow the shared
[provider version policy](provider-checks.md#version-compatibility).

Provider instances, their settings UI and the registry are covered by
[provider registry](provider-registry.md) and
[passive provider checks](provider-checks.md). This spec covers what an
Antigravity instance does.

## Structure

The work splits into two parts:

- **ACP client.** A provider-neutral Agent Client Protocol client: JSON-RPC 2.0
  over newline-delimited stdio, `initialize`, `session/new`, `session/load`,
  `session/prompt`, `session/cancel`, `session/set_config_option`,
  `session/update` notifications, `session/request_permission` requests and
  form `elicitation/create` requests. It knows no Antigravity names. OpenCode (D-9) and generic ACP agents
  (inventory P9) can reuse it later.
- **Antigravity adapter.** It implements the engine's provider interface on
  top of the client: executable search, checks, launch flags, modes, question
  detection, item mapping and Antigravity's non-standard fields.

Neither part depends on the engine, Tauri or UI types.

## Interface

The adapter runs the installed `agy acp` as a child process in the Session's
workspace. Every launch:

1. sends `initialize` with protocol version 1, no file system or terminal
   client capabilities, the form elicitation capability, and the app's name
   and version as `clientInfo`;
2. verifies protocol version 1 and `loadSession: true` in the reply;
3. opens a new conversation with `session/new`, resumes an existing one with
   `session/load` or starts a [fork](session-fork.md) with `session/fork`.
   All three send `cwd` and `mcpServers`. Load and fork also send `sessionId`.
   When the attachment has an [agent endpoint](session-delegation.md#agent-endpoint),
   the adapter includes its HTTP server and credential header and sends any
   nonempty [introduction](session-delegation.md#what-an-agent-is-told-about-where-it-runs)
   in `_meta.antigravity.systemPrompt.append` because Antigravity does not read
   server `instructions`. A retry after withdrawing the endpoint sends an empty
   server list and omits the introduction.
4. applies the Turn's model, thinking level and mode with
   `session/set_config_option`, and waits for each reply to report the
   requested value before the prompt is written.

The user's normal Antigravity setup (skills, MCP servers, settings) is loaded.
A permission request for one of the endpoint's own tools
is allowed once without a Request in every mode. The adapter recognizes
the exact `mcp_bytebite-code_<tool>` name or the `call_mcp_tool` wrapper
seen in 1.5.31. For the wrapper, `args` and `rawInput` must agree on the
exact server, known tool and argument object. An incomplete or ambiguous
wrapper follows the ordinary permission rules. With the endpoint attached,
the transcript keeps the MCP identity and arguments through a status-only
update. This avoids treating an agent message as a shell command. A display
title alone cannot identify a tool. When a refused server entry is removed
on fallback, both its credential and its single-use exemption are withdrawn
for the rest of the runtime. The adapter scrubs the credential from
everything the agent prints.
Antigravity ends a tool call after 3 minutes, so the endpoint holds a
waiting call (`wait`, `task_wait`, a waiting `delegate`) at most 170 s.
The adapter passes no `--dangerously-skip-permissions` flag.

A ready runtime serves compatible Turns of the same Session under the
[runtime lifetime rules](provider-runtime-lifetime.md#runtime-and-attachment).
All Turn settings can be changed on a live runtime, so a follow-up with
different settings reuses the process.

## Capabilities

| Capability | Value | Basis |
| --- | --- | --- |
| Continuation (follow-up, resume after restart) | yes | `session/load` in a fresh process restored context (observed) |
| Interrupt (Stop) | yes | `session/cancel` during a pending approval and a running command (observed) |
| Approvals | yes | `session/request_permission` with allow once and deny (observed) |
| Questions | yes | A form `elicitation/create` request from the `ask_question` tool, sent because the client offers form elicitation (observed with 1.5.20). Without that capability the agent writes the question into the chat and ends the Turn (observed) |
| Input into a running Turn | yes | A second `session/prompt` steers the running Turn (agy's documentation; observed with 1.5.25): see [input into a running Turn](#input-into-a-running-turn). The user's steer from the composer and the app's own input take the same route (D-83); the user's steer has run against the scripted agent only |
| Rollback | no | Antigravity cannot rewind its conversation (T3 user doc) |
| Fork | yes | [Latest completed Turn only](session-fork.md) |
| Compaction | yes | The prompt `/compact`; `end_turn` without message text is a completed compaction, a reply is a failed one ([compaction](idle-compaction.md), GEN-73; scripted) |
| Attachments | yes | `promptCapabilities.image` and `embeddedContext` (observed in `initialize`); mapping follows [message attachments](message-attachments.md) |
| Title generation | later | `session_info_update` reports a title (observed); the separate title model is decided per [Projects and Sessions](projects-and-sessions.md) |

## Runtime modes

| App mode | Antigravity behavior |
| --- | --- |
| Ask (default) | Native mode `default`: asks before edits and commands, under the user's own Antigravity permission settings. A write inside the process's temporary directory ran without a request (observed); the same write in another folder asked. |
| Auto | Native mode `auto`. Remaining approvals go to the user. |
| Full access | Native mode stays `default`. The adapter answers each approval with the `allow_once` option itself, following T3 Code for the `agy` CLI. Questions still wait for the user. |
| Plan (engine interaction mode only) | Native mode `plan`. The app offers no Plan control (D-60); a Session saved in Plan leaves it when any permission is chosen. |

GEN-399 supersedes D-70. ACP provides no enforceable Read only mode here. The adapter never answers with
an `allow_always` option and never shows one, so no permission rule is saved.
An approval offers Allow once and Decline, each only when the agent offered it.

## Entities

- **Conversation reference:** a new Session keeps the `sessionId` from
  `session/new` when the first prompt is accepted. A fork binds the separate
  `sessionId` returned by `session/fork` before sending its first prompt.
- **Request:** an approval or question with its own app id. The adapter keeps
  the native JSON-RPC request id exactly as received; Antigravity sends string
  ids. It also keeps the tool call id and the offered options.
- **Question:** one form is one question card. A field with choices is one
  question, single or multiple choice as the form says, shown in key order
  (`q1`, `q2`, …). Its `<key>_other` text field is that question's own-words
  answer, not a question of its own. A text field alone is a question to type
  an answer to. The answer goes back under the form's keys with the choices'
  native values. A form with any other kind of field, or a URL elicitation, is
  declined, and the agent then asks in the chat. The `ask_question` tool call
  is not shown as work. A permission request whose tool call id starts with
  `interaction_` is also read as a one-choice question (read from T3 Code for
  older runtimes; not observed with 1.5.20).
- **Turn model selection:** the base model value and thinking level from
  `configOptions`, and the mode. The thinking levels offered are those the
  agent lists after the model is selected.

## Checks

| Check | How |
| --- | --- |
| Install | Search `PATH` and `~/.local/bin` for `agy`, or use the instance's configured path. |
| Version | `agy --version` prints the bare version. 1.5.20 is the floor. |
| Sign-in and models | `agy models`: a list proves access and gives the catalog. Model ids with a `-minimal`, `-low`, `-medium`, `-high`, `-xhigh` or `-max` suffix group under one base model with those thinking levels. A model listed without a thinking level is not offered, because every Turn names one. No conversation is created. |
| Plan usage limits | `agy usage --json` prints the account's quota groups, read after each successful check and while Usage is open ([usage limits](usage-limits.md#sources), GEN-318). No conversation is created. |

Checks never start a Turn, write a transcript or start a login.

## States and transitions

| State | Trigger | Next state | Side effects |
| --- | --- | --- | --- |
| Launching | Process started, `initialize` verified, session opened, settings acknowledged | Ready | Version recorded |
| Launching | Spawn failure, `initialize` error, unsupported protocol, `session/load` error or refused setting | Failed | Specific message. No prompt written. No replacement conversation |
| Ready | Prompt written | Running | — |
| Running | `session/update` | Running | Items created or updated with stable identities |
| Running | `session/request_permission` or a form `elicitation/create` | Waiting | Approval or question shown. Stop remains available |
| Waiting | User answers and the response is written | Running | Response submitted once |
| Running or Waiting | Stop | Stopping | `session/cancel` sent. Each pending approval is answered `cancelled` and each pending form `cancel` |
| Stopping | `session/update` | Stopping | Read as while Running: the agent fails the calls the cancel ended (observed), and a call failed after Stop shows interrupted, as T3 Code shows it |
| Stopping | Prompt result `cancelled` | Ready | Turn settles Interrupted |
| Stopping | 10 seconds pass without the result | Closing | Settle Interrupted, then end the process tree |
| Running | Prompt result `end_turn`, `max_tokens` or `max_turn_requests` | Ready | The Turn completes, as in T3 Code, and usage is published. A reason other than `end_turn` adds a notice naming it |
| Running | Prompt result `refusal` | Ready | The agent's exhausted quota: the Turn fails as a limit failure with "You have reached your Antigravity quota for this period." and no reset, as T3 Code maps it ([limit recovery](limit-recovery.md#provider-detection), GEN-72) |
| Running | Prompt answered with an error | Ready | The Turn fails with the agent's message |
| Running | Protocol failure or process exit without a prompt result | Closing | Turn fails with the reason; Requests expire |
| Closing | Owned process tree gone | Gone | Owned-runtime record removed |

During `session/load`, the agent replays saved history as updates before it
replies. The adapter drops every update that arrives before the load reply.

### Input into a running Turn

ACP v1 names no message for input during a running prompt, but agy defines
one: "Sending a prompt while a turn runs steers that turn instead of
starting a new one." The adapter uses it for the user's steer from the
composer (D-83) and for input the app composes, a delegated task's pushed
result ([session delegation](session-delegation.md#result-delivery), D-79).
The app's own input was observed live with agy 1.5.25
([findings](../reference/m2-subagent-flow-findings.md#eighth-round-antigravitys-push-at-its-edges-verified-live)).

- **Ready.** A Turn takes input from its first `session/update` on.
  Plan and compaction Turns never take steering.
- **Sending.** The input is written as one more `session/prompt` for the
  same session, at most one at a time.
- **Taken.** The prompt the Turn ran under answers `end_turn` within
  milliseconds while the new one stays open. That handover confirms
  delivery, ends the receipt deadline and frees the Turn for another
  steer. A later RPC error fails the Turn and retains the usage already
  reported as partial. Handover itself settles no tool call or request.
  A running command or subagent continues. The model finishes the answer
  it is writing and reads the input at its next step.
- **Refused.** The new prompt answers an error while the Turn's own still
  runs, as it does whenever a permission request or a question is open
  ("the running prompt is waiting for a permission or question answer").
  The input is refused with the agent's message and the Turn goes on as it
  was.
- **Unconfirmed.** No definitive receipt arrives within 5 seconds. The prompt stays
  tracked, so a later hand-over still moves the Turn to it.
- **Not taken.** The Turn's own prompt ends any other way while the input is
  unanswered (another stop reason, an error, or `cancelled` after Stop), so
  agy may run the input as work of its own. The Turn keeps its own outcome
  and usage (Interrupted after Stop), sends `session/cancel` and waits for the
  input's prompt to answer within the Stop limit. The input is Uncertain.
  Without an answer in time the runtime is closed; a runtime is never kept
  while such a prompt is unsettled.
- **The end.** The Turn ends with the response to the last prompt it was
  handed to, by every rule of the table above. Stop sends `session/cancel`
  as before, and that prompt answers `cancelled`.
- **Usage.** Each prompt's result counts only the model requests that
  ended under it, and one that was handed over before any ended states
  none. The Turn's usage is their sum.

A Turn that ends leaves no tool call running (GEN-302, 2026-12-07). A call
the agent never ended is settled before the Turn: interrupted when the Turn
is, as T3 Code shows a stopped command, otherwise unconfirmed, since nothing
reported its result ([durable history](durable-history.md)); a denied call
stays declined. A shutdown leaves them to startup recovery.

## Events

| Antigravity update | Item |
| --- | --- |
| `agent_message_chunk` | Assistant text, streamed |
| `agent_thought_chunk` | Reasoning |
| `tool_call` / `tool_call_update` with kind `edit` | File change, with the `diff` content as the change: a block without old text shows the new file's body, any other a patch between its old and new text. Line numbers count from the start of the text the agent sent |
| `tool_call` / `tool_call_update` with kind `execute` | Command, with its output from `rawOutput` |
| Other tool calls | Tool activity, titled from `title`. Expand to read captured input and output. The shared ACP adapter keeps up to 8,000 bytes of serialized input, including a notice counting any omitted bytes. |
| `plan`, or `tool_call` / `tool_call_update` named `update_steps` | Turn tasks under [Turn progress](turn-progress.md), shown in the composer tray (D-60). `update_steps` is not shown as a tool item |
| `usage_update {used, size}` | Latest context usage |
| Prompt result `usage` | Turn usage, summed over the prompts of a Turn that took input. Add cached reads to input. Output already includes thinking. When present, `totalTokens` must equal inclusive input plus output. A malformed report prevents the Turn from counting as complete |
| `available_commands_update` | Slash commands for the [Slash menu](slash-menu.md) when that lands |
| `config_option_update`, `session_info_update` | No item |

Tool text is bounded as for the other adapters.

## Invariants

1. No prompt is written before `initialize` was verified, the session was
   opened and every requested setting was acknowledged.
2. Every response to an agent request echoes that request's id unchanged and is
   written at most once. An answer after Stop or Turn end is refused without a
   write.
3. Stop never answers a pending approval with allow.
4. The adapter never selects an `allow_always` option.
5. Updates replayed by `session/load` never become new history.
6. A missing conversation on `session/load` fails the Turn, keeps the user's
   text and creates no new conversation.
7. Checks create no conversation and start no login.
8. Saved history is readable without launching Antigravity.
9. A second prompt is written only into a Turn seen running, never after
   Stop, and never while another one is unsettled. A Turn ends only with
   the response to the prompt it runs under.

## Failure modes

| Failure | Required behavior |
| --- | --- |
| Executable missing or not runnable | The check names the path or folders searched. Sending is refused. |
| Not signed in | `agy models` or `session/new` fails with an authentication error. Show the cause; never start a login. |
| Older release | Dismissible warning; work proceeds under the protocol checks. |
| Malformed or oversized frame | Protocol error; the Turn fails; the process is cleaned up. Frame limit as for Codex. |
| Process exits without a prompt result | The Turn fails ("ended without a result"); pending Requests expire. |
| Upstream error ending as `end_turn` | Following T3 Code, the adapter reads the agent's native session log for the error and its reset time, such as a used-up quota. If the log is unreadable, a Turn with no output says so. The first slice only says so; reading the log is not built yet. |
| App quits mid-Turn | On relaunch, the owned runtime is reaped before any send; the Turn is interrupted; the Session stays continuable through `session/load`. |

## Acceptance scenarios

A scripted ACP peer exercises the production client and adapter through a real
process. It covers fragmented lines, string and number request ids, approvals
answered each way, a question form and a question through the permission
method, Stop during a pending approval, a pending form and a command (the
command ending interrupted), exit
without a result, load replay and a missing conversation on load. For input
into a running Turn it covers a prompt the agent takes (the command runs
on, both prompts' usage is counted, the pushed prompt's response ends the
Turn), one it refuses, and a Stop after one. The headless live suite
(`cargo test -p bytebite-code-codex --test delegation_live -- --ignored`) runs a
Codex child's result into a real Antigravity Turn.

Live acceptance needs the owner's word for the model (D-63 covers only Claude
and Codex models). The owner approved Gemini 4 Hydrogen at low or medium
thinking for it on 2026-11-30. Native cases AL1–AL6
([native guide](../testing-native.md#commands-and-prerequisites)) repeat first
message, follow-up, restart and resume, one approval each way, Stop during an
approval and during a command with process cleanup, and one question, in a
disposable workspace with the real CLI at low thinking.

## Later slices

[Usage history](usage-history.md), skills in the
composer, provider-native subagent batches (see
[provider subagents](provider-subagents.md)) and title generation follow the
first slice, each under its own spec. So do several Antigravity accounts (the
first slice has the one installed CLI and its sign-in) and the terminal
commands onboarding suggests for a missing or signed-out CLI. Native CLI
updates follow [provider updates](provider-checks.md#provider-updates).

## Differences from the reference

- T3 Code installs and signs in to its own managed Antigravity runtime (P5,
  Later). ByteBite Code uses the user's installed `agy` and its existing sign-in.
- T3 Code builds its ACP client from the published ACP schema in TypeScript.
  ByteBite Code writes the client in Rust (D-1).
- T3 Code at the pinned commit reads questions from `interaction_` permission
  requests with one choice and no free text. The installed `agy` 1.5.20 asks
  through form elicitation, with several questions, multiple choice and an
  own-words answer, so ByteBite Code answers forms.
- T3 Code at the pin sends Antigravity nothing during a running prompt.
  ByteBite Code sends the user's steer and the app's own input as a second prompt
  (D-79, D-83).

## Open questions

None. The owner settled scheduling, the `auto` mode and the protocol on
2026-11-30 (D-70): the package starts now, `auto` is not offered in the first
slice, and the adapter uses ACP through a shared client crate.
