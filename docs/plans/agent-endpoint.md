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
  started Session, fork (no adapter sends one).
- **Dependencies:** none open. The spec's two questions were decided on
  2026-12-07 by the lead session under the owner's standing instruction: the
  app's own tools never ask, and the connection origin check is built. The
  check is in `agent_credentials`, behind both the endpoint's gate and
  `Engine::agent_call`, using the client address the listener already passes;
  the lookup code is `sphyrna-runtime`'s `connection_owner`, which gives the
  engine its one new dependency edge.
- **Completion owner:** the implementer named on GEN-300 in Linear. One writer
  per path below; GEN-69 starts only after slice 3 lands, since it adds tools
  to the same modules.

## Acceptance

GEN-300's Done when, mapped to evidence: built for every supported provider
(slice 2 for Codex, Claude Code and Antigravity); the caller bound to its
Session and runtime and a second Session unable to borrow its credential
(slice 2's two-Session tests, the Codex two-thread live run and slice 5's
process and file checks); the credential ending with the runtime (slices 1
and 4); a scripted provider and one live call per provider (slices 2 to 5).
Nothing new is visible beyond a started Session appearing in the sidebar as
any Session does, so the issue closes on its checks; the owner tries it with
GEN-69.

## Where the code lives

The endpoint is a door into the engine, not part of it, and adapters only carry
an address and a token. No new edge crosses the existing boundaries.

| Path | Owns | May depend on |
| --- | --- | --- |
| new crate `crates/sphyrna-agent-endpoint` | The loopback listener (hyper 1 and tokio, both already in the lockfile), `Host`/`Origin`/size checks, `405` for `GET` and `DELETE`, bearer extraction, MCP JSON-RPC, tool names, descriptions and input schemas, mapping a call to and from the contract types, and a handler trait `AgentCallHandler`: a gate it awaits once per request before reading the body, with the raw token and the client socket's address, and an answer that receives what the gate accepted and the call. The drop-on-disconnect signal `wait` needs is not built yet: `handle` has no such parameter, and slice 3a adds it. It knows nothing about Sessions. | contracts |
| `sphyrna-contracts`, new module `agent_calls` | Serializable call and reply types, error codes and admission `reason` codes for the five tools. Not generated into TypeScript until a screen needs them. `SessionSummary` gains the creator attribution (user or agent with the creating Session), which is generated. | nothing of ours |
| `sphyrna-engine`, new module `agent_credentials` | Issuing a `bbc_` token in `open_attachment`; a registration guard kept on the attachment record whose drop removes the hash from the index, so every path that ends an attachment revokes it; the hash-to-scope index behind its own lock, outside the engine lock; resolving a token to a caller with the attachment-generation check. | adds `sha2` and `getrandom` (both in the lockfile) |
| `sphyrna-engine`, new module `agent_calls` | `Engine::accept_agent_credential`, the gate, which runs the origin lookup on a blocking thread, and `Engine::agent_call`, the one entry for the answer, which takes the blocking hop off the async runtime (the command dispatcher blocks its thread on the admission worker). The five operations: caller and Turn fences, permission and interaction-mode ceilings, request receipts, the history read, and Stop through the user's command. `wait` subscribes to the event broadcast before reading and reads again on lag. All changes go through `Engine::transition`. | existing engine modules |
| `sphyrna-engine`, `admission` and a new `agent_session_start` | `start_session`'s own admission with explicit provider, model, effort, modes, project and workspace, typed obstacles, no draft fences and no selection change. Shares the obstacle checks that do not depend on the draft. | existing engine modules |
| `sphyrna-engine`, `history_store` | A migration adding the creator attribution to the Session row and a durable agent request receipt table keyed by calling Session and `request_id`, holding the input digest and the first receipt. | — |
| `sphyrna-provider` | `AgentEndpointGrant { url, authorization }` with a redacting `Debug`, as `RuntimeLaunch::agent_endpoint: Option<AgentEndpointGrant>`, filled only when the launch opens an attachment. | unchanged |
| `sphyrna-codex`, `sphyrna-claude`, `sphyrna-antigravity`, `sphyrna-acp` | Injection and own-tool approval per the spec; ACP gains the HTTP `McpServer` form; Claude the `mcp_set_servers` control request. Each adapter removes text matching the token pattern from provider output, failure detail and the stderr tail before it leaves the adapter. | unchanged |
| `sphyrna-runtime` | The origin check's lookup, `connection_owner`: whether the runtime's root process, or a process below it (bounded walk), holds the connection from a loopback client address to the endpoint (`proc_pidinfo` and `proc_pidfdinfo`, as `lsof` does); the stderr tail removes credentials. | unchanged; the engine now depends on it for this lookup |
| `sphyrna-provider-test-support`, `sphyrna-codex/bin/scripted_codex` | Scripted peers report the server configuration they received and their own arguments and environment, and make a real HTTP MCP call with the header they were given (plain `std::net::TcpStream`, no new dependency). | unchanged |
| `apps/desktop/src-tauri/src/agent_endpoint.rs` | Binding the listener at startup, giving the engine its address, implementing `AgentCallHandler` over `Engine::agent_call`, and closing it when Quit begins. | everything |

