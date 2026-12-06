# The agent endpoint

Status: draft

Goal ([GEN-300](https://linear.app/gencberke/issue/GEN-300)): an agent in a
Session calls the app to start work in another Session, read it, wait for it
and stop it, and the app knows which Session is calling without trusting the
agent. One local MCP endpoint serves every provider (D-72). The behavior is in
[the spec's agent endpoint section](../specs/session-delegation.md#agent-endpoint);
this plan holds owners, order, checks and risks. Delegation
([GEN-69](https://linear.app/gencberke/issue/GEN-69)) and messages
([GEN-301](https://linear.app/gencberke/issue/GEN-301)) add tools on top of it
afterwards.

- **Scope:** the listener, the Session credential, five tools (`capabilities`,
  `start_session`, `read_session`, `wait`, `stop_session`), injection and
  own-tool approvals for Codex, Claude Code and Antigravity, Quit and restart
  behavior, the provider spec and architecture updates.
- **Not in scope:** delegated tasks, lineage, result delivery, send, the
  child-work presentation (GEN-68/GEN-69), OpenCode injection (GEN-302, which
  reuses the Antigravity path), outside-agent access, worktree choice for a
  started Session.
- **Dependencies:** the spec's open questions answered by the owner, or the
  recommendations accepted, before slice 2. Slice 0's probes before the slices
  they name.
- **Completion owner:** the implementer named on GEN-300 in Linear. One writer
  per path below; GEN-69 starts only after slice 3 lands, since it adds tools
  to the same modules.

## Acceptance

GEN-300's Done when, mapped to evidence: built for every supported provider
(slices 2 and 4 for Codex, Claude Code and Antigravity); the caller bound to
its Session and runtime and a second Session unable to borrow its credential
(slice 2's two-Session test and slice 6's `ps` and file checks); the
credential ending with the runtime (slices 1 and 5); a scripted provider and
one live call per provider (slices 2 to 6). Nothing new is visible beyond a
started Session appearing in the sidebar as any Session does, so the issue
closes on its checks; the owner tries it with GEN-69.

## Where the code lives

The endpoint is a door into the engine, not part of it, and adapters only carry
an address and a token. No new edge crosses the existing boundaries.

| Path | Owns | May depend on |
| --- | --- | --- |
| new crate `crates/sphyrna-agent-endpoint` | The loopback listener (hyper 1 and tokio, both already in the lockfile), `Host`/`Origin`/size checks, bearer extraction, MCP JSON-RPC (`initialize`, `tools/list`, `tools/call`, `ping`, cancellation), tool names, descriptions and input schemas, mapping a call to and from the contract types, and a handler trait `AgentCallHandler` it calls with the raw token, the call and a cancellation signal. It knows nothing about Sessions. | contracts |
| `sphyrna-contracts`, new module `agent_calls` | Serializable call and reply types and error codes for the five tools. Not generated into TypeScript until a screen needs them. | nothing of ours |
| `sphyrna-engine`, new module `agent_credentials` | Issuing a token when an attachment is prepared, the hash-to-scope map, revocation on release, loss, deletion and Quit, and resolving a token to a caller with the attachment-generation fence. | adds `sha2` and `getrandom` (both in the lockfile) |
| `sphyrna-engine`, new module `agent_calls` | The five operations: caller checks, permission ceiling, request-ID receipts, and calls into the existing first-message, history read and Stop paths. `wait` subscribes to Turn settlement and holds no lock. All changes go through `Engine::transition`. | existing engine modules |
| `sphyrna-provider` | `AgentEndpointGrant { url, authorization }` with a redacting `Debug`, as `RuntimeLaunch::agent_endpoint: Option<AgentEndpointGrant>`. | unchanged |
| `sphyrna-codex`, `sphyrna-claude`, `sphyrna-antigravity`, `sphyrna-acp` | Injection and own-tool approval per the spec; ACP gains the HTTP `McpServer` form. Each adapter scrubs its exact token from any provider text before it becomes an event. | unchanged |
| `sphyrna-provider-test-support`, `sphyrna-codex/bin/scripted_codex` | Scripted peers report the server configuration they received and their own arguments and environment, and make a real HTTP MCP call with the header they were given (plain `std::net::TcpStream`, no new dependency). | unchanged |
| `apps/desktop/src-tauri/src/agent_endpoint.rs` | Binding the listener at startup, giving the engine its address, implementing `AgentCallHandler` over the engine, closing it after runtimes on Quit. | everything |

`pnpm check:rust-boundaries` gains the rule that `sphyrna-agent-endpoint`
reaches neither the engine, an adapter, Tauri nor the desktop crate, and that
the engine does not depend on it.

## Slices

Each slice ends with its checks passing and a commit. Checks are selected by
[impact](../testing.md#select-checks-by-change-impact): focused Cargo suites
through the engine runner, one test process at a time, `CARGO_BUILD_JOBS=2`,
and `pnpm check --quick` before each commit. Nothing here opens a window.

0. **Probes** (no app change; live Turns only with the D-63 and D-73 models,
   recorded in the [findings](../reference/m2-agent-interface-findings.md)).
   Each answers a question the slice after it needs:
   - Claude Code: does the native control channel accept a server list after
     `initialize` (T3's `setMcpServers`), and does `--allowedTools
     mcp__bytebite-code__*` with `--permission-prompt-tool stdio` skip
     `can_use_tool` in Manual and Plan? (slice 2, 4)
   - Codex: does `config` on `thread/resume` replace the server of a thread
     loaded earlier in the same process and in a new process, and on
     `thread/fork`? Does a `wait` inside code mode block the model without the
     direct-only entry? Is `default_tools_approval_mode` honored in Read only,
     Accept edits and Full access? (slice 2, 4)
   - Antigravity: how a permission request names an MCP server and tool, so
     the adapter can match its own exactly. (slice 4)
   - All: does any provider write the `Authorization` value to its own files
     or logs, or into a child's environment? Search only files the run
     created or changed under the provider's own state folder. (slice 2 risk)
   - All: does each client accept a plain JSON response with no
     `Mcp-Session-Id`, as the spec's transport assumes? (slice 1)
1. **Listener and credentials.** The endpoint crate with `capabilities`
   answered through the handler; `agent_credentials` in the engine; host
   wiring. Checks: endpoint tests over a real loopback socket (wrong `Host`,
   any `Origin`, oversized body, missing/unknown/revoked token, method not
   found, protocol version echo, two tokens resolving to two callers); engine
   tests that a credential is revoked by the confirmed release of its
   attachment, on process loss, on Session deletion and on Quit, and that a
   shared Codex runtime revokes per attachment; `pnpm check:rust-boundaries`
   with a deliberate forbidden-edge probe.
2. **Grant and injection** in all three adapters. Checks per adapter with its
   scripted peer: the peer receives the server entry in the spec's shape, on
   start and on resume (and fork for Codex); its arguments and environment
   hold no token; its call reaches the endpoint as its own Session. One engine
   test with two scripted Sessions: A's call acts as A, B's as B, and after A's
   release A's token gets `401` while B still works. A peer that echoes its
   header in an error shows the token scrubbed from saved history.
3. **The five tools.** Engine tests with the fake provider: start inherits and
   steps down settings, refuses escalation and unknown models, passes
   admission, commits Session and Turn together; `request_id` returns the
   first receipt and refuses changed input, across an engine restart; read
   pages and cuts text within 16 KiB; wait returns on settlement, at its
   deadline with work untouched, at once for an idle Session, and ends when
   the call is cancelled; stop is the user's Stop and reports `no_active_turn`
   and `already_settled`; mutations from a Session with no active Turn are
   refused. Endpoint tests map each error code to an `isError` result.
4. **Own-tool approvals.** Scripted tests per adapter: a call to the app's
   tool creates no Request in any mode; a call to another MCP server's tool
   still does; Antigravity answers `allow_once`, not `allow_always`.
5. **Quit and restart.** Engine and host tests: after admission closes,
   mutations get `app_closing`, waits return at once, reads still answer; the
   listener closes after runtimes; a relaunch issues new tokens on a new port
   and the old ones fail.
6. **Live evidence**, one call per provider through the headless engine
   driver, run explicitly and one at a time: Claude Haiku 5.5, GPT-6 Luna at
   medium and Gemini 4 Hydrogen at medium each call `start_session` for a
   short Turn on a different provider, then `wait` (again if timed out) and
   `read_session`. Record from engine state, not prose: the new Session and its
   creator, the settled Turn, no Request for the app's tools, the token absent
   from `ps` output of the provider tree and from files the run changed. Also
   re-measure the tool definitions' cost with the final descriptions (Claude's
   `/context` with no Turn, Codex and Antigravity input-token deltas); it must
   stay near the measured 725, 376 and 879 tokens.
7. **Docs.** Architecture crate table and module maps, the provider specs'
   Interface sections (they now say `mcpServers: []` and list no endpoint),
   the glossary term for the endpoint, findings updated from slice 0, the
   spec set to `agreed`.

## Risks

- **Credential exposure.** The token is the whole identity. Command lines and
  environments of same-user processes are readable, so it travels only over
  stdin pipes (the Claude control request is unproven, slice 0). A provider
  that writes its configuration or request headers into its own history would
  let another Session's agent read a live token. Revocation on release bounds
  the damage. If slice 0 finds such a write, the fallback is to check at
  connection time that the TCP peer belongs to the runtime's owned process
  tree (sphyrna-runtime already knows it) before trusting the token; that is
  an addition beyond T3 Code and needs the owner's word. Provider error text
  that quotes the header is scrubbed before it is saved.
- **Concurrency with Turns and Stop.** Calls arrive while the caller's own
  Turn is running on the same engine. Every mutation goes through the single
  writer with a receipt; `wait` never holds the engine lock and wakes on a
  settlement signal; cancellation of the HTTP request ends it. A Stop of the
  caller during `start_session` either finds the Session committed (it stays,
  independent of its creator) or not at all. A `stop_session` racing the
  user's Stop is the same idempotent command. A late call after the caller's
  Turn settles is refused for mutations by the active-Turn check, and a call
  after its attachment's release by the generation fence.
- **Lifetime across restart and Quit.** The port and every token change at
  each launch; a resumed conversation must always receive the new entry, or
  Codex may keep the dead address from its saved thread configuration (slice
  0 checks). Quit closes the listener only after runtimes, so a closing Turn's
  last calls get answers instead of hanging until the provider's own timeout.
- **Provider drift.** `default_tools_approval_mode`, `omit_tools_from` and the
  Claude control request are provider details that can change between
  versions; the version policy and slice 6's live run catch them, and the
  channel-based routes in the findings remain the fallback (D-72).
- **Load on the owner's machine.** One idle listener costs nothing measurable;
  `wait` holds a connection, not a thread. Builds use two jobs.

## Known decisions

D-71 (any Session is a target; no wider permission level than the caller),
D-72 (one endpoint for every provider), D-50 (T3 Code as the default), D-63 and
D-73 (live models). Waits return within 50 s, as recorded with D-72.

## Implementation review

- **State:** not applicable; no implementation yet.
- **Last review:** none.
- **Open findings:** not assessed.

## Next step

The lead reviews the spec section and this plan, the owner answers the spec's
four open questions, then slice 0.
