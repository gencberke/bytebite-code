# Claude Code

Status: agreed

D-44, [GEN-14](https://linear.app/gencberke/issue/GEN-14) and [GEN-15](https://linear.app/gencberke/issue/GEN-15).

Source: Anthropic's Claude Code and Agent SDK documentation, the installed CLI 2.1.311 (including four approved live Turns) and the pinned Python Agent SDK, as recorded in [Claude Code protocol findings](../reference/claude-protocol-findings.md). T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts`, read for comparison only.

## Purpose

The Claude Code adapter lets a Session use the user's installed Claude Code as
its provider, with the same guarantees the [Codex](codex.md) adapter gives:
durable Sessions, explicit follow-ups, restart and resume, approvals, questions,
Stop and owned processes. It translates Claude Code's native stream into the
provider-neutral events and controls the engine already uses. It does not
sign in to Claude Code or edit the user's Claude configuration. It uses the
sign-in the user already has in the terminal. Provider updates follow the
shared [provider version policy](provider-checks.md#version-compatibility).

Provider instances, their settings UI and the registry are covered by
[provider registry](provider-registry.md) and
[passive provider checks](provider-checks.md); this spec covers what a Claude
Code instance does.

## Interface

The adapter runs the installed native `claude` executable as a child process in
non-interactive mode with newline-delimited JSON on stdin and stdout:

- stream-JSON input and output with partial messages, so text streams;
- `--permission-prompt-tool stdio`, so approvals and questions arrive on the
  same pipe as control requests and are answered there;
- an explicit `--permission-mode`, `--model` and `--effort` on every launch;
- `--session-id <app-chosen id>` for the first launch and
  `--resume <conversation reference>` for a replacement runtime;
- the user's normal Claude Code setup (CLAUDE.md, skills, plugins, hooks, MCP
  servers) is loaded, as in the terminal; only the permission mode and the
  `--disallowedTools` list for plan transitions (see runtime modes) are always
  overridden;
- when the app's [agent endpoint](session-delegation.md#agent-endpoint) is
  running, `--allowedTools mcp__bytebite-code__*`, and after `initialize` and
  before the first prompt an `mcp_set_servers` control request that adds the
  `bytebite-code` server with its URL and the attachment's credential header.
  The credential is never an argument, an environment value or a file, the
  adapter scrubs it from everything Claude Code prints, and control replies
  are never logged whole. In Plan mode Claude Code asks for the endpoint's
  tools despite the rule, and the adapter allows exactly those itself;
- `CLAUDE_BASH_MAINTAIN_PROJECT_WORKING_DIR=1` in the launch's `--settings`
  environment. Claude returns to the workspace after each main-session Bash
  or PowerShell command so a `cd` cannot change the next prompt's `system/init`
  directory. Use `cd subdir && command` within one call when needed;
- `--settings` setting `MCP_TOOL_TIMEOUT` to 300 s (with
  `CLAUDE_CODE_ENABLE_TODO_TOOLS`), since Claude Code ends a call to an HTTP
  server after 60 s by default and the endpoint holds a waiting call
  (`wait`, `task_wait`, a waiting `delegate`) up to 240 s for Claude Code.

Each launch first sends an `initialize` control request and verifies the reply
before the first user message is written. A ready attachment serves compatible
Turns in the same Session under the [runtime lifetime rules](provider-runtime-lifetime.md#runtime-and-attachment). Wire parsing, native ids and response
payloads stay inside the adapter.

Claude Code 2.1.311 is the floor in the
[provider version policy](provider-checks.md#version-compatibility). The adapter
sends the standard `interrupt` request with no optional fields. A negotiated
extension such as `interrupt_receipt_v1` would need adapter support before use.

## Capabilities

| Capability | Value for M1 | Basis |
| --- | --- | --- |
| Continuation (follow-up, resume after restart) | yes | `--resume`; same id and context kept, missing conversation fails visibly (observed) |
| Interrupt (Stop) | yes | `interrupt` control request; live success receipt, terminal result and cleanup observed on 2026-11-16 |
| Approvals | yes | `can_use_tool` over stdio (observed allow and deny) and MCP consent forms via `elicitation` (scripted) |
| Questions | yes | `AskUserQuestion` arrives as a `can_use_tool` request (observed) |
| Steering a running Turn | yes | The user's steer from the composer and the app's own input take the same route (D-83; the user's steer was off from 2026-12-08 until the owner asked for it on 2026-12-14). A `user` frame with `priority: "next"` on stdin: Claude reads it in the same Turn once the running tool calls finish, and no tool is cancelled (observed live on 2026-12-08, [findings](../reference/m2-subagent-flow-findings.md#claude-code-a-user-frame-with-priority-next-verified-live)). `command_lifecycle` `started` for its uuid is the receipt. A steer the app composed (a delegated task's result, D-79) also carries `isSynthetic` and `client_composed`. Never `now`, which interrupts. Plan Turns, background wakes and compaction Turns open no steering. When Claude starts a waiting user steer after a successful result, the matching lifecycle receipt opens a [separate Turn](session-continuation.md#steer-an-active-turn) on the same runtime (GEN-354). Each Turn keeps its own result usage. Agent messages and synthetic deliveries remain in the original Turn and sum per-result `usage`. Claude reports running totals in `modelUsage` and cost. If Claude does not start it within 5 s, refuses it, or the result was a failure or a Stop, it is withdrawn (`cancel_async_message`) and a turn Claude began for it is stopped, as before. Scripted peer, and live through the adapter on 2026-12-08, the continued Turn included ([findings](../reference/m2-subagent-flow-findings.md#sixth-round-a-parent-and-its-child-on-different-providers-verified-live)). The launch sets `MCP_TOOL_TIMEOUT` to 300 s through `--settings`, since Claude Code ends an HTTP tool call after 60 s by default (a 90 s call returned with it, observed live); a waiting call on the app's tools is held at most 240 s. |
| Rollback | no | resume-at-message exists in the SDK; exact Revert is gated separately ([GEN-42](https://linear.app/gencberke/issue/GEN-42)) |
| Fork | yes | [Completed replies](session-fork.md) with a native boundary or the latest completed Turn |
| Compaction | yes | The message `/compact`; `system/status` with `compact_result` and `system/compact_boundary` with its tokens settle it ([compaction](idle-compaction.md), GEN-73; scripted, live probe in the findings) |
| Attachments | yes | Native image and document text blocks in the [message attachment spec](message-attachments.md) |

## Runtime modes

D-7 prefers shared modes; the owner's intent is one shared **Full access** mode
for every provider. Decided on 2026-11-15 (D-44):

- The first Claude slice (GEN-15) offered Claude Code's own modes: **Manual**
  (default; every action that needs approval asks), **Accept edits** and
  **Plan**. The CLI flag value `manual` is reported back as `default`.
- **Full access** came with mode changing
  ([GEN-19](https://linear.app/gencberke/issue/GEN-19)) for Codex and Claude
  at once, mapped to Claude `bypassPermissions` and Codex `danger-full-access`;
  it is connected (see below).
  The middle modes stay provider-native, because Codex's sandboxed
  workspace-write has no proven Claude equivalent.
- Auto and Don't ask are not offered in M1. Persistent always-allow rules stay
  off.

Historical evidence questions before the mode extension. The initial reading
of [permission modes](https://code.claude.com/docs/en/permission-modes) left the
following unobserved; the dated verification below supersedes that status:

- How the mode is requested: `--permission-mode bypassPermissions` (read; the
  docs call `--dangerously-skip-permissions` equivalent). Whether a running
  session can switch into it without `--allow-dangerously-skip-permissions` at
  launch (read: it cannot), and how the mode is enforced at launch.
- How it is verified: whether `initialize`'s `current_permission_mode` and
  `system/init`'s `permissionMode` report `bypassPermissions` (unobserved).
- Whether policy can forbid it: managed settings
  `permissions.disableBypassPermissionsMode: "disable"` (read); what the CLI
  reports when the request is refused (unobserved). Root or `sudo` and
  `--restricted` refuse it (read).
- What still applies inside it: deny rules (read: yes), hooks (unknown), actions
  no mode auto-approves such as dangerous `rm` (read: still prompt or deny),
  plan-mode blocks in `-p` runs (read: kept), and whether non-interactive runs
  show the first-use warning (read: no dialog).

GEN-399 offers Read only, Ask (default), Auto and Full access. Read only
launches with `dontAsk`, only Read, Glob and Grep as built-in tools, strict
MCP configuration and disabled hooks. Changing this tool set requires a new
process. Ask uses `manual`, reported as `default`. Auto uses native `auto`
and leaves remaining approvals to the user. The adapter checks the effective
mode before proceeding. The separate Plan flag uses native `plan` except
when Read only takes precedence. In Plan the
UI labels that effective permission as Plan. The app offers no Plan control
(D-60); a Session saved in Plan leaves it when any permission is chosen, which
restores the selected execution permission on the next accepted message. Queued messages retain the
modes captured when accepted, including across restart.

Full access launches directly with `--permission-mode bypassPermissions`. On
a compatible live runtime it is requested through `set_permission_mode`, with
the same acknowledgement and fallback rules as other permission changes.
`initialize` must report the selected launch mode. `system/init` and later
permission reports must match the Turn's mode. Restrictions are never removed
or retried in a broader mode. Model-driven EnterPlanMode is statically disallowed;
ExitPlanMode is disallowed outside Plan. In Plan its callback produces a durable
Plan Item and is denied with instructions to await a user-selected later Turn.
This preserves explicit user control over the transition to implementation.

The [permission modes reference](https://code.claude.com/docs/en/permission-modes)
was read again on 2026-11-16: explicit deny rules apply in bypass mode, managed
settings can disable it, and some interaction/restriction checks still apply.
See [provider work modes](../testing-native.md#provider-work-modes) for the
checks that exercise those restrictions and record installed observations.

## Entities

- **Conversation reference:** Claude Code's session id. The adapter generates
  it before the first launch and passes it with `--session-id`; it becomes the
  Session's provider conversation reference only after `system/init` reports
  the same `session_id` (observed). A Session whose first Turn ended before
  confirmation is not continuable, as for Codex.
- **Request** is an approval or question with its own app id. The adapter keeps
  the native `request_id` from the control envelope. Tool approvals and
  questions also retain the separate `tool_use_id` and the original input.
- **Turn model selection:** records the model value the user chose (as listed
  by `initialize`, for example `opus` or `haiku`), the resolved id the provider
  reports (`resolvedModel` in the catalog, `model` in `system/init`), the
  effort and the runtime mode.

## Launch and verification

`system/init` reports workspace and model after a prompt is written and before
model output, including on a reused process. Verification is therefore split:

| Step | When | Required behavior |
| --- | --- | --- |
| Executable | Before launch | The executable chosen by the latest successful check; its version is re-read before accepting a message (D-33). |
| Mode | `initialize` reply, before the message | `current_permission_mode` must equal the selected mode (`default` for Ask). Otherwise fail before writing the message. The user's `defaultMode` (here `auto`) is never inherited. |
| Workspace | `system/init`, before accepting output | The child's working directory is the Session's workspace. `cwd` must equal it after both are resolved to canonical paths (`/tmp/x` is reported as `/private/tmp/x`). |
| Model and mode | `system/init`, before accepting output | `model` must equal the Turn's requested model or its resolved id, and `permissionMode` must equal the Turn's selected mode. Later mode reports must also match. Claude does not report effective effort. |
| Mismatch after the message | — | Send `interrupt`, discard any output, fail the Turn with the mismatch, keep the user's text, and do not store a conversation reference from that run. |

The check path (install, version, sign-in, catalog) always uses safe mode, no
tools and no session persistence; Turns load the user's normal setup.

Every Claude process the app starts, the sign-in included, gets the app's
environment without `CLAUDECODE` and `CLAUDE_CODE_*`. A Claude Code session
sets those for the shells and tools it runs, so an app started from an agent's
shell would otherwise start each `claude` as part of that session; an app
started from the Dock has none of them. A named profile's `CLAUDE_CONFIG_DIR`
is set after this filter, and an inherited `CLAUDE_CONFIG_DIR` is kept
([GEN-298](https://linear.app/gencberke/issue/GEN-298)).

Because every launch passes an effort, the catalog lists only models that
report effort levels. A model without them—whether omitted (Claude Code 2.1.311
lists Haiku 4.5 so) or reported as an empty list—is left out rather than failing
the check. The owner ruled out support for such Claude models on 2026-12-23
([GEN-242](https://linear.app/gencberke/issue/GEN-242)). This differs from T3
Code and does not change how [OpenCode](opencode.md) learns effort levels.
A catalog with no model that reports effort levels fails the check.

On a compatible live runtime, a follow-up sends a control request for each
changed setting before writing the prompt. `set_model` carries the resolved
model id and `apply_flag_settings` carries `settings.effortLevel`, following
T3 Code at the pinned commit. `set_permission_mode` carries the provider mode
(`default` for Ask). Each request has its own id and waits up to 15 seconds
for matching success. An unchanged follow-up sends no settings controls. A
refused or timed-out value is unconfirmed on that runtime and must be
acknowledged again before a later prompt can use it. The engine follows the
[replacement and pin rules](provider-runtime-lifetime.md#settings-on-a-live-runtime).
Entering or leaving Plan requires a new runtime because the tool restrictions
are launch arguments.

## States and transitions

| State | Trigger | Next state | Side effects |
| --- | --- | --- | --- |
| Launching | Process started, `initialize` succeeded, mode verified | Ready | Version and mode recorded |
| Launching | Spawn failure, `initialize` error, mode mismatch, or exit with an error `result` (for example a missing conversation) | Failed | Specific message; no user message written; no replacement conversation |
| Ready | Launch checks or live settings acknowledgements complete, user message written | Starting | — |
| Starting | `system/init` matches workspace, model, permission mode and conversation id | Running | Resolved model recorded; first Turn stores the conversation reference |
| Starting | `system/init` mismatch | Stopping | `interrupt` written; Turn will fail with the mismatch |
| Running | Text, thinking, tool use or tool result | Running | Items created or updated with stable identities |
| Running | `can_use_tool` or supported `elicitation` control request | Waiting | Request created and shown; Stop remains available |
| Waiting | User answers and the response is written | Running | Response submitted; a matching tool result confirms a tool response, and a matching successful Turn result settles MCP consent |
| Waiting or response submitted | `control_cancel_request` for that request | Running | Request cancelled; an accepted answer is retained with uncertain delivery, and later answers are refused |
| Running or Waiting | Stop | Stopping | Pending answers revoked; `interrupt` written |
| Stopping | A matching `result` arrives | Ready | A confirmed completion racing Stop stays Completed. Other matching results settle Interrupted. The attachment can be reused after the prompt was verified. |
| Stopping | Deadline passes | Closing | Settle Interrupted, close stdin, then escalate signals as [a working process ends](#ending-a-claude-process). |
| Running | Matching `result` with a confirmed prompt authentication rejection | Closing once background work ends | Fail the Turn and notify the engine for this instance. Keep the process for ongoing tasks and their final output reads. A follow-up uses a fresh process. |
| Running | Other matching `result` | Ready | Publish the outcome and final usage. The attachment can take a compatible follow-up. |
| Running | Protocol failure or process exit without `result` | Closing | Fail the Turn with the reported reason and expire its Requests. |
| Closing | Owned process tree confirmed gone | Gone | Remove the owned-runtime record. |
| Cleaning | Cleanup fails | Blocked | Record kept; new work blocked until recovery succeeds |

### Ending a Claude process

Every Claude Code using one configuration directory shares one stored login,
and its refresh token is replaced on each renewal. A process killed after the
server issued a new token and before it saved it leaves the next process a
refused token, after which the CLI signs out every Claude Code using that
login, the user's terminal included. That cause is read from the CLI 2.1.330
code, not observed ([GEN-298](https://linear.app/gencberke/issue/GEN-298)).
So when the app is done with a Claude process it lets the process end by
itself before the owned job's kill sweep, which still ends every descendant:

| Process | How it ends |
| --- | --- |
| Idle: a check's or usage read's runtime after its answer, a slash-menu read's runtime, a Turn runtime released, closed as quiet or stale, replaced for a launch setting or closed at Quit while no Turn is working; a title request past its own end | Close stdin. Up to 3 s for it to exit, then SIGTERM to every process of its job, up to 2 s more, then the kill sweep (at most 2 s). |
| A version or `auth status` probe past its own end | It reads no input, so closing stdin asks nothing: SIGTERM at once, up to 2 s, then the kill sweep. |
| Working: a Turn that ended without Claude confirming it stopped (an unanswered Stop, Quit or a failure during the Turn) | Closing stdin does not end it, so it gets SIGTERM at once and the 700 ms the app gave it before, then the kill sweep. |
| Cancelled work, such as a check or usage read aborted at Quit, Recheck or Rename | SIGTERM at once, up to 2 s (700 ms for a working runtime), then the kill sweep. |
| Sign-in | It ends by itself when the browser returns; a cancelled sign-in is ended at once. |

The waits run on a blocking thread while the process's output is drained,
never under the engine lock. While SIGTERM's grace runs, the app watches only
the processes it signalled and looks for new ones in the job once they are
gone, since searching the job asks about every process on the Mac. A cleanup
whose caller is cancelled mid-way still finishes before that caller does, so
whatever awaited the cancelled work waits for the process too. A Stop Claude
confirms keeps the runtime and ends no process. A Turn settles before its
runtime is released, so an unanswered Stop still settles Interrupted at its
3 s deadline; a follow-up then waits for that cleanup as before, at most
700 ms and the kill sweep. Quit after an unanswered Stop does not wait for
that deadline: the Turn ends at once and its process is ended as a working
one. A version or `auth status` probe and a title request have usually
exited by the time their cleanup runs, so their grace applies only after a
timeout or a failed read.

Quit's worst case for a Claude process is 7 s, inside its 10 s limit: a
runtime's 3 s, 2 s and 2 s sweep. A slash menu read Quit stopped is let end
the same way; Quit waits 2 s for it, then aborts it and waits for the abort,
which lets its process's cleanup finish within the same 7 s from the stop.
Cancelled checks and usage reads take at most 2 s and the sweep (GEN-298,
sixth outside review). Every line the app writes to Claude's input reaches it
whole, also when the wait writing it is dropped, as the idle wait's refusal
of a request is whenever the engine takes an event.

Claude's background roster and task notifications update a separate Session
task even during live settings acknowledgement and after the originating Turn
settles. Turn Stop interrupts the prompt. Task Stop and output use Claude's
task controls. See [runtime lifetime](provider-runtime-lifetime.md#slice-5-engine-and-host).

## Result correlation

An accepted user message carries a fresh prompt `uuid`. Claude Code versions
that support it echo that uuid (`user_message_uuid`, `user_message_uuids` or a
`command_lifecycle` frame); older ones echo nothing. A `result` settles the Turn
unless the frame itself proves it belongs elsewhere:

| `result` frame | Handling |
| --- | --- |
| `session_id` names another conversation | Fails the Turn ("Claude reported a result for another conversation"); while Stopping it is the interruption. An error result before `system/init` keeps its own message, as for a missing conversation. |
| Echoes uuids that exclude this prompt | Ignored; the Turn waits for its own result. |
| No echo, `origin.kind` not `human`, after this live attachment has echoed any of its prompts | Ignored. |
| No echo, `origin.kind: task-notification`, `producer: session-task`, and a run ID | Ignored by the user Turn. The provider identified a separate task run. |
| No echo, `origin.kind: task-notification`, `num_turns: 0` | Ignored: a notification that ran no model turn cannot be this prompt's answer. |
| Anything else, including results without `origin`, echo or `session_id` | This Turn's. A `num_turns` of 0 alone never discards a result. |

Root text or user frames identified as belonging to a different prompt or
conversation are ignored as well. Blocking requests still follow their own
verification rules.

When a known background task emits a terminal notification, the adapter
looks for a root continuation from that same live conversation. Notification
or roster changes alone do not start a Turn. If Claude starts a run while the
Session is idle, its first frame waits for the saved provider-origin Turn.
The adapter uses the existing attachment and drives its Requests and Stop
without writing a user prompt. When a compatible user Turn wins admission
first, the adapter accepts leading Claude work on the admitted Turn and waits
for the user's own result to settle it.

Source: T3 Code `bbdc7dc`, `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts`
(`isClaudeResultForOtherTurn`, the result-text fallback). Installed Claude
completed two Turns with only the user's message visible (GEN-243); their raw
frames were not kept, so the cause is not established. The result-only reply
and correlation rules cover both a reply carried only by `result` and a foreign
result settling the Turn.

## Events and controls

The adapter emits normalized provider events. `ModelResolved` is an additive
metadata event after complete `system/init` verification: it records the resolved
catalog id on the Turn while retaining the requested alias and effort. Older
stored headers without this optional field remain readable.

| Native input | Provider event |
| --- | --- |
| `claude --version`, read before launch | `VersionDetected` (version) |
| Fully verified `system/init` | `ModelResolved`; first Turn also emits `ConversationConfirmed` |
| `stream_event` text delta | `ItemDelta`; the complete `assistant` text block gives a completed `ItemUpdated` without duplicating streamed text |
| Hosted tool input and redacted thinking | Accept hosted tool JSON deltas and ignore redacted thinking deltas. Neither creates a partial text Item. |
| Hosted calls in assistant snapshots | A supported `server_tool_use` opens a tool Item for advisor, web search or fetch, tool search, or code execution (including shell and text editor). Its first matching typed result updates the same Item by child, id and tool family. Replays and mismatches leave it alone. Client tools and approvals have separate identities. A typed error or a nonzero execution exit fails the call independently of the Turn. Show the exit code when reported. Hosted and client Bash show the first command line as the target and preserve the literal command, including outer whitespace, when expanded. A hosted shell stores the command once in its title. Only readable arguments and results belong in the transcript. Opaque payloads and signatures stay out. |
| Thinking, tool use, tool result, subagent messages (`parent_tool_use_id`) | `ItemDelta`, `ItemUpdated`. Thinking may arrive with empty text and only a signature (observed); an empty thinking block creates no visible Item. |
| An errored tool result for a tool use whose approval the user denied in ByteBite Code | The matching tool Item completes as declined with the provider's output. |
| A tool result that Claude Code itself rejected (for example `Blocked: standalone sleep …`) | The tool Item completes as failed with that text; no Request is created (observed). |
| Tool use of `Bash`, `Read`, `WebFetch`, `Write`, `Edit`, `MultiEdit`, `NotebookEdit`, `LS`, `Grep`, `Glob`, `WebSearch` or an `mcp__server__tool` | The tool Item carries an action (GEN-212): command, read, edit, list, search, web or MCP, with its file (relative to the workspace), pattern, URL, query or `server.tool` as target. Run summaries count HTTP(S) reads as web pages, separately from files and searches. `Bash` keeps its full command as the title and its `description` as the action's intent, which the timeline shows in place of verb and target. Other tools keep their name and no action. |
| Successful `Write` result with a matching structured `tool_use_result` of type `create` | The tool Item's action becomes create and the row reads "Created" with its existing file target. `Write` uses the edit action whenever the result leaves creation unconfirmed. |
| `can_use_tool` for any tool except `AskUserQuestion` | `Approval` |
| `can_use_tool` for `AskUserQuestion` (`requires_user_interaction` true or omitted, valid questions required) | `Question` |
| Supported `elicitation` for the verified Turn | `Approval` |
| Unsupported `elicitation` | Decline the request and add a notice with the reason |
| Response written to stdin | `ResponseSubmitted` |
| Matching provider tool result, or a matching successful Turn result for MCP consent, after response submission | `RequestResolved` |
| Provider explicitly withdraws the request | `RequestCancelled` |
| `result` | `Terminal` (completed, interrupted or failed). Frames after `result` (observed: `system/task_summary`) are drained and ignored. See [result correlation](#result-correlation). |
| Successful `result` without a completed final root reply | Result text completes the last unfinished root text Item when present, or creates one assistant message. Text preceding a root tool call is progress. A result-only answer after that call appears once, as does a final reply already delivered by the assistant. An empty result or a local command summary appears as a notice. A result with an explicit abort or failure reason retains that outcome even when the envelope claims success. |
| `system/api_retry`, `permission_denied`, `rate_limit_event`, `status`, `thinking_tokens`, `task_summary`, `post_turn_summary`, `ui_invalidate`, unknown frames | Ignored or shown as notices where useful; an unknown blocking request fails the Turn explicitly. |

| Engine control | Native action |
| --- | --- |
| `Answer` (approval option) | `control_response` echoing `request_id`. For tool permissions, allow with the original `updatedInput` or deny with a message (observed). For MCP consent use the actions below. |
| `AnswerQuestion` | `control_response` allow with `updatedInput` = original `questions` plus `answers` keyed by question text (observed) |
| `Interrupt` | `interrupt` control request |
| `Shutdown` | Close stdin, wait briefly, then end the owned process tree |

**Approval options.** The first slice offers "Allow once" and "Decline" only.
Observed suggestions are a persistent allow rule (`localSettings`, writes
`.claude/settings.local.json`), adding the workspace as a session directory,
and switching the session to Accept edits. None is offered: the first is a
persistent rule (off by decision), and the others widen access or change the
verified mode in the middle of a Turn. Respect `defaultToNo` and
`suppressAlwaysAllowRule` when present: never preselect or shortcut an approve
option. The title asks the question: "Run this command?", "Allow edit?",
"Allow this tool?" for an MCP tool, and "Allow *tool*?" for any other. Show the
command, file path, page, query or `server.tool` in the approval before the user
answers. Show a separate access path when `blocked_path` names a different
target. Details keep the provider's `description` and, except for a command,
the tool's input, cut after 8,000 characters with a line that says so.

**MCP consent.** Claude Code 2.1.311 sends `control_request` with subtype
`elicitation`, `mcp_server_name`, `message`, an optional `mode` and a
`requested_schema` for forms. An omitted mode is a form. The shared approval
card shows the server and prompt, and names the connector from `display_name`,
`title` or the server name. Details displays the form values sent by **Allow
once**.

Accept only forms the card can answer completely. The adapter uses an explicit
one-time value from `enum` or `oneOf`, or `false` for a recognized boolean
persistence field. It omits other optional values, including defaults. If a
form needs any other required input, the request is declined and the Turn
continues with a notice. URL requests, incomplete metadata and requests before
the Turn's workspace and model are verified use the same decline path.

The success envelope echoes `request_id`. **Allow once** sends `action:
accept` with the consent form values in `content`. **Decline** and **Cancel**
send `action: decline` and `action: cancel` without form data. An unsupported
request automatically gets `action: decline`; any other unsupported blocking
request fails the Turn without an answer, as compared with Codex in
[Provider registry](provider-registry.md#requests-a-turn-does-not-own). Session and persistent grants
are absent, following D-44 and T3 Code's Claude `onElicitation` at `bbdc7dc`.
The native form callback has no tool-use id or acknowledgement for each
answer. A successful `result` for the matching conversation settles answers
already sent. Stop and provider withdrawal remove the pending card and revoke
the ability to answer. A failed or missing result leaves delivery uncertain
for a submitted answer that was still pending.

**Questions.** Each native question maps to one Question: id from its position,
`header`, `prompt` from `question`, options from `label` and `description`,
`multiSelect` as given, free text allowed (sent as the answer value, never the
word "Other"), and not optional. A multi-select answer is sent as an array of
labels.

## Invariants

1. No user message is written before `initialize` succeeded and the reported
   launch mode matched. On a live runtime, every settings change for the Turn
   must also be acknowledged before the user message is written.
2. No model output is accepted before `system/init` confirmed workspace
   (canonical paths), model, permission mode and conversation id; a mismatch interrupts and
   fails the Turn and stores no conversation reference.
3. Every launch passes an explicit runtime mode.
4. A compatible follow-up uses the live process. A fresh process uses
   `--resume` with the stored reference. Both paths verify the matching
   `session_id` from the provider.
5. A missing or unreadable conversation fails the Turn with the provider's
   message and keeps the user's text; no new conversation is created.
6. Each Request answer echoes the native `request_id` of the same Request and is
   written at most once; an answer after cancellation, Stop or Turn end is
   refused without a write.
7. An approval answer never returns a permission suggestion; no rule is written
   to a settings file.
8. Stop never answers a pending approval with allow.
9. Streamed text plus the completed message produce one copy of the text.
10. A Turn settles on terminal evidence or a failure that ends its response
    path. A cleanup failure keeps the owned-runtime record.
11. Checks (install, version, sign-in, catalog) start no Turn, write no
    transcript, and run with customizations disabled.
12. Saved history is readable without launching Claude Code.

## Failure modes

| Failure | Required behavior |
| --- | --- |
| Executable missing or not runnable | Check reports it with the path searched: an installed provider lists every searched folder, a configured executable names its path. Send refused. |
| Not signed in | `auth status` reports `loggedIn: false`. Show the cause without starting a login. A status without `loggedIn` is an invalid status, not a sign-out (GEN-298, sixth outside review). |
| Prompt authentication rejected | Even when `auth status` succeeded, the prompt's last root assistant frame can report `error: authentication_failed`. A matching failed result with an absent or `api_error` terminal reason and an absent or 401 API status confirms it. Keep the provider notice and report the account recovery action on the Turn and to the engine for that instance. Text, a child error, Stop and a 403 do not establish this failure. Never start a login or resend the prompt automatically. |
| Older release | Dismissible warning. Work proceeds under the normal protocol checks. |
| `initialize` error or unknown reply shape | Turn fails before any user message; message names the version. |
| Live setting refused or unacknowledged after 15 seconds | Keep the prompt unsent. Replace an unpinned runtime and resume the Turn, or fail the Turn with the enforcement-conflict message and preserve the pinned runtime. |
| Workspace, model or permission mode mismatch in `system/init` | Interrupt, fail the Turn with both values, keep the text. |
| Malformed or oversized frame | Protocol error; Turn fails; process cleaned up. Frame limit as for Codex. |
| Process exits without `result` | Turn fails ("ended without a result"); pending Requests expire. This holds when a descendant keeps the output open: the Turn fails about a second after the Claude process exits. |
| App quits or crashes mid-Turn | On relaunch, the owned runtime is reaped before any send; the Turn is interrupted; the Session stays continuable. Claude Code leaves that Turn unfinished in its transcript. |
| Assistant frame with a nonempty SDK error | Show the diagnostic as a notice. It does not confirm delivery, count as work for limit recovery or become the final reply. |
| Model failure | Show the provider error list or nonempty diagnostic from the result. Use a generic failure message when Claude supplies neither. |
| Conversation missing on resume | Observed: exit 1, `No conversation found with session ID`, an error `result`. Failed Turn, text kept, no replacement. |
| Workspace deleted mid-Turn | The provider warns and shell commands fail; the adapter shows the warning; the Turn settles from `result`. |
| Usage | The engine records reported root usage and context under [Turn progress](turn-progress.md). The adapter only accepts final result totals for the first Turn of a fresh conversation. Follow-ups use usage attributed to that Turn’s own assistant messages. Desktop display and native verification are pending. |

## Acceptance scenarios

A deterministic external peer, `bytebite-code-scripted-claude`, exercises the
production adapter through a real process. The adapter and engine suites cover
fragmented and oversized lines, `initialize` success and verification failures,
partial plus complete text, tool results, approvals and questions, Stop during
work and during a pending approval, exit without a result, missing conversation
on resume and descendant cleanup on Stop. Native CS5 checks that output after
an interrupted result is discarded. The MCP consent test checks exact accept,
decline and cancel responses, automatic decline of URL and required-input
forms, and withdrawal on Stop. Native CS6 exercises the shared approval card.

Live acceptance, with its own owner approval, repeats first message, follow-up,
restart and resume, one approval each way, one question, and process cleanup in
a disposable workspace with the real CLI. The 2026-11-16 native acceptance
observed these flows with Haiku 5.5 / medium, including Stop in a fresh
conversation during a real foreground shell/sleep command and during pending
approval. Matching interrupt success receipts, terminal `result` frames and
owned-process cleanup are recorded in the [journey evidence](../journeys.md#gen-15-installed-claude-and-provider-selection).

## Differences from the reference

- T3 Code drives Claude Code through the TypeScript Agent SDK in Node. ByteBite Code
  speaks the same stdio protocol directly from Rust (D-1); a Node SDK sidecar
  is the fallback, not the plan.
- Both apply model and effort changes to the live runtime. T3 replaces the
  runtime for permission changes. ByteBite Code can apply them live when the launch
  tool restrictions stay the same. T3 also supports steering, rollback via a
  resume point, and fork.
- Session-scoped approval suggestions are not offered in the first slice.

## Owner decisions

Given on 2026-11-15 in the coordinating session; recorded as D-44.

1. **Live observation:** four `haiku` Turns approved and run. Approval allow
   and deny, a question and resume were observed; Stop was not (see
   acceptance).
2. **Customizations:** Turns load the user's normal Claude Code setup; the
   permission mode is always overridden.
3. **Runtime modes:** Manual (default), Accept edits and Plan in the first
   slice; shared Full access with GEN-19 after the open evidence above; no Auto,
   Don't ask or persistent always-allow rules in M1.
4. **Sign-in:** ByteBite Code uses the existing terminal sign-in (here a claude.ai
   subscription) for personal use and offers no login of its own. Anthropic's
   Agent SDK terms restrict third-party products offering claude.ai login;
   distributing ByteBite Code to others waits until the owner has checked them.
5. **Model list:** exactly as `initialize` reports it, resolved id recorded per
   Turn, no bundled manifest.
6. **Version policy:** D-54 defines [provider compatibility ranges](provider-checks.md#version-compatibility).

Open evidence, no owner choice needed: the undocumented
`pending_user_dialog_requests` field, whether `auth status` contacts the network,
and root/restricted-mode edge cases from the historical Full access list above.
Shared runtime ownership and live Stop are verified within the earlier recorded
2026-11-16 acceptance scope.

The 2026-11-16 mode extension connects Manual, Accept edits, Plan and Full access
in the real app. Installed Haiku 5.5 / medium verifies Plan → explicit later
implementation on the same conversation, exact workspace and outside-workspace
writes, and both initialization mode reports. Three isolated native cases verify
that `permissions.disableBypassPermissionsMode: "disable"` in project settings
refuses bypass before a model prompt, an Edit path deny rule blocks Write, and a
PreToolUse Write hook still runs and denies the write. These do not provision
MDM/managed settings or test destructive commands, root/sudo or `--restricted`.
The [journey record](../journeys.md#gen-15-and-gen-19-provider-work-modes) preserves
the build, wire evidence and limits; provisional visual and owner acceptance
remain separate.