`pnpm check:rust-boundaries` gains the rule that `sphyrna-agent-endpoint`
reaches neither the engine, an adapter, Tauri nor the desktop crate, and that
the engine does not depend on it.

## Slices

Each slice ends with its checks passing and a commit. Checks are selected by
[impact](../testing.md#select-checks-by-change-impact): focused Cargo suites
through the engine runner, one test process at a time, `CARGO_BUILD_JOBS=2`,
and `pnpm check --quick` before each commit once Rust builds are allowed.
Nothing here opens a window.

0. **Probes.** Done on 2026-12-06 with a throwaway server outside the repo;
   results in the
   [findings](../reference/m2-agent-interface-findings.md#slice-0-probes-for-the-build).
   They settled Claude's handover, Codex's per-thread identity and resume
   behavior, Antigravity's permission naming, the transport, and found
   Antigravity saving the token on disk. Slice 2 answered the two left open:
   Claude's allowed-tools rule does not cover Plan, and Codex's approval mode
   holds in Read only and Full access.
1. **Listener and credentials.** Built on 2026-12-06. The endpoint crate
   with `capabilities` answered through the handler; `agent_credentials` and
   `Engine::agent_call`; host wiring (`agent_endpoint.rs`, closed when Quit
   begins, `host.agent_endpoint` in the local error log when binding fails);
   `RuntimeLaunch::agent_endpoint` filled when an attachment opens, which no
   adapter reads until slice 2. The origin check came with slice 2. Checks,
   all passing:
   - `sphyrna-agent-endpoint::endpoint` over a real loopback socket: wrong
     `Host`, any `Origin`, wrong path, `GET` and `DELETE` refused before the
     handler; missing, non-bearer and unknown credentials `401` with nothing
     else; a declared and a chunked oversized body `413` without the handler;
     two tokens answered as two callers; the protocol requests (version echo
     and fallback, notification `202`, `tools/list`, `ping`, unknown method,
     unknown tool, parse error); close drops a call in flight and refuses new
     connections.
   - `agent_credentials_tests` in the engine library: each attachment's own
     credential, kept by a reused attachment; none without the endpoint;
     revoked on process loss, on quiet release (with a new credential for the
     next attachment), as Quit begins, and per attachment on a shared
     process. Deletion is not a path: a Session holding a runtime cannot be
     deleted. Replacement of a stale runtime ends the attachment the same way
     as a quiet release and has no test of its own.
   - `rust-boundaries`: the endpoint and the engine never depend on each
     other, tested in the tooling suite and probed with a forbidden edge.
   - After the Gemini Neon High review (2026-12-06): a cap of 32 connections,
     a 10 s body read limit and a 30 s header and idle limit, the credential
     looked up before the body is read, refusals that close the connection,
     an accept retry delay, a `tools/call` notification that runs nothing,
     duplicate `Host` or `Authorization` refused, the credential revoked when
     teardown begins, the attachment check also refusing a closing
     attachment or failed storage, and the index closed if serving fails.
     Each has a test that fails without it.
   - After the strict review of the assembled M2 work (2026-12-07, GEN-309):
     when every slot is taken, a new connection closes the oldest one that
     never presented an admitted credential, so clients without one cannot
     keep agents waiting in the listen backlog
     (`clients_without_a_credential_cannot_keep_an_agent_out`); admitted
     connections keep their slots.
2. **Injection and approvals, one adapter at a time** (Codex, Claude Code,
   Antigravity). Checks per adapter with its scripted peer: the peer receives
   the server entry in the spec's shape when an attachment opens and on a cold
   resume, never on a reused attachment; its arguments and environment hold no
   token; its call reaches the endpoint as its own Session; a call to the
   app's tools creates no Request in any mode, a call to another server's tool
   still does; a peer that prints its header in stderr and in an error shows
   it removed from saved history and failure detail. One engine test with two
   scripted Sessions on one shared Codex runtime: A acts as A, B as B, and after
   A's release A's token gets `401` while B still works. Each adapter's slice
   ends with one live `capabilities` call on its D-63/D-73 model.
   Built on 2026-12-07 with the origin check. Each adapter has an
   `agent_endpoint` suite (Codex, Claude Code, Antigravity) covering the
   checks above in Manual, Accept edits, Full access and Plan, each seen to
   fail without its code; the engine library and `connection_owner` test the
   origin check with a connection held by another process. Live, each on its
   model: Codex in Read only and Full access and Antigravity in Manual called
   `capabilities` as their own Session with no Request. Claude Code in Plan
   asked for the tool despite the rule, which the run showed as a Request;
   the adapter now allows the endpoint's own tools in Plan. A second live run
   in Plan on Claude Haiku 5.5 at medium then completed with 0 Requests, the
   endpoint answered the call as that Session, and the reply was its id.
3. **The tools, in three steps.**
   - 3a, reads: `read_session` pages and cuts text within 16 KiB; `wait`
     returns on settlement, at its deadline with work untouched, at once for
     an idle Session, again correctly after falling behind the broadcast, ends
     when the request is dropped, and refuses the caller's own Session. The
     drop-on-disconnect signal that last case needs is built here: the
     handler trait gains it and the listener supplies it.
   - 3b, `stop_session`: the user's Stop, `no_active_turn`,
     `already_settled`, the permission ceiling, and the Turn fence when the
     caller's Turn settles between entry and commit.
   - 3c, `start_session`: its own admission inherits and steps down settings,
     keeps Plan, refuses escalation and unknown models with typed errors, is
     not refused by a changing draft and leaves the selection alone; Session,
     Turn and creator commit together; `request_id` returns the first receipt
     with `replayed`, also after an engine restart, and refuses changed input.
   Endpoint tests map each error code to an `isError` result.
4. **Quit and restart.** Engine and host tests: Quit revokes every credential,
   drops open calls and closes the listener; a relaunch issues new tokens on a
   new port and the old ones fail.
5. **Live evidence** through the headless engine driver, run explicitly and
   one at a time: Claude Haiku 5.5, GPT-6 Luna at medium (with two Sessions on
   one Codex process, each calling `capabilities` and seeing itself) and Gemini
   4 Hydrogen at medium each call `start_session` for a short Turn on a
   different provider, then `wait` (again if timed out) and `read_session`.
   Record from engine state, not prose: the new Session and its creator, the
   settled Turn, no Request for the app's tools, no token in `ps -axeww`
   output, and a search of every file changed during the run under the home,
   temporary and cache folders for the token pattern (the Antigravity
   conversation database is the known hit unless the origin check makes it
   harmless). Re-measure the tool definitions' cost with the final
   descriptions; it must stay near the measured 725, 376 and 879 tokens.
6. **Docs.** Architecture crate table and module maps, the provider specs'
   Interface sections (they now say `mcpServers: []` and list no endpoint),
   the glossary term for the endpoint, the spec set to `agreed`.

## Risks

- **Credential exposure.** The token is the whole identity, and the
  adversary is another Session's agent using its own tools. Tokens travel
  only over stdin, and the probes found none in process arguments or
  environments, nor in Claude Code's or Codex's files. Antigravity does save
  it in its conversation database, so a live Antigravity token is readable;
  the origin check (owner's question) closes that, and revocation with the
  attachment bounds it otherwise. Claude's `mcp_status` reply and provider
  error text can echo the header, so adapters scrub by pattern and never log
  control replies whole.
- **Concurrency with Turns and Stop.** Calls arrive while the caller's own
  Turn is running on the same engine. Every mutation goes through the single
  writer with a receipt; the engine lock is released during version probes, so
  the originating Turn is captured at entry and must still be working at
  commit. `wait` holds no lock, subscribes before it reads and re-reads after a
  lag. A dropped request ends it. A Stop of the caller during `start_session`
  either finds the Session committed (it stays, independent of its creator) or
  fails the fence. A `stop_session` racing the user's Stop is the same
  command.
- **Codex thread state.** A loaded thread keeps the server it was loaded
  with, so a token can only change across a confirmed unload. If the adapter
  ever resumed a still-loaded thread for a new attachment, the thread would
  keep presenting the old, revoked token and every call would fail with
  `401`, visibly but without the tools. Slice 2's scripted test covers the
  unload-then-resume order.
- **Lifetime across restart and Quit.** The port and every token change at
  each launch; a cold resume always receives the new entry. Quit drops calls
  at once, which a still-running provider reports as a tool error.
- **Provider drift.** `default_tools_approval_mode`, `mcp_set_servers` and
  Antigravity's tool naming are provider details that can change between
  versions (Antigravity moved from 1.5.24 to 1.5.25 during this work); the
  version policy and slice 5's live run catch them, and the channel-based
  routes in the findings remain the fallback (D-72).
- **Load on the owner's machine.** One idle listener costs nothing measurable;
  `wait` holds a connection, not a thread. Builds use two jobs and wait for
  disk room.

## Known decisions

D-71 (any Session is a target; no wider permission level than the caller),
D-72 (one endpoint for every provider), D-50 (T3 Code as the default), D-63 and
D-73 (live models). Waits return within 50 s, as recorded with D-72. Settled
with the lead as routine on 2026-12-06: the token travels over stdin only,
Claude receives the server by control request, and `request_id` is per calling
Session, durable, with `replayed`.

## Implementation review

- **State:** slice 1 is on `main` (since `3e2363f3`): the endpoint crate,
  `agent_credentials`, `agent_calls`, the attachment hook in
  `provider_runtime`, Quit revocation in `lib.rs`, the host's
  `agent_endpoint.rs`. Slice 2 is on `main` (2026-12-07): the origin check
  and the Codex, Claude Code and Antigravity injection, unreviewed.
- **Last review:** the strict review of the assembled M2 work on 2026-12-07.
  Its only endpoint finding, clients without a credential holding every
  connection slot, is fixed in GEN-309. Before it, Gemini 4 Neon High
  reviewed slice 1 (fixes applied, listed under slice 1), and an advisor
  reviewed the spec and plan at `a938b44b` on 2026-12-06.
- **Open findings:** none for slice 1. Slice 2: an independent review, and
  a refused server entry failing the Turn on Codex and Antigravity (see the
  spec's endpoint failure modes) where the attachment should go on without
  the tools.

## Next step

Slice 3a, the read tools.
