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
[build plan](../plans/agent-endpoint.md) holds slices, owners and checks; the
[findings](../reference/m2-agent-interface-findings.md#slice-0-probes-for-the-build)
hold the probes behind the provider rows.

**Adversary.** The credential defends against another Session's agent using
its own tools as the same user: shell commands, file reads, `ps`. It does not
defend against arbitrary malware running as the user, which can already read
the app's own data.

### Endpoint

| Aspect | Behavior |
| --- | --- |
| Transport | MCP over Streamable HTTP, `POST http://127.0.0.1:<port>/mcp`. Each request carries one JSON-RPC message and gets one JSON response (no server-sent stream, no `Mcp-Session-Id`). A notification gets `202` with no body. `GET` and `DELETE` get `405` before any credential check; Claude Code and Antigravity send a `GET` (Antigravity without the header) and carry on. It answers `initialize`, `notifications/initialized`, `ping`, `tools/list` and `tools/call`; any other method, such as `server/discover`, gets JSON-RPC "method not found", and other notifications get `202`. `initialize` echoes the client's protocol version when supported, otherwise the newest supported. |
| Name | Providers see the server as `bytebite-code`. Claude Code names its tools `mcp__bytebite-code__<tool>`, Codex `bytebite-code.<tool>`, Antigravity `mcp_bytebite-code_<tool>`. |
| Address | IPv4 loopback only, on a port the OS chooses when the listener binds. The address changes with every app launch and is never saved. |
| Request checks | Exactly one `Host` header, `127.0.0.1:<port>`, and no `Origin` header, or `403`, so a web page or a DNS-rebound name cannot use it; no provider sends `Origin`. Then the credential, from exactly one `Authorization` header, is looked up and its [origin](#session-credential) checked before any of the body is read; a missing, malformed, unknown or revoked one, or one presented on a connection that neither its runtime's root process nor a process below it holds, gets `401` with `WWW-Authenticate: Bearer error="invalid_token"` and no detail about why. Only then is the body read: over 1 MiB, declared or as it arrives, gets `413`; one not sent within 10 s gets `408`. Every refusal closes its connection. |
| Bounds | At most 32 open connections. When all are taken, a new connection closes the oldest one that has never presented an accepted credential, but never one younger than 250 ms or one whose first request's credential is at the gate, so a local client without a credential cannot keep agents out and cannot cut an agent's new connection before its first request is answered. While no slot can be freed that way (every slot admitted, at the gate or young), the new connection waits for a slot for at most the 30 s header limit and is then closed unanswered; one client waits at a time and the rest wait in the listen backlog. Each connection serves one request at a time, so this also bounds calls in flight to the engine. A connection that sends no headers within 30 s, including an idle kept-alive one, is closed. A failed accept retries after 100 ms. What remains: holders of a live credential (the app's own agents) can fill every slot, and a sustained flood of new connections can keep an agent's new connection waiting behind it, up to that limit. Codex, Claude Code and Antigravity runtimes connect to it since slice 2. |
| Start | The host binds the listener while the engine starts, before admission opens, and gives the engine its address. If binding fails, the app works without it: attachments open with no endpoint, the failure goes to the local error log, and agents have no such tools. |
| Quit | When Quit begins, every credential is revoked, open calls are dropped and the listener closes. Shutdown already records running Turns as interrupted and takes every runtime in one step, after which no call could pass the attachment check anyway. |
| Restart | Nothing about the endpoint survives a relaunch: owned runtimes are reaped at launch, credentials lived only in memory, and the new listener has a new port. A resumed conversation (Codex `thread/resume`, Claude `--resume`, Antigravity `session/load`) receives the new address and a new credential. |

### Session credential

- **Owner.** The credential belongs to one attachment: the Session's use of
  one runtime, opened once and reused by its later Turns. The engine issues it
  where it opens the attachment (`open_attachment`), not per Turn, because a
  `RuntimeLaunch` is built for every Turn. The attachment record holds the
  credential's registration and revokes it as soon as the attachment's
  teardown begins (every caller of the runtime's close request ends the
  attachment), not when the provider has finished closing: quiet release,
  replacement, process loss, a protocol violation and shutdown. A
  Session cannot be deleted while it holds a runtime, so a deleted Session's
  credential is already gone.
- **Form.** `bbc_` followed by 43 base64url characters encoding 32 bytes from
  the operating system's secure random source. The fixed prefix lets the
  scrubbing and the no-token checks match by pattern. The engine keeps only
  the SHA-256 hash, in an index outside the engine lock, mapping to the scope:
  Session ID, provider instance and attachment generation. Lookup by the hash
  of a 256-bit secret needs no constant-time comparison.
- **Acceptance in one place.** Every request, the protocol's own and tool
  calls alike, passes the same two engine entries. The endpoint's gate,
  `Engine::accept_agent_credential`, receives the token with the connection's
  client address and refuses one that is not live or is presented from
  outside its runtime's process tree. The answer, `Engine::agent_call`,
  receives what the gate accepted and refuses a credential revoked or
  withdrawn since, one whose Session no longer holds an attachment of that
  generation, and everything once Quit has begun.
- **Origin.** A token is accepted only on a connection held by the root
  process of the token's own runtime or by a process below it (decided on
  2026-12-07, below). The adapter names that root on the grant, by PID and
  the kernel's unique process ID, before the token reaches the provider;
  until then the token is refused. For each request the engine reads the
  root's descriptors and sockets as `lsof` does (`proc_pidinfo` and
  `proc_pidfdinfo`, no privilege needed for the user's own processes) and,
  only if the root does not hold the connection, its children's and theirs,
  breadth first, at most four levels and 64 processes. A process counts
  against the 64 as soon as it is listed, and a listing asks for no more
  children than the room left, so a refusal that walks the whole budget
  costs at most 64 descriptor reads, 63 child listings (each a scan of the
  kernel's process table) and 63 identity reads. It accepts the token
  if one of them holds the TCP connection from the request's client address
  to the endpoint's address. Every process trusted is checked by its unique
  ID before and after its sockets are read, and a child counts only when the
  kernel records that exact root (or parent) instance as its parent, so a
  reused PID cannot pass. It runs once per request, at the gate before the
  body is read, on a blocking thread and with no lock held; the answer only
  checks that the credential is still live. One query sizes each descriptor
  list and sockets are read newest first, where a fresh connection usually
  is. A lookup the root answers measured about 0.1 to 0.35 ms on a test
  process; one level below the root about 0.3 ms; a refusal that walks a
  small tree well under 0.1 ms. It runs per request rather than per
  connection because a closed connection's client address can be taken by
  another process. A refusal is the same `401` with no detail as any other
  bad credential, and nothing is logged: no existing local error kind
  describes it truthfully. Processes below the root are accepted so that a
  provider started through a wrapper that does not `exec` it (an npm shim,
  a shell script, a helper process) still reaches its tools; a shell command
  the agent runs is such a process too, and it could already act as the
  Session through the agent.
- **Identity.** A call's caller is whatever its token's scope says. No tool
  input names the caller; any Session or Turn ID an agent passes is only a
  target. Each call checks that the Session still holds an attachment of that
  generation. A mutating call captures the caller's active Turn at entry, and
  its commit requires that Turn still to be working.
- **Handover.** The token travels only over the provider's own stdin pipe
  (see [injection](#injection-per-provider)): never on a command line, in a
  process environment, in a file the app writes, in SQLite, in a log, in an
  event to the UI or in a contract type. Its debug form prints `[redacted]`.
  Processes the agent starts do not inherit it. Each adapter removes anything
  matching the token pattern from each provider frame before it becomes an
  event or saved failure detail, including the stderr tail, which on a shared
  Codex process can hold another Session's output. A credential that streams
  across several deltas (an agent echoing it, a command printing it in
  pieces) is in no single frame, so the engine removes it as the live Item
  assembles: each assistant, reasoning or output delta is read together with
  the last 46 bytes of that Item's live text or output, and when it completes
  a credential there, the live Item is rewritten without it before anything is
  published or saved. Only those bytes and the first 47 bytes of the delta
  can complete a credential across the boundary, so only they are read, from
  a fixed buffer, with no copy of the delta. An adapter can also complete an
  Item with the whole text or output it accumulated from such deltas
  (Antigravity's reply and reasoning, Codex's command output and
  reasoning); the engine removes credentials from every completed or
  replaced Item's text and output as it ingests them, for every provider.
  What remains: the leading part of such a credential is shown live until
  the delta that completes it arrives (never saved: an unfinished Item's text
  is not stored), and a credential whole inside one delta relies on the
  adapter's per-frame removal.
- **Why a second Session cannot borrow it.** Every attachment has its own
  token, identity comes from the token alone, and the app never puts it where
  another Session's agent can read it. Probes found it in no process's
  arguments or environment on any provider, and in no file for Claude Code
  and Codex. **Antigravity writes it into its own conversation database**
  (`~/.gemini/antigravity-cli/conversations/<id>.db`, readable by the user), so
  another Session's agent can read a live Antigravity token there. The
  origin check makes that copy useless: a process outside that Antigravity
  runtime's process tree presenting it gets `401`, and another Session's
  agent runs under its own runtime's root. Revocation bounds it to the
  attachment's life as well.
- **End.** Revoked with the attachment. There is no separate idle or maximum
  lifetime: a quiet attachment is released after 30 minutes anyway. A Codex
  runtime shared by several Sessions holds one credential per attachment, and
  releasing one revokes only that one.
- **Not issued** for title generation, provider checks, sign-in or any probe.

### Tools

Five tools, each with a short description and the parameters below; their
definitions must stay within the measured cost of about 725 tokens on any
provider. Results are MCP `structuredContent` with the same JSON as text. A
result never exceeds 16 KiB: message text is cut at 4,000 characters with
`truncated: true`, and lists are paged. Permission levels are the app's, as
each provider offers them.

| Tool | Input | Output |
| --- | --- | --- |
| `capabilities` | none | The caller (Session, provider instance, and the calling Turn's model, effort, permission level and interaction mode, which the other tools hold it to); each provider instance with `available` or the reason it is not (not installed, signed out, incompatible, updating), its models (custom and the caller's own first, at most 8 others plus a count of the rest) and the permission levels it offers; `wait_max_seconds` (50). |
| `start_session` | `message` (literal text, required); optional `provider_instance`, `model`, `effort`, `permission_level`, `title`, `request_id` | `session_id`, `turn_id`, the effective provider instance, model, effort, permission level and interaction mode, and `replayed`. |
| `read_session` | `session_id`; optional `after` (cursor), `limit` (default 20, at most 50) | Title, provider instance, model, permission level, `status` (`idle`, `running`, `waiting` for a Request, `stopping`), the active Turn and the latest settled Turn with its outcome, open Requests (ID and kind only, at most 20), creator attribution, and user and assistant messages after the cursor, oldest first, with `next` when more remain. A page holds fewer than `limit` messages when the next one would pass 16 KiB; the first is always shown, cut to fit. The title and a Turn's error are cut at 500 characters. |
| `wait` | `session_id`; optional `turn_id`, `timeout_seconds` (1 to 50, default 50) | `turn_id`, its status and outcome, `settled`, `timed_out`, the final reply when settled (cut as above) and the count of open Requests. |
| `stop_session` | `session_id`; optional `turn_id` | `turn_id` and `stopping`, `interrupted` or `already_settled`. |

Rules:

- **Any Session is a target** for reads, waits and stops (D-71), archived ones
  included. A deleted or unknown Session is `session_not_found`.
- **Mutations need the caller's working Turn,** at entry and at commit.
  `start_session` and `stop_session` from a Session with no working Turn (a
  late call after the Turn settled, a background task) are refused with
  `caller_not_active`, as in T3 Code.
- **`start_session`** has its own admission path with explicit inputs; it
  does not use the user's draft, does not change the user's selection and is
  not refused because the draft changed. It creates an independent top-level
  Session in the caller's project and workspace folder, records the caller as
  its creator and starts its first Turn with `message` exactly as given.
  Omitted settings inherit the caller's. A different provider instance with no
  model uses its first advertised model. An explicit permission level wider
  than the caller's is `permission_escalation_denied`; an inherited one the
  target does not offer steps down to the broadest it offers. The interaction
  mode is inherited and never widens: a caller in Plan starts a Session in
  Plan (T3 Code). Obstacles the user's first message would meet (provider
  updating, recovery pending, provider changed during its version check) are
  `not_admitted` with a typed `reason`. It returns once the Session and Turn
  are committed, not when the provider starts. Other workspace choices arrive
  with the worktree package. As built: `permission_level` is a runtime mode
  the target lists in `capabilities`; an omitted one is the caller's own
  mode where the target offers it within the caller's level, otherwise the
  broadest mode no wider, and `permission_escalation_denied` when it offers
  none or has no Plan for a caller in Plan. A caller in Plan has the
  narrowest level (the Plan rule below), so its Session starts in Plan at
  the target's narrowest runtime mode. The target instance must have
  passed its provider check and not be rechecking (`provider_unavailable`
  otherwise): a recheck clears the catalog it replaces, and the user's first
  message waits for it too. An explicit model must be in its catalog and an
  explicit effort among that model's (`model_unavailable`). The effort is
  resolved as the user's own selection is, so the target never receives one
  it cannot run (Claude Code and Antigravity fail a Turn without one): an
  inherited effort the model does not offer steps to the model's default,
  and a model that offers no effort (OpenCode's until a Session reports
  them) runs without one, refusing a named effort (`model_unavailable`). The
  caller's own model missing from the catalog lists no efforts, so there
  only the caller's own effort is accepted, inherited or named. The Session
  shares the caller's ready linked worktree, recorded as reused. An explicit
  title is kept and no title generation is started for it. The new Session
  is not selected; its summary names the caller as `created_by_session_id`.
  `not_admitted` carries `reason`:
  `provider_updating`, `provider_changed` (setup, profile or version changed
  during the check), `recovery_pending`, `version_check_failed`,
  `provider_incompatible` or `workspace_unavailable` (the folder changed or
  a branch switch is changing it).
- **`request_id`** makes `start_session` idempotent per calling Session, kept
  durably: the same ID with the same input returns the first receipt with
  `replayed: true`, across runtime replacement and restart; with different
  input it is `request_conflict`. Without one, every call creates new work.
  Input is compared by a SHA-256 digest of every argument but `request_id`
  (1 to 256 bytes); receipts are kept in the store (schema 15) until the
  calling Session is deleted.
- **`wait`** pins `turn_id`, or the target's active Turn, or else its latest
  Turn, at the time of the call. It subscribes to the engine's events before
  reading state, and reads again only when that Turn settles, its Session is
  deleted, or it falls behind; a working Turn's other changes (each Item,
  task, usage and model event) do not wake it to read. Every waiter still
  receives each engine event of the app to match and discard, since the
  engine has one broadcast and no settlement-only signal. It returns as soon
  as that Turn settles, or at the deadline with `timed_out: true`; the work
  continues and the agent calls `wait` again. An idle Session returns at
  once. A Request opening does not end the wait; its count is in every
  response. A wait on the
  caller's own Session is `invalid_request`. The deadline is capped at 50 s so
  the call ends before Claude Code's 60 s tool limit; Antigravity allows three
  minutes and Codex longer. A dropped HTTP request (the caller's Turn stopped)
  is the cancel: the wait ends with no effect. The endpoint drops the call
  when its client closes the connection, and the wait holds nothing outside
  that call: between its reads it keeps only its event subscription and a
  timer, never a thread or the engine lock.
- **`stop_session`** is the user's Stop on that Session, through the same
  command. A target with a wider permission level than the caller's is
  `permission_escalation_denied` (a target counts at its runtime mode, in
  Plan or not); a Session with no active Turn is `no_active_turn`; a
  settled `turn_id` is `already_settled`. Levels compare
  on the shared permission ladder of each provider's runtime modes; a
  provider without runtime modes counts as the narrowest level as a caller
  and the widest as a target, unless both lack them. The caller's Turn, the
  ceiling and the Stop are checked and committed in one step under the
  engine lock. The result is `stopping` once the Stop is recorded, or
  `interrupted` if the Turn had already ended that way.
- **A caller in Plan has the narrowest level** for both `start_session`
  and `stop_session`, on every provider, whatever its runtime mode (decided
  by the lead on 2026-12-07). On Claude Code and Antigravity, Plan replaces
  the runtime mode: the provider runs in its own plan mode and the adapter
  approves nothing but the app's own tools, so anything past reading asks
  the user, and the
  ceiling matches what the Turn can do. On Codex, Plan is a collaboration
  mode over the runtime mode's sandbox and approval policy, so a Codex Turn
  in Plan at Full access could still write unasked; through the app it is
  held to the narrowest level anyway, which never widens.

Errors are tool results with `isError: true` and
`{"error": {"code", "message", "retryable", "reason"?}}`: `invalid_request`,
`caller_not_active`, `session_not_found`, `turn_not_found`,
`provider_unavailable`, `model_unavailable`, `permission_escalation_denied`,
`not_admitted`, `request_conflict`, `no_active_turn` and `endpoint_error`
(an internal failure; the only retryable one). Messages are written for the
model and say what to do next, such as "call `capabilities` for available
models".

### Approvals of the app's own tools

Calls to the app's own tools never create a Request, in every mode and on
every provider; the endpoint enforces the caller's scope and permission
ceiling instead (decided on 2026-12-07, below). A call to another server's
tool still asks as today. A request for one of the app's tools that still
reaches the app, for example through a user's own deny or ask rule, is shown
as a normal approval and never overridden, with one known departure: in
Claude Code's Plan mode every such request is allowed, because there it
cannot be told apart from Plan's own ask (decided on 2026-12-07, below).

Two known properties of this mechanism: on Claude Code outside Plan (the
`mcp__bytebite-code__*` rule) and on Codex (the approval mode on the server
entry) the approval covers every tool the `bytebite-code` server lists, not
only the endpoint's named tools; and a user's own server named
`bytebite-code` collides with the app's: Codex replaces it on the app's
threads, Claude Code's rule would allow its tools, and what Antigravity does
with two entries of one name has not been probed.

| Provider | How | Probe |
| --- | --- | --- |
| Claude Code | Launch with `--allowedTools mcp__bytebite-code__*` (a rule naming tools, not a secret), as T3 Code does. Plan mode asks past the rule, so in Plan the adapter answers `allow` without creating a Request when `tool_name` is exactly `mcp__bytebite-code__` followed by one of the endpoint's tool names, once the Turn's `init` has verified its mode and workspace; a background child's request that arrives before then is shown as a normal approval. | In Manual, no `can_use_tool` arrives with the rule; one arrives without it. Live in Plan through the app (2026-12-07, Claude Haiku 5.5 at medium, Claude Code 2.1.330), a `can_use_tool` for `mcp__bytebite-code__capabilities` arrived despite the rule and became a Request. With the Plan allow added, a second live run in Plan (same model and version) called `capabilities` as its own Session with no Request. |
| Codex | `default_tools_approval_mode = "approve"` on the server entry. Without it a call asks, and fails in Full access, where the approval policy is never. | In Accept edits (slice 0), and live in Read only and Full access through the app (2026-12-07, GPT-6 Luna at medium), calls ran with no request. |
| Antigravity | The adapter answers `allow_once` without creating a Request when `toolCall.name` is exactly `mcp_bytebite-code_` followed by one of the endpoint's tool names. | The request carries that name, `kind: other` and options `allow` (`allow_once`) and `deny`. Live in Manual through the app (2026-12-07, Gemini 4 Hydrogen at medium, Antigravity 1.5.25), the call ran with no Request. |
| OpenCode | As Antigravity, with [GEN-302](https://linear.app/gencberke/issue/GEN-302). | — |

### Injection per provider

| Provider | Where the address and token go | Resume |
| --- | --- | --- |
| Codex | The per-thread `config` of `thread/start`: `mcp_servers.bytebite-code` with `url`, `http_headers.Authorization` and `default_tools_approval_mode`. Only this key is set, so the user's own servers stay. Several Sessions on one Codex process each get their own entry on their own thread, and each thread presents only its own token (probed with two threads). Codex connects when the thread starts. | Sent again with the new attachment's token on the cold `thread/resume` that opens an attachment. A thread keeps the server it was loaded with: a `thread/resume` with a different token on a loaded thread is ignored, and the bare `thread/resume` the adapter uses to read settings keeps it. So a token never changes on a loaded thread; a new attachment resumes only after Codex confirms the old one unloaded, as the [Codex spec](codex.md) already requires. The title thread gets none. Code mode is not active on these threads (calls arrive as plain `mcpToolCall` items), so there is no second, wait-only registration; add T3 Code's only if code mode appears. |
| Claude Code | The control request `mcp_set_servers` after `initialize` and before the first prompt, with `{"bytebite-code": {"type": "http", "url", "headers"}}`; the prompt waits for its success reply, which lists the server as added. Never as an `--mcp-config` argument. Claude's `mcp_status` reply echoes the header, so control replies are never logged whole. Calls stay under 60 s, so no `MCP_TOOL_TIMEOUT` is set. | Each runtime has one attachment, so a `--resume` replacement is a new launch with a new credential. |
| Antigravity | `mcpServers` of `session/new` and `session/load`: `{"type": "http", "name": "bytebite-code", "url", "headers": [{"name": "Authorization", "value"}]}`, the user's own servers loading as today. Nothing in the process environment. | `session/load` in a new process with a new credential. |
| OpenCode | The same ACP field; `initialize` advertises HTTP. | With [GEN-302](https://linear.app/gencberke/issue/GEN-302). |

Fork is not sent by any adapter today; the Session that a fork creates would
get its own credential like any new attachment.

### Endpoint failure modes

| Failure | Behavior |
| --- | --- |
| Listener cannot bind | App runs without agent tools; a local error log entry (`host.agent_endpoint`); attachments open without the endpoint. A later launch tries again. |
| Unknown, revoked or missing token | `401`. No state is read or changed. |
| Caller's attachment ended during a call | A read or wait ends; a mutation not yet committed is refused with `caller_not_active`. |
| Caller's Turn stopped during a call | The provider drops the HTTP request. A wait ends. A mutation not yet committed fails the Turn fence; one already committed stands, since a started Session is independent of its creator. |
| Lost response after a mutation | With `request_id`, a retry returns the first receipt with `replayed: true`. Without it, the agent can find the Session with `read_session`. |
| Target provider unavailable or model unknown | `provider_unavailable` or `model_unavailable` before anything is committed. |
| Admission refuses | `not_admitted` with its `reason`; nothing committed. |
| Quit | Credentials revoked, open calls dropped, listener closed; the provider reports a tool error to its model if its Turn is still alive. |
| Provider ignores or rejects the injected server | The attachment works without the tools and the Turn is not failed for it, per provider below; the refused entry's credential is never accepted. Nothing is written to the local error log. |
| Internal error | `endpoint_error`, retryable; the chat goes on. |
| Malformed JSON-RPC, oversized or stalled body | JSON-RPC parse error, `413` or `408`; a size or time refusal closes the connection. |
| A `tools/call` with no `id` | A notification: `202` and nothing runs. |

What happens when a provider refuses the injected server or cannot reach it:

- **Codex.** The entry is part of `thread/start` or the cold `thread/resume`,
  which the adapter waits on for up to 15 s. If Codex answers that request
  with an error, the adapter withdraws the credential, so it is refused like
  a revoked one, and sends the same request once more without the entry; the
  attachment goes on without the tools, or fails with Codex's message,
  scrubbed, if the second request is refused too. No reply within 15 s or a
  failed connection fails the attachment and the Turn without a second try.
  If Codex accepts the entry and then cannot connect, the adapter is not
  told; the Turn runs on Codex's own handling, without the tools, which has
  not been probed.
- **Claude Code.** The first prompt waits up to 15 s for the reply to
  `mcp_set_servers`. Any reply, success or error, lets the attachment go on;
  after an error the adapter withdraws the credential, so it is refused like
  a revoked one, and the attachment works without the tools and the user
  sees nothing. No
  reply within 15 s, or Claude Code ending first, fails the attachment and the
  Turn fails with "Claude did not answer the app's agent tools in time" or
  "Claude ended while receiving the app's agent tools". Stop and Quit end the
  wait at once, as they end the wait for `initialize`.
- **Antigravity.** The entry is part of `session/new` or `session/load`,
  waited on for up to 60 s. If the agent refuses that request, the adapter
  withdraws the credential and sends the same request once more without the
  entry (a refused load is loaded again, never replaced by a new
  conversation); the attachment goes on without the tools, or fails with
  "Antigravity could not start a conversation" or "could not reopen this
  conversation" and the agent's reason, scrubbed, if the second request is
  refused too. No reply within 60 s or a broken connection fails it without a
  second try. If the agent accepts the entry and then cannot connect, the
  adapter is not told.

The endpoint is unreachable while a grant exists only in a race with Quit or
with serving failing: credentials are issued only while the listener serves.

Checkable invariants:

- A call presenting Session A's token acts as A and nothing else; with B's
  token as B, also when A and B share one Codex process; with a revoked token
  it is refused before any state is read.
- No string matching the token pattern appears in any process's arguments or
  environment, in SQLite, in the local error log, in saved failure detail, in
  events or in UI contracts.
- A credential is revoked by the time its attachment ends, on every path.
- `wait` never runs past its deadline, holds no engine lock while it waits and
  leaves the target's work unchanged.
- `start_session` never creates a Session with a wider permission level or
  interaction mode than its caller's (a caller in Plan counting as the
  narrowest level), never commits an effort its target's model does not
  offer, never changes the user's selection, and with one `request_id`
  creates at most one Session.

## Existing foundation and differences from the reference

Session creation, permission requests, queues, instance selection, durable history and background-origin Turns already exist in the engine. Add caller binding, a local agent interface in both adapters, receipts, lineage, delivery recovery and real Session navigation. Every provider receives the [agent endpoint](#agent-endpoint) as written there; Sphyrna's shared Codex process keeps per-Session isolation through per-thread configuration. Claude uses its native CLI in place of T3's SDK. A native subagent capability is unnecessary. Verify one cross-provider round trip and verify that a second Session cannot borrow its credential. Remote targets and outside-agent access are deferred.

For the [agent endpoint](#agent-endpoint), against T3 Code:

- Same: one authenticated HTTP MCP endpoint on loopback shared by every
  provider; a random token per provider session whose hash and scope the app
  keeps; revocation when the provider session is released; Codex injection in
  per-thread configuration on start and resume; Claude's server set by the
  `setMcpServers` control request and its tools pre-approved by an
  allowed-tools rule; the typed failure results; mutations needing the
  caller's live Turn; a started Session no wider than its caller, in permission
  level and interaction mode.
- Waits return within 50 s and are asked again (decided with D-72). T3 Code
  waits ten minutes by default and up to an hour, raising Claude's and Codex's
  tool timeouts to 65 minutes; Antigravity cannot be raised that way.
- The token travels over stdin only (settled with the lead as a routine
  choice). T3 Code also puts it in an ACP agent's environment, so shell
  commands can call the app, and passes server configuration where `ps` can
  read it; another Session's agent could read both. A shell command the agent
  runs therefore cannot call the app, which no GEN-300 outcome needs.
- `request_id` is scoped to the calling Session and kept durably, with
  `replayed` on the result (settled with the lead). T3 Code derives stable IDs
  within one provider session, so its retry after a runtime replacement or
  restart creates new work.
- No idle or maximum credential lifetime: T3 Code's 24-hour liveness window
  exists because its endpoint also serves outside clients; here the credential
  ends with its attachment.
- No second, wait-only Codex registration: code mode is not active on the
  adapter's threads (probed). T3 Code needs it for its own Codex settings.
- Five tools for GEN-300. T3 Code's thread list, metadata update, batch
  creation, `activity` read view and workspace strategies, its preview, worktree
  and pull request tools, scheduled tasks and outside-agent OAuth are not
  part of this issue; delegation and send arrive with GEN-69 and GEN-301.

## Open questions

None for the agent endpoint.

Decided on 2026-12-07 by the lead session under the owner's standing
instruction for this run (the lead decides questions that follow from the
existing rules and informs the owner afterwards), for
[GEN-300](https://linear.app/gencberke/issue/GEN-300):

- **Approvals.** Calls to the app's own tools never create a Request, in every
  mode and on every provider; the endpoint enforces the caller's permission
  ceiling instead. A call to another server's tool still asks as today. T3
  Code asks for the app's tools on ACP agents in its approval-required mode
  and, in a Claude read-only sandbox, pre-approves only read tools; a
  read-only caller here can still only start read-only Sessions.
- **Where a connection comes from.** Build the origin check: when a
  connection presents a token, look up which process owns the client socket
  (unprivileged, as `lsof` does) and admit the token only if that process is
  the root process of the token's own runtime, for every provider alike. T3
  Code has the same Antigravity exposure and does nothing about it. A refused
  origin gets the same `401` with no detail as any other bad credential. Built
  as described under [Origin](#session-credential). Widened later the same
  day after an outside review: a process below that root is admitted too, so
  a provider behind a wrapper that does not `exec` it keeps its tools; the
  security property is unchanged, since another Session's agent runs under
  a different root and a Session's own agent can already use its own token.
  Decided by the lead session; the owner is informed.
- **Claude Plan mode.** Plan mode asks for the app's tools past the
  allowed-tools rule, so there the adapter allows exactly the endpoint's tools
  itself. A user's own ask rule for those tools cannot be told apart from
  Plan's ask and is overridden in Plan; this is a known departure from never
  overriding such a rule, accepted because the endpoint enforces the caller's
  permission ceiling. Decided by the lead session; the owner is informed.

- Decided on 2026-12-06 (D-72): one local MCP endpoint on the loopback interface serves every provider, with a credential bound to one Session and runtime and revoked on release, as T3 Code does. The owner had disliked MCP as an inefficient kind of tool, and chose it after the measurements. The [measurements](../reference/m2-agent-interface-findings.md) of 2026-12-06: five tools cost at most 725 tokens against a baseline of about 18,000 to 23,000; Claude Code accepts them over the stdio channel the adapter already holds and Codex as dynamic tools on its existing channel, both without a server, a port or a credential; Antigravity launches a stdio server passed at session start; a command-line tool cannot reach the app from Codex's sandbox. A call that waits must return within about a minute and be asked again, because Claude Code stops a call at 60 seconds by default and Antigravity at three minutes ([GEN-300](https://linear.app/gencberke/issue/GEN-300)).

Decided on 2026-12-06 (D-71), to be worked into the sections above when [GEN-69](https://linear.app/gencberke/issue/GEN-69) and [GEN-301](https://linear.app/gencberke/issue/GEN-301) start:

- An agent may address any Session, as in T3 Code. A Session it starts cannot have a wider permission level than its own (D-50).
- A delegated child on another provider shows in the parent's conversation and is at least as efficient and reliable as the provider's own subagents. Antigravity is a caller and a target like Codex and Claude Code.
