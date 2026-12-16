# Claude Code protocol findings

Investigation for [GEN-14](https://linear.app/gencberke/issue/GEN-14), first
recorded 2026-11-14 and revised 2026-11-15. It chooses how the engine drives
Claude Code and records what that interface can and cannot do. The
[Claude Code adapter spec](../specs/claude-code.md), agreed by the owner on
2026-11-15, turns the recommendation into behavior; this file is evidence, not
an implementation.

**Recommendation:** drive the installed native `claude` executable directly
from Rust through its documented non-interactive mode with stream-JSON input
and output, answering approvals and questions over the same pipe
(`--permission-prompt-tool stdio`). One runtime per Turn, like Codex. The
TypeScript Agent SDK in a bundled Node sidecar is the fallback if a Claude Code
release breaks the wire in a way that cannot be absorbed.

Every finding carries one of three labels:

- **Read:** stated in a document or source file named next to it.
- **Observed:** run locally in this investigation, with the command recorded.
- **Assumed:** a conclusion or expectation not yet backed by a run.

## Baselines

- ByteBite Code source as of 2026-11-15 on `main` (`4fe7cd5` plus uncommitted work
  from other sessions). Provider boundary read from
  `crates/bytebite-code-provider/src/lib.rs`, `protocol.rs`,
  `crates/bytebite-code-engine/src/provider_registry.rs` and
  `crates/bytebite-code-codex/README.md`.
- Installed Claude Code: `/opt/homebrew/bin/claude`, a symlink into the
  Homebrew cask `claude-code@latest` 2.1.311, a native `Mach-O 64-bit
  executable arm64` (observed with `file -L`). No Node runtime is involved.
- Official documentation retrieved 2026-11-15:
  [headless / programmatic CLI](https://code.claude.com/docs/en/headless),
  [Agent SDK overview](https://code.claude.com/docs/en/agent-sdk/overview),
  [TypeScript SDK reference](https://code.claude.com/docs/en/agent-sdk/typescript),
  [sessions](https://code.claude.com/docs/en/agent-sdk/sessions),
  [user input](https://code.claude.com/docs/en/agent-sdk/user-input),
  [permissions](https://code.claude.com/docs/en/agent-sdk/permissions),
  [permission modes](https://code.claude.com/docs/en/permission-modes),
  [hosting](https://code.claude.com/docs/en/agent-sdk/hosting) and
  [streaming input](https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode).
- Anthropic's Python Agent SDK at
  [`32e96114c1a5fea0fa794ce48ff04f96553d871f`](https://github.com/anthropics/claude-agent-sdk-python/tree/32e96114c1a5fea0fa794ce48ff04f96553d871f)
  as wire-shape evidence, not as a protocol promise.
- T3 Code at its pin `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, clean.
  Read only: `apps/server/package.json` and
  `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts`. Nothing was
  built, run or edited there.

No credential was read or printed. No configuration, installation or sign-in
was changed. The only user configuration read was the `defaultMode` key of
`~/.claude/settings.json`.

## Read in documentation

### Supported ways to drive Claude Code

- The Agent SDK overview compares four products. For an application in another
  language it says to run the CLI as a subprocess with `-p` and JSON output.
  The TypeScript and Python SDKs are libraries that "run the Claude Code
  binary".
- The hosting page: the SDK spawns a `claude` process and talks to it over
  stdio; one session is one subprocess that owns the shell, working directory
  and transcript files.
- The headless page documents `-p` with `--output-format text|json|stream-json`,
  `--include-partial-messages`, `--verbose`, `--resume`, `--continue`,
  `--permission-mode`, `--permission-prompts host|none`, `--allowedTools` and
  `--bare`. `--bare` is "recommended for scripted and SDK calls", will become
  the default for `-p`, and never reads OAuth or the keychain, so it requires an
  API key.
- The TypeScript reference documents the control protocol in enough detail for
  a direct client, and addresses one explicitly: "a client that drives the CLI's
  control protocol directly" may set `cancel_queued` on `interrupt`, and
  callers who "parse the wire protocol yourself" must treat a missing
  `pending_permission_requests` field as an older CLI. It documents the
  `control_request` envelope (`type`, `request_id`, `request`), the
  `control_response` echo of `request_id`, the `initialize` response
  (`commands`, `agents`, `models`, `account`, `claude_code_version`, fast-mode
  state), `pending_permission_requests` redelivery, and the open
  `capabilities` list in `system/init` for feature detection
  (`interrupt_receipt_v1`, `interrupt_cancel_queued_v1`, …).
- There is no standalone, versioned wire specification. The SDK source remains
  the most precise description of each frame.
- Claude ACP (a separate adapter that speaks the Agent Client Protocol) and the
  older engine-reuse candidates are surveyed in
  [engine reuse findings](engine-reuse-findings.md); neither is an Anthropic
  interface for this purpose.

### Turn, follow-up and resume

- A run's last stream line is a `result` message with text, cost, usage and
  session metadata; failures inside the run are reported as the result on
  stdout, invalid flags on stderr (headless).
- `system/init` reports model, tools, MCP servers, plugins and `capabilities`,
  and is first unless startup hook or plugin events precede it (headless).
- `--resume <session-id>` continues a specific conversation, found by ID in
  any project directory on this machine since v2.1.223. Transcripts live in
  `~/.claude/projects/<encoded-cwd>/<id>.jsonl` (or under `CLAUDE_CONFIG_DIR`).
  `--no-session-persistence` makes a run unresumable (headless, sessions).
- `--session-id <uuid>` lets the caller choose the conversation ID (CLI help).
- After SIGTERM, a resumed session leaves the interrupted Turn as it is; the
  next prompt drives the conversation unless
  `CLAUDE_CODE_RESUME_INTERRUPTED_TURN=1` (headless).
- With continued conversations, cost and usage figures are the conversation's
  whole total, not the last run's (headless).

### Approvals

- In v2.1.302 and later, `-p` runs with no mode start in Manual mode, which the
  SDK and settings call `default`. Calls that need approval are denied unless a
  hook, a `--permission-prompt-tool` or an SDK `canUseTool` host approves them
  (headless, permission modes).
- The Python SDK converts a `can_use_tool` callback into the CLI flag
  `--permission-prompt-tool stdio`, "so the CLI sends permission requests over
  the control protocol" (`types.py`, `_configure_can_use_tool`).
- A request is a `control_request` with `request.subtype: can_use_tool`,
  `tool_name`, `input`, `permission_suggestions`, `tool_use_id` and optional
  `blocked_path`, `decision_reason`. The answer is a `control_response`
  carrying `behavior: allow` with `updatedInput` (and optional
  `updatedPermissions`) or `behavior: deny` with a `message`. A
  `control_cancel_request` withdraws an outstanding request (SDK `query.py`,
  its tests, and the TypeScript `CanUseTool` reference).
- Permission prompts never time out. Request ID and tool-use ID are different
  identifiers (TypeScript reference).
- The TypeScript reference also exposes `defaultToNo` (open on the decline
  option, no one-key approve) and `suppressAlwaysAllowRule` (offer no
  persistent always-allow) on a request.
- Suggested permission updates can name a destination: `session`, `cliArg`,
  `userSettings`, `projectSettings` or `localSettings`. A `localSettings`
  suggestion returned in `updatedPermissions` writes
  `.claude/settings.local.json` and persists across sessions.
- Modes: `default` (Manual), `acceptEdits`, `plan`, `auto` (classifier),
  `dontAsk` and `bypassPermissions`. Allow, deny and ask rules and hooks are
  evaluated before the host is asked (permission modes, permissions).
- `--permission-prompts none` denies anything that would prompt and removes
  `AskUserQuestion`; denials appear as `permission_denied` system messages and
  in the result's `permission_denials`, which is the authoritative record.

### Provider questions

- Claude asks by calling the `AskUserQuestion` tool, which reaches the host as
  an ordinary `can_use_tool` request with that tool name (user input).
- Input: 1–4 questions, each with `question`, `header` (up to 12 characters),
  2–4 `options` of `label` and `description`, and `multiSelect`.
- Answer: allow with `updatedInput` holding the original `questions` and an
  `answers` object keyed by question text, valued by the chosen label, an array
  or `", "`-joined labels for multi-select, or the user's own text for an
  "Other" choice. An optional `response` replaces all answers with one free
  reply.
- `AskUserQuestion` is unavailable inside subagents, and must be listed if the
  caller restricts `--tools`.

### Stop

- `interrupt` is a control request. On CLIs advertising
  `interrupt_receipt_v1` (v2.1.205+), its response lists queued user messages
  in `still_queued`; with `interrupt_cancel_queued_v1` (v2.1.219+) a direct
  client may cancel them. On a clean interrupt the receipt arrives before the
  interrupted Turn's `result` (TypeScript reference).
- SIGTERM exits with 143, terminates running Bash process trees, records a
  running command as killed, and leaves the Turn without a result. An
  unanswered permission prompt stays unanswered; closing stdin first cancels it.
  SIGINT or `interrupt` ends the Turn instead (headless).

### Models, options and checks

- `initialize` returns `models`, each with `value`, `resolvedModel`,
  `displayName`, `supportsEffort`, `supportedEffortLevels`, and auto- and
  fast-mode support (TypeScript reference, `ModelInfo`).
- `setModel`, `setPermissionMode` and `applyFlagSettings` (including
  `effortLevel`) work mid-session in streaming input mode.
- `claude auth status` prints JSON by default (CLI help).

### Account terms

- The Agent SDK overview: "Unless previously approved, Anthropic does not allow
  third party developers to offer claude.ai login or rate limits for their
  products, including agents built on the Claude Agent SDK." Branding
  guidance forbids presenting a product as "Claude Code".

### T3 Code

- T3 depends on `@anthropic-ai/claude-agent-sdk` `^0.3.321`
  (`apps/server/package.json`) and passes `pathToClaudeCodeExecutable`,
  `permissionMode`, `resume`, `resumeSessionAt`, `includePartialMessages` and a
  `canUseTool` callback, and calls `interrupt()` (`ClaudeAdapterV2.ts`). It is
  evidence of SDK-level behavior, not of a raw-wire contract.

## Observed locally

All runs on macOS arm64 27.2 with Claude Code 2.1.311 and the existing
sign-in.

- `claude --version` → `2.1.311 (Claude Code)`. `claude --help`,
  `claude auth --help` and `claude auth status --help` list every flag cited
  here, including `--input-format stream-json`, `--permission-mode`
  (`acceptEdits`, `auto`, `bypassPermissions`, `manual`, `dontAsk`, `plan`),
  `--permission-prompts`, `--session-id`, `--resume`, `--fork-session`,
  `--safe-mode`, `--restricted`, `--setting-sources`, `--strict-mcp-config`,
  `--tools` and `--replay-user-messages`. Help does not list
  `--permission-prompt-tool` as an option; it is named only inside the
  `--permission-prompts` description.
- `claude auth status --json` (from an empty temporary folder) exited 0 in
  0.18 s with no stderr and created no files. Fields: `loggedIn` (true),
  `authMethod` (`claude.ai`), `apiProvider` (`firstParty`),
  `analyticsDisabled`, `projectsDirectory`, `configDirectory`, `email`,
  `orgId`, `orgName`, `subscriptionType`. Only field names and the three
  values above were retained.
- **Initialize without a Turn.** From an empty temporary folder:

  ```text
  claude -p --input-format stream-json --output-format stream-json --verbose --safe-mode --strict-mcp-config --tools '' --no-session-persistence --permission-mode manual
  ```

  stdin received exactly one line,
  `{"type":"control_request","request_id":"probe-1","request":{"subtype":"initialize"}}`,
  and was closed after the reply. Results:
  - One `system/ui_invalidate` frame, then a `control_response` after 0.27 s
    with `response.subtype: success`, `request_id: probe-1`, and
    `pending_permission_requests: []` and `pending_user_dialog_requests: []`
    on the wrapper.
  - Payload keys: `account` (`apiProvider`, `email`, `organization`,
    `subscriptionType`), `agents` (5), `commands` (55), `models`,
    `capabilities` (`ui_surface_v1`, `mcp_call_result_not_for_model_v1`),
    `claude_code_version` (`2.1.311`), `current_permission_mode` (`default`),
    `session_state` (`idle`), `fast_mode_state` (`off`), `output_style`, `pid`
    and remote-control flags.
  - Models: `default` → `claude-opus-5-5` ("Default (recommended)"), `opus` →
    `claude-opus-5-5`, `claude-fable-5-1[1m]` → `claude-fable-5-1`, `sonnet` →
    `claude-sonnet-5-5`, `haiku` → `claude-haiku-5-5`; each with effort levels
    `low, medium, high, xhigh, max` and auto-mode support.
  - No `system/init` was emitted before a user message. Exit 0 after 1.06 s,
    no stderr, no files in the folder, no leftover process.
- **Missing conversation.** The same command with `--resume
  3f1c2b9e-0d4a-4e6b-9a51-7c2d8e0f1a23` (a random UUID) in place of
  `--no-session-persistence`: exit 1 after 0.8 s, stderr `No conversation
  found with session ID: <id>`, one `result` frame with subtype
  `error_during_execution` and `is_error`, and no `control_response`. No
  project directory or transcript was created.
- **User default mode.** `~/.claude/settings.json` sets
  `permissions.defaultMode` to `auto`. This explains why the unflagged
  2026-11-14 run below reported `permissionMode: auto`, and why the adapter
  must always pass its mode and verify it.
- **One live Turn, 2026-11-14 (owner-authorized at the time).** From a fresh
  temporary folder:

  ```text
  claude -p 'Reply with exactly the word OK.' --model claude-haiku-5-5 --effort medium --output-format stream-json --verbose --include-partial-messages --safe-mode --strict-mcp-config --tools '' --permission-prompts none --no-session-persistence
  ```

  Exit 0 in 2.42 s, no stderr, 11 frames: `system/init`, `system/status`,
  `stream_event` (`message_start`, `content_block_start`,
  `content_block_delta` with `text_delta`), `assistant`, `stream_event`
  (`content_block_stop`, `message_delta`, `message_stop`),
  `rate_limit_event`, `result/success`. Init and assistant reported the
  requested model; init reported no tools or MCP servers and
  `permissionMode: auto`. The result had `is_error: false`,
  `stop_reason: end_turn`, text `OK`, `usage` and `modelUsage`. Effective
  effort was not visible. The child's process group was empty afterwards.

### Four approved live Turns, 2026-11-15

The owner approved up to four `haiku` Turns in a disposable folder with the
existing sign-in and no settings changes (relayed by the coordinating session,
Claude Fable 5.2). All four ran in one conversation in `/tmp/gen14-live`, each
in a fresh process:

```text
claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --safe-mode --strict-mcp-config --tools Bash,AskUserQuestion --permission-mode manual --permission-prompt-tool stdio --model haiku --effort low --max-budget-usd 1 (--session-id <uuid> | --resume <uuid>)
```

Each run wrote `initialize`, waited for its success reply, wrote one user
message `{"type":"user","message":{"role":"user","content":"…"},"parent_tool_use_id":null}`,
answered control requests, and closed stdin after `result`. Safe mode was used
so the user's own hooks did not run during the probe; it does not change the
frames below. The folder, logs and the probe transcript under
`~/.claude/projects/-private-tmp-gen14-live/` were deleted afterwards.

- **Startup.** `system/init` arrives only after the first user message, about
  0.1 s later. On the first run its `session_id` equalled the `--session-id`
  value; on every resumed run it equalled the resumed id. `cwd` was reported as
  `/private/tmp/gen14-live`, the canonical path of `/tmp/gen14-live`.
  `permissionMode` was `default`, `model` `claude-haiku-5-5`, `tools`
  `AskUserQuestion` and `Bash`. Its `capabilities` list is longer than the one
  in the `initialize` reply: `interrupt_receipt_v1`,
  `interrupt_cancel_queued_v1`, `interrupt_send_now_v1`,
  `interrupt_requeue_taken_v1`, `msg_lifecycle_v1`, `request_marker_lists_v1`,
  `lifecycle_wakeup_source_v1`, `sdk_mcp_tools_list_changed`,
  `sdk_mcp_manifests`, `mcp_read_resource_v1`, `mcp_tool_ui_meta_v1`,
  `ui_surface_v1`, `mcp_call_result_not_for_model_v1`.
- **Approval, Turn 1** (`touch first.txt`, then `touch second.txt`). Each
  command arrived first as an `assistant` `tool_use` block, then as a
  `control_request` with `request_id` (a UUID, different from `tool_use_id`)
  and `request`: `subtype: can_use_tool`, `tool_name: Bash`, `display_name`,
  `input` (`command`, `description`), `description`, `blocked_path` (the
  absolute file path), `tool_use_id`, and `permission_suggestions`: an
  `addRules` allow rule for the exact command with destination
  `localSettings`, `addDirectories` for the workspace with destination
  `session`, and `setMode` `acceptEdits` with destination `session`.
  - Deny: `{"type":"control_response","response":{"subtype":"success","request_id":"<id>","response":{"behavior":"deny","message":"Denied by the ByteBite Code probe"}}}`
    produced a `user` `tool_result` with `is_error: true` and our message;
    the file was not created; the result's `permission_denials` listed the
    call.
  - Allow: the same envelope with `{"behavior":"allow","updatedInput":<original input>}`
    ran the command (`tool_result` "(Bash completed with no output)"); only
    `second.txt` existed afterwards.
- **Question and resume, Turn 2** (`--resume`). The model called
  `AskUserQuestion`; the `control_request` had `tool_name: AskUserQuestion`,
  the `questions` input (`question`, `header`, `options` of `label` and
  `description`, `multiSelect`), `tool_use_id`, `requires_user_interaction:
  true` and no suggestions. Answering allow with `updatedInput` =
  `{"questions":[…original…],"answers":{"Which color?":"Blue"}}` gave the
  tool result `Your questions have been answered: "Which color?"="Blue"…`. The
  reply named the chosen color and both files from Turn 1, so context survived
  the new process.
- **Streaming.** Text, thinking and tool input stream as `stream_event`
  deltas (`text_delta`, `thinking_delta`, `signature_delta`,
  `input_json_delta`), followed by the complete `assistant` message per block.
  Thinking blocks arrived with **empty `thinking` text** and only a signature,
  so reasoning text was not available to display in this configuration.
- **Other frames.** `system/ui_invalidate` (before init), `system/status`
  (`requesting`), `system/thinking_tokens` (estimates), `system/task_summary`,
  `system/post_turn_summary` (`status_category`, `needs_action`) and
  `rate_limit_event`. A `system/task_summary` also arrived **after** `result`
  and before exit.
- **Result.** `result/success` with `is_error`, `stop_reason: end_turn`,
  `terminal_reason: completed`, `result` text, `session_id`, `num_turns`,
  `permission_denials`, `usage`, `modelUsage` (`claude-haiku-5-5`) and
  `total_cost_usd` (0.0016 to 0.0026 per run). These four numbers alone do not
  show whether the cost is per run or cumulative.
- **Exit.** Every run exited 0 about 0.6 s after stdin closed, no stderr, no
  leftover child processes. Runs took 4.2 to 6.9 s.
- **Built-in guard, Turn 3** (`sleep 30`, intended for Stop). Claude Code
  rejected the command itself before any approval request: an immediate
  `tool_result` with `is_error: true` and `<tool_use_error>Blocked: standalone
  sleep 30 …`. No `can_use_tool` arrived, so Stop was not exercised.
- **Turn 4** (a Python 30-second wait, meant for Stop). The model declined to
  run it, calling it a workaround of the earlier block, and made no tool call.

The approved budget was then used up. **Still not observed:** an interrupt
receipt and the frame that ends an interrupted Turn, Stop while an approval is
pending, process cleanup after Stop, a `control_cancel_request`, hook and MCP
startup in a normal (non-safe) launch, and descendant cleanup beyond these
short commands.

## Hosted tools in assistant snapshots

T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, under
`apps/server/src/orchestration-v2/Adapters/`, handles hosted tool results
inside assistant messages in `ClaudeAdapterV2.ts`. Its
`ClaudeAdapterV2.test.ts` pairs an advisor use and its result by tool id,
including a typed error. The call's outcome is independent of the final
reply. This is reference behavior, checked on 2026-12-12, without an
installed Claude observation of those frames.

## Assumed

- The `interrupt` control request, its receipt and the end of an interrupted
  Turn behave as the TypeScript reference describes (receipt first, then a
  `result`); the exact `subtype`, `stop_reason` and `terminal_reason` of that
  result are unknown.
- `control_cancel_request` withdraws a pending approval as the SDK source shows.
- `auth status` reads local state only and contacts no service. Its 0.18 s
  runtime suggests so; network traffic was not captured.
- `--safe-mode` and `--strict-mcp-config` keep checks free of hooks and MCP
  servers. Help says so; the observed folder had neither to start.
- The existing macOS launcher and coalition ownership contain `claude` and its
  tool descendants when it is launched the same way as Codex. The mechanism is
  executable-agnostic in design, but the launcher is Codex-named and untested
  with Claude.
- Model aliases (`opus`, `sonnet`, `default`) move to newer models over time;
  storing the resolved id on the Turn records what actually ran.
- Thinking text may be present for other models or settings; the adapter must
  handle both empty and non-empty thinking blocks.

## Alternatives

| Interface | What it needs | Approvals, questions, Stop | Fit and cost |
| --- | --- | --- | --- |
| **Native CLI, stream-JSON both ways, `--permission-prompt-tool stdio`** (recommended) | Only the installed native `claude` | All over one pipe; same frames the SDKs use | Matches the Codex adapter shape and D-1. Cost: parse a wire with no standalone spec; pin a tested version, feature-detect `capabilities`, keep a scripted peer. |
| TypeScript Agent SDK in a Node sidecar | Bundled Node runtime plus SDK package; a small JSON protocol between Rust and the sidecar | Fully documented callbacks | Most officially supported. Cost: second runtime to package and update, an extra process layer inside the ownership boundary, two protocols to keep in step. Best fallback. |
| Python Agent SDK sidecar | Python runtime plus SDK | As above | Same cost as Node with a less common packaged runtime. |
| One-shot `claude -p` per message, text input, `--resume` | Only the CLI | Approvals only through an MCP prompt tool that ByteBite Code would host; no questions; Stop only by signal | Simplest, but loses questions and clean Stop. Not enough for M1. |
| Claude ACP adapter | Third-party Node adapter plus ACP Rust SDK | Through ACP | Not an Anthropic interface; adds a dependency that lags Claude Code releases. |
| Interactive terminal (PTY) | Only the CLI | Screen scraping | Unsupported and fragile. Rejected. |

The recommendation is not a claim of SDK-level stability. It is reversible: the
fallback sidecar would sit behind the same provider boundary, and the scripted
peer and acceptance scenarios would stay valid.

## Capability summary for the recommended interface

| Need | Can | Cannot or unverified |
| --- | --- | --- |
| First message | Start in the workspace with chosen model, effort and mode; stream text, thinking, tool use and results; end on `result`. App chooses the conversation ID with `--session-id` and `system/init` confirms it (observed). | Thinking text arrived empty (observed for `haiku`); `system/init` comes only after the first user message. |
| Follow-up | Fresh runtime per Turn with `--resume <id>`; same id and full context kept (observed). | Steering a running Turn (later capability; would need a long-lived runtime). |
| Resume after restart | Same as follow-up; transcript is on local disk. Missing ID fails visibly (observed). | A Turn that was running at shutdown stays unfinished in Claude's transcript; deleted or moved transcripts cannot be recovered. |
| Approvals | Per-call allow or deny over the pipe (observed); suggestions for a session mode change, a session directory or a persistent rule; withdrawal by cancel request (read). | No proven equivalent of Codex's sandbox or network policy (D-7); the persistent rule suggestion writes `.claude/settings.local.json`; Claude Code's own guards can reject a command before any approval (observed). |
| Provider questions | `AskUserQuestion` as structured questions with options, multi-select and free text; answered over the pipe (observed, single select). | Not inside subagents; at most 4 questions × 4 options; answers keyed by question text. |
| Stop | `interrupt` control request with receipt; process cleanup afterwards (read). | Not observed live: receipt, the frame that ends an interrupted Turn, and cleanup after Stop. |
| Models and options | Passive `initialize` lists models, resolved IDs and effort levels in about 0.3 s (observed). | List reflects the account and CLI version at check time only. |
| Install and sign-in | `--version`, `auth status --json`, and `initialize` account fields (observed). | Sign-in validity against the service is not proven until a Turn runs. |
| Usage | `usage`, `modelUsage`, estimated `total_cost_usd` on `result` (observed). | Documented as cumulative for resumed conversations; cost is an estimate. |

## Live checks still needed

Stop was not observed in the four approved Turns. Before the Claude adapter is
accepted ([GEN-15](https://linear.app/gencberke/issue/GEN-15)), a live run must
show, in a **fresh** conversation (a resumed one remembers earlier blocks) and
with a long command that Claude Code does not block (not a standalone `sleep`):
the `interrupt` receipt, the frame that ends the interrupted Turn, Stop while an
approval is pending, and that no child process survives. That run needs its own
owner approval.


## Engine implementation comparison, 2026-11-15

Read-only T3 inspection at the pinned `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:
`apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts` (tool correlation,
root/child streams, request callbacks), `Orchestrator.ts`,
`RuntimeRequestService.ts`, and `apps/server/src/provider/ClaudeProvider.ts`.

Observed in source: tool results use `tool_use_id`; `parent_tool_use_id` identifies
the child projection rather than the tool itself. T3 emits assistant text from
completed snapshots, and its SDK callbacks resolve an app request before provider
delivery. Neither behavior supplies ByteBite Code's raw-wire streaming reconciliation
or submitted-versus-resolved receipt boundary. T3 also joins multiple question
answers as text and uses a bundled model catalog; ByteBite Code retains D-44's array
answers and exact initialization catalog.

The engine tests therefore exercise ByteBite Code's own per-parent stream identity,
request-envelope correlation and tool-result ordering through an external peer.
No T3 source was copied or ported. This comparison does not establish live CLI
compatibility; the live acceptance obligations above remain.
