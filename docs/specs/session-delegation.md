# Local Session communication and delegated tasks

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `docs/orchestration-v2/orchestrator-mcp-server.md`, `apps/server/src/orchestration-v2/{DelegatedCompletionDelivery.test,DelegatedTaskQuestionReactor,ThreadLaunchService}.ts`.
For the [agent endpoint](#agent-endpoint): `apps/server/src/mcp/{McpSessionRegistry,McpHttpServer,OrchestratorMcpService}.ts`,
`apps/server/src/orchestration-v2/{ProviderSessionManager,Adapters/CodexAdapterV2,Adapters/ClaudeAdapterV2}.ts`,
`packages/provider-acp/src/server/{adapter,clientPolicy}.ts`; probes in the
[agent interface findings](../reference/m2-agent-interface-findings.md).

## Purpose

GEN-70 (R1, X1) gives a running agent a way to start an independent Session, address it later and exchange messages. GEN-69 (O14) adds a task with an owning parent, an explicitly selected child provider/model and a result owed to that parent.

## Entities

| Entity | Identity and ownership |
| --- | --- |
| Caller | The app binds a local invocation to Session, provider instance, runtime generation and current Turn. A provider-supplied Session ID cannot establish the sender's identity. |
| Independent Session | User-owned top-level Session with an address stable across rename, navigation and restart. Record creator attribution. Its lifetime, Stop and outcome are independent of its creator. |
| Message | Stable request ID scoped to sender, destination Session ID, literal body, dispatch mode, committed destination sequence and disposition. The sender can inspect its receipt. A reply is another addressed message. |
| Delegated task | Task ID, owning parent Session and originating Turn, child Session ID and initial Turn, brief, selected provider settings, workspace, status, outstanding request IDs and immutable final outcome. |
| Result delivery | A single logical transfer per task. Track publication, receiving parent Turn/message, acknowledgement or disposal separately from child execution. |

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| Independent creation requested | Local agent supplies initial message and launch settings | Validate caller and target, allocate top-level Session, persist address and start its own Turn. Parent history stays in the parent. |
| Message submitted | Destination exists and caller has access | Atomically order at destination and record receipt. Auto starts an idle Session, steers an eligible running Turn or queues a follow-up. Explicit queue preserves FIFO. An explicit steer unsupported by provider/state fails visibly. |
| Message accepted | Target stops, disappears or rejects dispatch | Show held, undeliverable, rejected or uncertain as appropriate. Accepted records survive restart. Only provider acknowledgement establishes delivery to a running Turn. |
| Task requested | Parent agent delegates | Atomically record task, lineage, child and initial brief. Default to parent settings and shared checkout. Validate requested instance/model before dispatch. Different provider with omitted model uses its first advertised model. A child may inherit or narrow the parent's permission level. |
| Queued/running | Child asks a question | Surface question with child/request identity. Blocking question changes task to waiting and releases a waiting caller. Nonblocking question leaves it running. A live answer resumes the child. An approval remains a user action in the child. |
| Running | Child's Turn ends | Await outstanding descendant tasks and associated follow-ups. Once settled, persist success and final reply or the actual failure/interruption. Later independent messages to the child cannot rewrite this result. |
| Published | Parent is waiting, working or idle | Return result through active wait when possible. Otherwise steer only where delivery is supported without interrupting tools, or enqueue a labeled parent follow-up. Wait timeout returns status and leaves child running. |
| Active task | Cancel | Record cancel intent, stop active child work and delegated descendants, hold queues, dispose automatic delivery. Report cancellation only when confirmed. Previously settled tasks retain their result. |
| Pending or delivered | App restarts | Restore task/receipt before enabling sends. Reconcile child and parent Turns independently. Resume outstanding delivery from durable state. |

## Commands and events

The transport-independent operations are create independent Session, send message, read status, delegate, read task, wait, cancel and answer an outstanding child question. Creation returns Session and initial Turn IDs. Send returns message ID and disposition. Delegate takes a request ID, literal brief, optional provider instance/model and workspace choice and returns task and child IDs. Child receives only the brief and selected settings. Task reads and cancellation require the owning parent or user. A wait pins one task. Its response distinguishes deadline, blocking question, pending approval and terminal result.

Report Session creation, recipient sequence, send disposition, task changes, open/closed requests and result delivery with stable IDs. The user can navigate between the parent task entry and child Session, inspect settings/workspace and pending requests, and see whether a result reached its parent. An independent recipient displays the sender without acquiring a parent task.

## Invariants

- Concurrent sends to one recipient acquire a single committed order. Repeating an identical sender request yields its first receipt. Reusing its ID with changed input fails. No content crosses to a third Session.
- Stopping an independent creator never cancels its peers. Only delegated descendants participate in task cancellation.
- A live child approval cannot be granted by the parent agent. A question answer must match the current request. An answered question suppresses any pending notice.
- A result observed by wait and replayed after restart produces one logical delivery. One Turn at a time per Session still applies on a shared checkout.
- An expired runtime credential, wrong parent or disallowed destination cannot mutate or disclose a task. Redact credentials from transcripts, logs and persistence.

## Failure modes

Persist request and destination mutation together before acknowledging. Replay unfinished commands by ID after a lost response. On provider death recover the affected Turn through the existing lifecycle, marking interrupted when continuation cannot establish completion. If the provider might have consumed an input, expose uncertain delivery and reconcile first. No automatic second dispatch on ambiguous acknowledgement. Preserve a child result for inspection when its parent is unavailable. A transport outage returns a retryable tool error without ending ordinary chat. An unavailable provider/model, wider permission level, stale grant or missing destination returns an explicit rejection.

## Agent endpoint

[GEN-300](https://linear.app/gencberke/issue/GEN-300) builds the one door
every provider uses to reach the app (D-72): an agent in a Session can start
work in another Session, read it, wait for it and stop it. Delegation
([GEN-69](https://linear.app/gencberke/issue/GEN-69)) and messages
([GEN-301](https://linear.app/gencberke/issue/GEN-301)) add their tools to the
same endpoint and credential; nothing here is specific to them. The
[build plan](../plans/agent-endpoint.md) holds slices, owners and checks.

### Endpoint

| Aspect | Behavior |
| --- | --- |
| Transport | MCP over Streamable HTTP, `POST http://127.0.0.1:<port>/mcp`. Each request carries one JSON-RPC message and gets one JSON response (no server-sent stream, no `Mcp-Session-Id`). A notification gets `202` with no body. `GET` and `DELETE` get `405`. It answers `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call` and `notifications/cancelled`; any other method, such as `server/discover`, gets JSON-RPC "method not found". `initialize` echoes the client's protocol version when supported, otherwise the newest supported. |
| Name | Providers see the server as `bytebite-code`, distinct from any server name the user is likely to configure. Claude Code shows tools as `mcp__bytebite-code__<tool>`, Codex as `bytebite-code.<tool>`. |
| Address | IPv4 loopback only, on a port the OS chooses when the listener binds. The address changes with every app launch and is never saved. |
| Request checks | Before any credential lookup: the `Host` header must be `127.0.0.1:<port>` and a request carrying an `Origin` header is refused with `403` (a web page cannot reach it, nor a DNS-rebound name). Bodies over 1 MiB get `413`. Then the credential is checked (below); a missing, malformed, unknown or revoked one gets `401` with `WWW-Authenticate: Bearer error="invalid_token"` and no detail about why. |
| Start | The host binds the listener while the engine starts, before admission opens, and gives the engine its address. Every runtime launched afterwards receives the endpoint. If binding fails, the app works without it: runtimes launch with no endpoint, the failure goes to the local error log, and the agent simply has no such tools. |
| Quit | When admission closes, mutating calls are refused with `app_closing` and every wait returns at once with `app_closing`. Reads keep working while runtimes close. The listener closes after the last runtime is confirmed closed or the Quit time limit passes, so a closing runtime's calls get answers rather than connection errors. |
| Restart | Nothing about the endpoint survives a relaunch: owned runtimes are reaped at launch, credentials lived only in memory, and the new listener has a new port. A resumed conversation (Codex `thread/resume`, Claude `--resume`, Antigravity `session/load`) receives the new address and a new credential. A call the provider retries against the old address fails to connect, which the provider reports to the model as a tool error. |

### Session credential

- **Issue.** The engine issues one credential when it prepares a runtime
  attachment for a Session, before the adapter opens the conversation. The
  token is 32 bytes from the operating system's secure random source,
  base64url-encoded. The engine keeps only its SHA-256 hash with the scope:
  Session ID, provider instance and attachment generation. The raw token
  exists in two places only: the adapter's memory and the provider's.
- **Identity.** A call's caller is whatever its token's scope says. No tool
  input names the caller, and any Session or Turn ID an agent passes is only a
  target. On each call the engine checks that the Session still holds an
  attachment with that generation; the caller's current Turn, if one is active,
  is the call's originating Turn.
- **Handover.** The token travels only over the provider's own stdin pipe
  (see [injection](#injection-per-provider)): never on a command line, in a
  process environment, in a file, in SQLite, in a log, in an event to the UI or
  in a contract type. Its debug form prints `[redacted]`. Processes the agent
  starts (shell commands, hooks) do not inherit it. A Codex sandboxed command
  cannot reach the loopback interface at all; a Claude Code or Antigravity
  command can reach the port but holds no token.
- **Why a second Session cannot borrow it.** Every attachment has its own
  token, the endpoint derives identity from the token alone, and the token is
  never exposed where another Session's agent could read it: command lines and
  environments of same-user processes are readable through `ps`, but pipes and
  process memory are not. A token that does leak (for example, if a provider
  writes its configuration to its own history files) dies with its attachment.
- **End.** The credential is revoked when its attachment is released or
  closed (quiet expiry, the Claude cap, replacement of a stale runtime,
  settings that need a new runtime), when the runtime's process is lost, when
  the Session is deleted and on Quit. There is no separate idle or maximum
  lifetime: a quiet attachment is released after 30 minutes anyway, and a
  pinned one is still the Session's live runtime. A Codex runtime shared by
  several Sessions holds one credential per attachment; releasing one revokes
  only that one.
- **Not issued** for title generation, provider checks, sign-in or any probe.

### Tools

Five tools, each with a short description and the parameters below; their
definitions must stay within the measured cost of about 725 tokens on any
provider. Results are MCP `structuredContent` with the same JSON as text. A
result never exceeds 16 KiB: message text is cut at 4,000 characters with
`truncated: true`, and lists are paged. Permission levels are the app's
(`read_only`, `manual`, `accept_edits`, `full_access`, as the provider offers
them).

| Tool | Input | Output |
| --- | --- | --- |
| `capabilities` | none | The caller (Session, provider instance, model, permission level); each provider instance with `available` or the reason it is not (not installed, signed out, incompatible, updating), its models (custom and the caller's own first, at most 8 others plus a count of the rest) and the permission levels it offers; `wait_max_seconds` (50). |
| `start_session` | `message` (literal text, required); optional `provider_instance`, `model`, `effort`, `permission_level`, `title`, `request_id` | `session_id`, `turn_id`, and the effective provider instance, model, effort and permission level. |
| `read_session` | `session_id`; optional `after` (cursor), `limit` (default 20, at most 50) | Title, provider instance, model, permission level, `status` (`idle`, `running`, `waiting` for a Request, `stopping`), the active Turn and the latest settled Turn with its outcome, open Requests (ID and kind only), creator attribution, and user and assistant messages after the cursor, oldest first, with `next` when more remain. |
| `wait` | `session_id`; optional `turn_id`, `timeout_seconds` (1 to 50, default 50) | `turn_id`, its status and outcome, `settled`, `timed_out`, the final reply when settled (cut as above) and the count of open Requests. |
| `stop_session` | `session_id`; optional `turn_id` | `turn_id` and `stopping`, `interrupted` or `already_settled`. |

Rules:

- **Any Session is a target** for reads and waits (D-71), archived ones
  included. A deleted or unknown Session is `session_not_found`.
- **Mutations need the caller's active Turn.** `start_session` and
  `stop_session` from a Session with no active Turn (a late call after the Turn
  settled, a background task) are refused with `caller_not_active`, as in T3
  Code.
- **`start_session`** creates an independent top-level Session in the
  caller's project and workspace folder, records the caller as its creator and
  starts its first Turn with `message` exactly as given. Omitted settings
  inherit the caller's. A different provider instance with no model uses its
  first advertised model. An explicit permission level wider than the caller's
  is `permission_escalation_denied`; an inherited one the target does not offer
  steps down to the broadest it offers. It passes the same admission as a
  user's first message; a refusal is `not_admitted` with the admission's
  words. It returns once the Session and Turn are committed, not when the
  provider starts. Other workspace choices arrive with the worktree package.
- **`request_id`** makes `start_session` idempotent per calling Session: the
  same ID with the same input returns the first receipt, with different input
  `request_conflict`. Without one, every call creates new work.
- **`wait`** pins `turn_id`, or the Session's active Turn, or else its latest
  Turn, at the time of the call. It returns as soon as that Turn settles, or at
  the deadline with `timed_out: true`; the work continues and the agent calls
  `wait` again. An idle Session returns at once. A Request opening does not end
  the wait; its count is in every response. The deadline is capped at 50 s so
  the call ends before Claude Code's 60 s tool limit, with room for the
  model's own overhead; Antigravity allows three minutes and Codex longer. If
  the provider cancels the call (the caller's Turn is stopped), the wait ends
  with no effect.
- **`stop_session`** is the user's Stop on that Session, through the same
  command. A target with a wider permission level than the caller's is
  `permission_escalation_denied`; a Session with no active Turn is
  `no_active_turn`; a settled `turn_id` is `already_settled`.

Errors are tool results with `isError: true` and
`{"error": {"code", "message", "retryable"}}`: `invalid_request`,
`caller_not_active`, `session_not_found`, `turn_not_found`,
`provider_unavailable`, `model_unavailable`, `permission_escalation_denied`,
`not_admitted`, `request_conflict`, `no_active_turn`, `app_closing` and
`endpoint_error` (an internal failure; the only retryable one). Messages are
written for the model: they say what to do next, such as "call
`capabilities` for available models".

### Approvals of the app's own tools

The endpoint enforces the caller's scope and permission ceiling itself, so a
call to one of its tools is answered without asking the user. A request that
still reaches the app, for example through a user's own deny or ask rule, is
shown as a normal approval and never overridden.

| Provider | How |
| --- | --- |
| Claude Code | Launch with `--allowedTools mcp__bytebite-code__*` (a rule naming tools, not a secret), as T3 Code does. |
| Codex | `default_tools_approval_mode = "approve"` on the server entry. Without it a call asks for approval, and fails in Full access, where the approval policy is never. |
| Antigravity | Antigravity sends `session/request_permission` for every call in its default mode. The adapter answers `allow_once` without creating a Request when the tool call names the `bytebite-code` server and one of its tools exactly. |
| OpenCode | As Antigravity, with [GEN-302](https://linear.app/gencberke/issue/GEN-302). |

### Injection per provider

| Provider | Where the address and token go | Resume and fork |
| --- | --- | --- |
| Codex | The per-thread `config` of `thread/start`: `mcp_servers.bytebite-code` with `url`, `http_headers.Authorization`, `default_tools_approval_mode` and `disabled_tools = ["wait"]`, and `mcp_servers.bytebite-code-direct` with the same address and `enabled_tools = ["wait"]`, `omit_tools_from = ["code_mode", "deferred"]`. Only these two keys are set, so the user's own servers stay. The second entry makes `wait` a direct call, because a wait inside Codex's code mode does not block the model (T3 Code). Several Sessions on one Codex process each get their own entry on their own thread. | Sent again with the new attachment's token on every `thread/resume` and `thread/fork`; nothing is assumed to carry over (a fork does not even keep the model). The title thread gets none. |
| Claude Code | Over the control channel after `initialize` and before the first prompt; the prompt waits for its acknowledgement as for live settings. Never as an inline `--mcp-config` argument, which any same-user process could read from the command line. Calls stay under 60 s, so no `MCP_TOOL_TIMEOUT` is set. | Each runtime has one attachment, so a `--resume` replacement is a new launch with a new credential. Fork is not offered. |
| Antigravity | `mcpServers` of `session/new` and `session/load`: `{"type": "http", "name": "bytebite-code", "url", "headers": [{"name": "Authorization", "value"}]}`, the user's own servers loading as today. Nothing in the process environment. | `session/load` in a new process with a new credential. No fork. |
| OpenCode | The same ACP field; `initialize` advertises HTTP. | With [GEN-302](https://linear.app/gencberke/issue/GEN-302). |

### Endpoint failure modes

| Failure | Behavior |
| --- | --- |
| Listener cannot bind | App runs without agent tools; local error log entry; runtimes launch without the endpoint. A later launch tries again. |
| Unknown, revoked or missing token | `401`. No state is read or changed. |
| Caller's attachment released or replaced during a call | The call finishes against the scope it started with only if it is a read or wait; a mutation not yet committed is refused with `caller_not_active`. |
| Caller's Turn stopped during a call | The provider drops the HTTP request. A wait ends. A mutation already committed stands: a started Session is independent of its creator. |
| Lost response after a mutation | With `request_id`, a retry returns the first receipt. Without it, the agent can find the Session with `read_session` from what it reported. |
| Target provider unavailable or model unknown | `provider_unavailable` or `model_unavailable` before anything is committed. |
| Admission refuses (updating, Quit, recovery) | `not_admitted` or `app_closing`; nothing committed. |
| Provider ignores or rejects the injected server | The runtime still works without the tools; the adapter records the provider's reason in the local error log. The Turn is not failed for it. |
| Internal error | `endpoint_error`, retryable; the chat goes on. |
| Malformed JSON-RPC or oversized body | JSON-RPC parse error or `413`; the connection stays usable. |

Checkable invariants:

- A call presenting Session A's token acts as A and nothing else; with B's
  token as B; with a revoked token it is refused before any state is read.
- No raw token appears in any process's arguments or environment, in SQLite,
  in the local error log, in events or in UI contracts.
- A credential is revoked by the time its attachment's release is confirmed.
- `wait` never runs past its deadline, holds no engine lock while it waits and
  leaves the target's work unchanged.
- `start_session` never creates a Session with a wider permission level than
  its caller's, and with one `request_id` creates at most one Session.

## Existing foundation and differences from the reference

Session creation, permission requests, queues, instance selection, durable history and background-origin Turns already exist in the engine. Add caller binding, a local agent interface in both adapters, receipts, lineage, delivery recovery and real Session navigation. Both installed providers have MCP configuration surfaces (Claude CLI `--mcp-config`, Codex per-thread configuration). Sphyrna's shared Codex process requires per-Session isolation, including on resume/fork. Claude uses its native CLI in place of T3's SDK. A native subagent capability is unnecessary. Verify one cross-provider round trip and verify that a second Session cannot borrow its credential. Remote targets and outside-agent access are deferred.

For the [agent endpoint](#agent-endpoint), against T3 Code:

- Same: one authenticated HTTP MCP endpoint on loopback shared by every
  provider; a random token per provider session whose hash and scope the app
  keeps; revocation when the provider session is released; Codex's second,
  direct-only registration for the wait tool; Codex injection on start, resume
  and fork; Claude's tools pre-approved by an allowed-tools rule; the typed
  failure results; mutations needing the caller's live Turn; a started Session
  no wider than its caller.
- Waits return within 50 s and are asked again (decided with D-72). T3 Code
  waits ten minutes by default and up to an hour, raising Claude's and Codex's
  tool timeouts to 65 minutes; Antigravity cannot be raised that way.
- No idle or maximum credential lifetime: T3 Code's 24-hour liveness window
  exists because its endpoint also serves outside clients; here the credential
  ends with its attachment, which is released after 30 quiet minutes.
- Five tools for GEN-300. T3 Code's thread list, metadata update, batch
  creation, `activity` read view and workspace strategies, its preview, worktree
  and pull request tools, scheduled tasks and outside-agent OAuth are not
  part of this issue; delegation and send arrive with GEN-69 and GEN-301.
- Departures still to settle are under open questions: where the token may
  travel, Claude's handover, approvals in Manual and Read only, and the scope of
  a retry key.

## Open questions

Agent endpoint ([GEN-300](https://linear.app/gencberke/issue/GEN-300)), each a departure from T3 Code or a case it does not answer:

- **Where the token may travel.** T3 Code also puts the token in an ACP
  agent's process environment, so shell commands can call the app, and its
  Claude SDK passes server configuration on the command line. Any same-user
  process, including another Session's agent, can read both through `ps`.
  Recommendation: the provider's stdin pipe only, as written above. The cost is
  that a shell command the agent runs cannot call the app, which no GEN-300
  outcome needs.
- **How Claude Code receives the endpoint.** T3 Code uses the SDK's
  `setMcpServers`, a control request; the installed CLI has not been checked
  for it on the native control channel. Recommendation: the control request,
  probed first in the build. If the CLI refuses it, use `--mcp-config` with
  the path of a file readable only by the user (`0600`, in an app-private
  `0700` folder) removed once Claude acknowledges `initialize`, and record the
  remaining window in which a same-user process could read it. Never inline on
  the command line.
- **Approvals of the app's own tools.** T3 Code asks the user for them on ACP
  agents in its approval-required mode, and in a Claude read-only sandbox
  pre-approves only read tools. Recommendation: never ask, in every mode and on
  every provider, because the endpoint itself enforces the caller's permission
  ceiling; a read-only caller can still only start read-only Sessions. Ask
  only when the user's own provider rules demand it.
- **Scope of `request_id`.** T3 Code derives stable IDs within one provider
  session, so a retry after a runtime replacement or restart creates new work.
  Recommendation: scope it to the calling Session and keep its receipt
  durably, so a retry across a replacement or restart returns the first result.

- Decided on 2026-12-06 (D-72): one local MCP endpoint on the loopback interface serves every provider, with a credential bound to one Session and runtime and revoked on release, as T3 Code does. The owner had disliked MCP as an inefficient kind of tool, and chose it after the measurements. The [measurements](../reference/m2-agent-interface-findings.md) of 2026-12-06: five tools cost at most 725 tokens against a baseline of about 18,000 to 23,000; Claude Code accepts them over the stdio channel the adapter already holds and Codex as dynamic tools on its existing channel, both without a server, a port or a credential; Antigravity launches a stdio server passed at session start; a command-line tool cannot reach the app from Codex's sandbox. A call that waits must return within about a minute and be asked again, because Claude Code stops a call at 60 seconds by default and Antigravity at three minutes ([GEN-300](https://linear.app/gencberke/issue/GEN-300)).

Decided on 2026-12-06 (D-71), to be worked into the sections above when [GEN-69](https://linear.app/gencberke/issue/GEN-69) and [GEN-301](https://linear.app/gencberke/issue/GEN-301) start:

- An agent may address any Session, as in T3 Code. A Session it starts cannot have a wider permission level than its own (D-50).
- A delegated child on another provider shows in the parent's conversation and is at least as efficient and reliable as the provider's own subagents. Antigravity is a caller and a target like Codex and Claude Code.
