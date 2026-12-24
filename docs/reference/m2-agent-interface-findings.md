# How an agent can reach the app: findings

Research for [GEN-300](https://linear.app/gencberke/issue/GEN-300), 2026-12-06.
Observations, not acceptance. The owner chose one local endpoint for every
provider the same day (D-72); [that section](#one-endpoint-for-every-provider)
holds what it needs. Installed versions: codex-cli 0.172.0, Claude Code 2.1.330, agy
1.5.24, opencode 2.4.2. T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
`docs/orchestration-v2/orchestrator-mcp-server.md` and `apps/server/src/mcp/`.

Each statement is marked **verified** (the lead session ran the probe or read
the primary source itself) or **reported** (from a read-only subagent's reading
of documentation or a binary, not repeated). Do not build on a reported line
without checking it.

The probe used five tools shaped like the operations the app would offer
(`delegate_task`, `task_status`, `task_wait`, `task_cancel`, `send_message`),
with short descriptions and three to five parameters each.

## What each provider accepts

| Provider | Way in | Needs a separate server | Status |
| --- | --- | --- | --- |
| Claude Code | Tools served over the stdio control channel the adapter already holds. Launch with `--mcp-config '{"mcpServers":{"<name>":{"type":"sdk","name":"<name>"}}}'`, name the server in `initialize.sdkMcpServers`, then answer the CLI's `mcp_message` control requests. | No | verified |
| Claude Code | An ordinary MCP server from `--mcp-config` (stdio process or HTTP). | Yes | verified for stdio |
| Codex | Dynamic tools: `thread/start.dynamicTools`, a list of `{type:"function", name, description, inputSchema, deferLoading?}`. The model's call arrives as the server request `item/tool/call {threadId, turnId, callId, tool, arguments}` and the client answers `{contentItems, success}`. | No | verified |
| Codex | An MCP server in the per-thread `config.mcp_servers.<name>` of `thread/start`. | Yes | verified for stdio |
| Antigravity | A stdio MCP server in ACP `session/new.mcpServers`. | Yes, a process agy launches | verified |
| OpenCode | ACP `mcpServers`; `initialize` advertises `mcpCapabilities {http: true, sse: false}`. | Yes | advertised only |

Details behind the table, all verified unless marked:

- **Claude Code over the existing channel.** With no prompt sent, the CLI asked
  the host for `initialize`, `notifications/initialized` and `tools/list`
  through `mcp_message`, reported the server as `connected` with source `sdk`,
  and listed the five tools as `mcp__<name>__<tool>`. No port, no second
  process and no credential are involved: the channel is the Session's own.
  Reported: some of these control fields are marked internal in the binary,
  and the public route to them is the Agent SDK.
- **Codex dynamic tools.** The field appears only in the schema generated with
  `--experimental`, and only on `thread/start`, not on `thread/resume` or
  `thread/fork`. The adapter already initializes with `experimentalApi`
  (`crates/bytebite-code-codex/src/runtime.rs:183`). In a live run on GPT-6 Luna at
  medium the model called a dynamic tool and received the answer; after a
  `thread/resume` in the same process, without passing the tools again, it
  called the tool again. Not tried: a resume in a new Codex process.
- **Antigravity.** `agy acp` advertises no `mcpCapabilities` at `initialize`,
  which under ACP leaves stdio as the baseline. A stdio server passed in
  `session/new` was launched and asked `server/discover`, `initialize`,
  `notifications/initialized` and `tools/list`. `initialize` also advertises
  `_meta.antigravity.systemPrompt.append`.
- **The user's own MCP servers load today** in real Claude and Codex Sessions,
  because the real launch does not pass `--strict-mcp-config`
  (`crates/bytebite-code-claude/src/lib.rs:628-648`). A distinctive server name
  avoids a collision.

## Context cost, measured

| Provider | Baseline | With the five tools | Added |
| --- | --- | --- | --- |
| Claude Code 2.1.330, Haiku 5.5 | about 23,000 tokens | 725 tokens of definitions, held deferred | about 100 tokens until the model looks the tools up; 725 once loaded |
| Codex 0.172.0, GPT-6 Luna, dynamic tools | 17,968 input tokens | 18,693 | 725, loaded at once |
| Codex 0.172.0, GPT-6 Luna, MCP server in thread config | 17,968 | 18,344 | 376 |
| Antigravity | not measured | not measured | needs a live Turn |

- Claude's numbers come from its own `/context` breakdown, which runs without a
  model Turn (zero turns, zero cost). The cost was the same whether the tools
  came over the control channel or from a stdio server.
- Codex's numbers are `thread/tokenUsage/updated.last.inputTokens` for the
  prompt "Reply with the single word OK." on three fresh threads.
- Deferred means the definitions stay out of the context until the model
  searches for them, at the price of one extra step before the first use.
  Reported: `ENABLE_TOOL_SEARCH` controls this on Claude Code, and a Codex
  dynamic tool can set `deferLoading`.

## A command-line tool instead

The alternative is a program the agent runs with its shell tool, which talks to
the app over a local socket.

- **Codex blocks it.** Verified with `codex sandbox`: under the adapter's
  policy (`workspace-write` with `network_access: false`,
  `crates/bytebite-code-codex/src/turn_run.rs:186`) a command could reach neither a
  loopback port (no connection) nor a Unix socket (`Operation not permitted`).
  With network access on, the loopback port answered. So every call would need
  an escalation, which is an approval.
- Reported, not verified: Claude Code and Antigravity ask before each shell
  command in Manual and Accept edits unless it is pre-approved; Claude's Bash
  tool stops at 120 s by default and 600 s at most.
- The caller's identity would have to be an environment variable, which
  anything the agent runs can read.

## One endpoint for every provider

The owner's choice (D-72). All verified on 2026-12-06 against one probe server
speaking MCP over HTTP on `127.0.0.1`, offered to each provider with a
different bearer token in an `Authorization` header.

| Provider | How the address is handed over | Connected | What it needs |
| --- | --- | --- | --- |
| Claude Code | `--mcp-config` with `{"type": "http", "url", "headers"}` | Yes, sending the header | Calls over 60 s need `MCP_TOOL_TIMEOUT`. The model first looks the tool up, about one second. |
| Codex | Per-thread `config.mcp_servers.<name>` with `url` and `http_headers` | Yes, in a live Turn | `default_tools_approval_mode = "approve"` for the server. Without it the call asks for approval, and fails outright when the policy is never. |
| Antigravity | ACP `session/new.mcpServers` with `{"type": "http", "name", "url", "headers"}` | Yes, sending the header, although `initialize` advertises no HTTP capability | Each call asked for permission in the default mode. Calls must end within three minutes. |
| OpenCode | The same ACP field | Yes, sending the header | Not tried in a Turn. |

Every client sent `server/discover`, `initialize`, `notifications/initialized`
and `tools/list`. Each presented only the token it was given, so the endpoint
can tell the Sessions apart.

Antigravity's context cost, measured on Gemini 4 Hydrogen at medium: 11,037
input tokens for "Reply with the single word OK." without the tools and 11,916
with them, so 879 added. Over HTTP, Claude Code counted the five tools at 501
deferred tokens.

## Long waits

Verified with a tool that sleeps for a given time, called in a live Turn:

| Provider | Default | With a setting |
| --- | --- | --- |
| Claude Code, HTTP | "The operation timed out." after 60 s, for a 150 s and a 330 s call | With `MCP_TOOL_TIMEOUT=900000` in the environment, a 151 s call returned its result |
| Codex, HTTP | A 100 s call returned its result | With `tool_timeout_sec = 900`, a 200 s call returned its result |
| Antigravity, HTTP | "timed out after 3m0s" on a 240 s call | Not tried; reported: `timeoutSeconds` in agy's own configuration |

So a wait that is the same on every provider has to return within about a
minute and be asked again, or the result has to be delivered to the parent
when it is ready. T3 Code does both: its command-line wait runs in 15 s slices
and a finished child's result is delivered to the parent.

T3 Code needed two workarounds for long waits (verified in its document): a
second Codex registration that exposes only the wait tool as a direct call,
because a wait inside Codex's code mode does not block the model, and an HTTP
bridge for Pi because its native MCP stops at 60 s.

## Caller identity in T3 Code

Reported: T3 Code issues a random token per provider session, keeps only its
hash with the scope (environment, thread, provider instance, provider session),
sends it as a bearer header on each call and revokes it when the provider
session is released. On the two channel-based ways above no token is needed,
because a call arrives on the Session's own channel and Codex names the thread.

## The alternative that was not chosen

Three provider-specific ways would have needed no HTTP endpoint, port or
credential: Claude Code over the channel it already has, Codex through dynamic
tools, and ACP agents through a small stdio bridge. The owner preferred one
place to manage (D-72). They remain a fallback if a provider stops accepting
the endpoint.

## Slice 0 probes for the build

Run on 2026-12-06 for the [build plan](../archive/agent-endpoint.md), all
**verified** by the implementer session unless marked. Installed versions:
Claude Code 2.1.330, codex-cli 0.172.0, agy 1.5.25 (it was 1.5.24 above).
A throwaway Python server outside the repo spoke the spec's final transport:
one JSON response per POST, no `Mcp-Session-Id`, `405` for `GET`, a `capabilities`
tool answering with the caller its bearer token mapped to. Tokens had the
form `bbc_` plus 64 hex digits, one per Session. Live Turns used Claude Haiku
5.5 at medium, GPT-6 Luna at medium and Gemini 4 Hydrogen at medium, each
asking the model to call `capabilities` once.

**Claude Code receives the server by control request.** After `initialize`,
the control request `{"subtype": "mcp_set_servers", "servers": {"bytebite-code":
{"type": "http", "url", "headers": {"Authorization": "Bearer …"}}}}` on stdin
returned success with `added: ["bytebite-code"]`, and `mcp_status` then showed
it `connected` with source `dynamic` and both tools. The `mcp_status` reply
echoes the header in full. In a live Turn the model called the tool and the
server saw the right caller. With `--allowedTools mcp__bytebite-code__*` in
`--permission-mode default` no `can_use_tool` arrived; without the rule one
arrived for `mcp__bytebite-code__capabilities`. Plan mode was not tried.

**Codex keeps one identity per thread.** One `codex app-server` process, two
threads started with `mcp_servers.bytebite-code` carrying different tokens
and `default_tools_approval_mode = "approve"`:

| Step on thread A (B alongside) | Token the call presented |
| --- | --- |
| After `thread/start` with A1 | A1 (B's call presented B) |
| After the adapter's bare `thread/resume {threadId, excludeTurns}` | A1 |
| After `thread/resume` with config carrying A2 while still loaded | A1: the new config is ignored, and A2 never connected |
| After `thread/unsubscribe`, `thread/closed`, then `thread/resume` with A3 | A3 |
| B's second call at the end | B |

Codex connects to the server when a thread starts, not at the first call, and
sends no `server/discover`. No approval request arrived in
`workspace-write`/`on-request`; Read only and Full access were not tried. Tool
calls arrived as plain `mcpToolCall` items; no item showed code mode, so the
adapter's threads do not need T3 Code's second, wait-only registration.

**Antigravity's permission request** for the tool named it
`mcp_bytebite-code_capabilities` (`toolCall.name`, title "Run
mcp_bytebite-code_capabilities"), `kind: "other"`, with options `allow`
(`allow_once`) and `deny` (`reject_once`). agy 1.5.25 now also advertises
`sessionCapabilities.fork`, which its spec says it lacks; that belongs to fork
research, not here.

**Transport.** No client sent an `Origin` header. Every request's `Host` was
`127.0.0.1:<port>`. Claude Code (user agent `claude-code/2.1.330`) and
Antigravity (`Go-http-client/1.1`) each also sent a `GET`, Antigravity's
without the `Authorization` header, took the `405` and carried on; Claude
and Antigravity sent `server/discover` and accepted "method not found". All
three accepted plain JSON responses without an MCP session id. Claude sent
protocol version `2025-11-25`.

**Where the token ends up.** During each run, `ps -axeww` (arguments and
environment of every process) held no token outside the probe's own
processes. After each run, every file changed since the run began under the
home folder, `/tmp` and the user's temporary folder (excluding build output,
`node_modules` and `.git`) was searched for the run's tokens, and the
providers' stderr was checked:

| Provider | Files with the token | stderr |
| --- | --- | --- |
| Claude Code | None (its transcripts name the server, not the header) | Empty |
| Codex | None (rollouts included) | Empty |
| Antigravity | `~/.gemini/antigravity-cli/conversations/<id>.db`, mode `0600`: the server entry with its `Authorization` value, in four metadata rows | Empty |

So a live Antigravity token is readable by any of the user's processes,
including another Session's agent.

**Who owns the connection.** With the session open and no Turn, `lsof` run as
the user showed each client socket owned by the provider's root process: the
`agy acp`, `claude` and `codex app-server` processes the probe had spawned. A
check of a connection's origin against the runtime's root process is
therefore possible without privileges.

## Still to probe

- Claude Code's allowed-tools rule in Plan mode, and Codex's
  `default_tools_approval_mode` in Read only and Full access (slice 2).
- Whether Claude Code's stderr or an error result can contain the header when
  the server refuses it (the probes saw only successes).
- OpenCode: a real call in a Turn.
