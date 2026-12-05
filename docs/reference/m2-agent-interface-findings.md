# How an agent can reach the app: findings

Research for [GEN-300](https://linear.app/gencberke/issue/GEN-300), 2026-12-06.
Observations, not acceptance and not a decision: the owner chooses the
interface. Installed versions: codex-cli 0.172.0, Claude Code 2.1.330, agy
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
  (`crates/sphyrna-codex/src/runtime.rs:183`). In a live run on GPT-6 Luna at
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
  (`crates/sphyrna-claude/src/lib.rs:628-648`). A distinctive server name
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
  `crates/sphyrna-codex/src/turn_run.rs:186`) a command could reach neither a
  loopback port (no connection) nor a Unix socket (`Operation not permitted`).
  With network access on, the loopback port answered. So every call would need
  an escalation, which is an approval.
- Reported, not verified: Claude Code and Antigravity ask before each shell
  command in Manual and Accept edits unless it is pre-approved; Claude's Bash
  tool stops at 120 s by default and 600 s at most.
- The caller's identity would have to be an environment variable, which
  anything the agent runs can read.

## Long waits

Not verified by a probe. Reported from documentation: Codex MCP tool calls stop
after 60 s unless `mcp_servers.<id>.tool_timeout_sec` raises it; Antigravity's
default is 180 s per call (`timeoutSeconds`); Claude Code aborts an idle HTTP
MCP call after 5 minutes and an idle stdio one after 30 unless the server sends
progress. How long Codex waits for an `item/tool/call` answer, and how long
Claude waits for an `mcp_message` answer, is unknown.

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

## What this leaves for the owner

Three ways would cover the three providers with no HTTP endpoint and no port:
Claude Code over the channel it already has, Codex through dynamic tools, and
ACP agents through a small stdio bridge that connects back to the app. The
measured cost is at most 725 tokens against a baseline of about 18,000 to
23,000. Risks: Codex's dynamic tools are experimental and Claude's control
fields are partly internal; either could fall back to the same stdio bridge.

## Still to probe

- Codex: dynamic tools after a restart of the Codex process; how long an
  `item/tool/call` may stay unanswered. In the probe, `turn/completed` on the
  persisted thread arrived about 30 s after the final message once and not
  within 150 s twice, while ephemeral threads completed in 3 to 4 s. Unexplained.
- Claude Code: how long an `mcp_message` call may stay unanswered; a real tool
  call end to end. Blocked on 2026-12-06 by an expired CLI sign-in.
- Antigravity: token cost of the tools and a real call, on a model the owner
  allows.
- OpenCode: whether it launches a stdio server passed over ACP.
