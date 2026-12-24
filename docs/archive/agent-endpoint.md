> Historical assignment retired 2026-12-25 from `docs/plans/agent-endpoint.md`. Original statuses, links and steps confer no authority or acceptance. See [session-delegation](../specs/session-delegation.md). Separate scope remains with [GEN-302](https://linear.app/gencberke/issue/GEN-302).

# The agent endpoint

Status: active. The original slice order below records the build from its
starting revision. Check the linked issues and [M2 baseline](../status.md)
before resuming. Earlier review results cover only their named revisions.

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
  reuses the Antigravity path; built 2026-12-07 with its slice 7), outside-agent access, worktree choice for a
  started Session, fork (no adapter sends one).
- **Dependencies:** none open. The spec's two questions were decided on
  2026-12-07 by the lead session under the owner's standing instruction: the
  app's own tools never ask, and the connection origin check is built. The
  check is in `agent_credentials`, behind both the endpoint's gate and
  `Engine::agent_call`, using the client address the listener already passes;
  the lookup code is `bytebite-code-runtime`'s `connection_owner`, which gives the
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
| new crate `crates/bytebite-code-agent-endpoint` | The loopback listener (hyper 1 and tokio, both already in the lockfile), `Host`/`Origin`/size checks, `405` for `GET` and `DELETE`, bearer extraction, MCP JSON-RPC, tool names, descriptions and input schemas, mapping a call to and from the contract types, and a handler trait `AgentCallHandler`: a gate it awaits once per request before reading the body, with the raw token and the client socket's address, and an answer that receives what the gate accepted and the call. The drop-on-disconnect signal is the answer's future itself: the listener drops it when the client's connection closes mid-call (half-close stays off) or the endpoint closes, as the trait documents, so a `wait` that keeps everything inside that future ends holding nothing. It knows nothing about Sessions. | contracts |
| `bytebite-code-contracts`, new module `agent_calls` | Serializable call and reply types, error codes and admission `reason` codes for the five tools. Not generated into TypeScript until a screen needs them. `SessionSummary` gains the creator attribution (user or agent with the creating Session), which is generated. | nothing of ours |
| `bytebite-code-engine`, new module `agent_credentials` | Issuing a `bbc_` token in `open_attachment`; a registration guard kept on the attachment record whose drop removes the hash from the index, so every path that ends an attachment revokes it; the hash-to-scope index behind its own lock, outside the engine lock; resolving a token to a caller with the attachment-generation check. | adds `sha2` and `getrandom` (both in the lockfile) |
| `bytebite-code-engine`, new module `agent_calls` | `Engine::accept_agent_credential`, the gate, which runs the origin lookup on a blocking thread, and `Engine::agent_call`, the one entry for the answer, which takes the blocking hop off the async runtime (the command dispatcher blocks its thread on the admission worker). The five operations: caller and Turn fences, permission and interaction-mode ceilings, request receipts, the history read, and Stop through the user's command. `wait` subscribes to the event broadcast before reading and reads again on lag. All changes go through `Engine::transition`. | existing engine modules |
| `bytebite-code-engine`, `admission` and a new `agent_session_start` | `start_session`'s own admission with explicit provider, model, effort, modes, project and workspace, typed obstacles, no draft fences and no selection change. Shares the obstacle checks that do not depend on the draft. | existing engine modules |
| `bytebite-code-engine`, `history_store` | A migration adding the creator attribution to the Session row and a durable agent request receipt table keyed by calling Session and `request_id`, holding the input digest and the first receipt. | — |
| `bytebite-code-provider` | `AgentEndpointGrant { url, authorization }` with a redacting `Debug`, as `RuntimeLaunch::agent_endpoint: Option<AgentEndpointGrant>`, filled only when the launch opens an attachment. | unchanged |
| `bytebite-code-codex`, `bytebite-code-claude`, `bytebite-code-antigravity`, `bytebite-code-acp` | Injection and own-tool approval per the spec; ACP gains the HTTP `McpServer` form; Claude the `mcp_set_servers` control request. Each adapter removes text matching the token pattern from provider output, failure detail and the stderr tail before it leaves the adapter. | unchanged |
| `bytebite-code-runtime` | The origin check's lookup, `connection_owner`: whether the runtime's root process, or a process below it (bounded walk), holds the connection from a loopback client address to the endpoint (`proc_pidinfo` and `proc_pidfdinfo`, as `lsof` does); the stderr tail removes credentials. | unchanged; the engine now depends on it for this lookup |
| `bytebite-code-provider-test-support`, `bytebite-code-codex/bin/scripted_codex` | Scripted peers report the server configuration they received and their own arguments and environment, and make a real HTTP MCP call with the header they were given (plain `std::net::TcpStream`, no new dependency). | unchanged |
| `apps/desktop/src-tauri/src/agent_endpoint.rs` | Binding the listener at startup, giving the engine its address, implementing `AgentCallHandler` over `Engine::agent_call`, and closing it when Quit begins. | everything |

`pnpm check:rust-boundaries` gains the rule that `bytebite-code-agent-endpoint`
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
   - `bytebite-code-agent-endpoint::endpoint` over a real loopback socket: wrong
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
     connections keep their slots. After the Gemini 4 Neon High review of
     slice 2, one at the gate or younger than 250 ms keeps its slot too, and
     a client that finds no slot to free waits at most the header limit.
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
     Built on 2026-12-07. The signal needed no new parameter: hyper already
     drops a call's future when its client closes the connection, so the
     listener pins half-close off and the trait documents the drop as the
     cancel; `wait` subscribes, reads under the lock on a blocking thread,
     and otherwise waits on the async runtime holding only its subscription
     and a timer. Messages page through a new partial index of a Session's
     own completed user and assistant Items, created on every store open as
     `paging_items_own` is. Checks: `bytebite-code-agent-endpoint::endpoint`
     (`a_client_that_goes_away_drops_its_call`, failing with half-close on;
     each error code an `isError` result; unfit arguments refused before the
     handler) and `agent_calls_tests` in the engine library (paging within
     16 KiB, failing without the byte bound; settlement; deadline with the
     Turn still working; an idle Session at once; own Session, unknown Turn
     and Session refused; the lag case, failing when a lag is ignored; a
     dropped wait releasing its subscription).
   - 3b, `stop_session`: the user's Stop, `no_active_turn`,
     `already_settled`, the permission ceiling, and the Turn fence when the
     caller's Turn settles between entry and commit.
     Built on 2026-12-07. The fence, the ceiling and the user's `Interrupt`
     command run in one hold of the engine lock (the command's own locked
     step, given the lock already held), so nothing can change between them;
     the only window is between the gate and the answer. Checks in
     `agent_calls_tests`: the Stop ends the target's Turn as interrupted, then
     `already_settled`, `no_active_turn`, unknown Turn and Session; a narrower
     caller refused and a wider one allowed (failing without the ceiling); a
     call accepted at the gate and answered after the caller's Turn settled
     is `caller_not_active` with the target still working (failing without
     the fence).
   - 3c, `start_session`: its own admission inherits and steps down settings,
     keeps Plan, refuses escalation and unknown models with typed errors, is
     not refused by a changing draft and leaves the selection alone; Session,
     Turn and creator commit together; `request_id` returns the first receipt
     with `replayed`, also after an engine restart, and refuses changed input.
     Built on 2026-12-07 in `agent_session_start`, with `AdmissionPath::AgentStart`
     (refused like a first message, never fenced by the draft). The entry and
     the commit are two holds of the lock on one blocking thread; between
     them the adapter's configuration folder read and the version check run
     with no lock, and the commit requires the very Turn captured at entry
     to be working. The store moved to schema 15 in its own commit:
     `agent_requests` (calling Session, `request_id`, input digest, first
     receipt), written in the same transaction as the Session, and
     `SessionSummary.created_by_session_id`, generated into TypeScript.
     Checks in `agent_calls_tests`: inherited settings, creator, untouched
     selection and draft, the started Session working on after its creator's
     Stop; escalation, unknown level, model, effort and provider refused with
     nothing created (failing without the ceiling); a narrower level, an
     explicit model and title; step-down on an instance without the caller's
     level; Plan inherited and refused where the target has none; a draft
     change during the check not refusing (failing without the
     `AgentStart` exclusion) and a caller settling during the check
     committing nothing (failing without the fence); `request_id` replayed,
     conflicting, and replayed after a restart (failing when receipts do not
     survive one). `history_store`'s
     `schema_14_stores_gain_agent_request_receipts_and_keep_their_history`
     fails without the step. The scripted Claude Code (in Plan) and
     Antigravity peers now ask for all five tools; their `agent_endpoint`
     suites fail when a name is missing from `AGENT_TOOLS`.
   Endpoint tests map each error code to an `isError` result.
4. **Quit and restart.** Engine and host tests: Quit revokes every credential,
   drops open calls and closes the listener; a relaunch issues new tokens on a
   new port and the old ones fail.
   Done on 2026-12-07, tests only: no defect was found, so no code changed.
   Already covered: Quit revoking every credential and issuing no more
   (`agent_credentials_tests::quit_revokes_every_credential_and_issues_no_more`),
   the listener closing and dropping its calls
   (`bytebite-code-agent-endpoint::endpoint`
   `close_drops_calls_in_flight_and_refuses_new_connections`, which now also
   waits for the held call's future to be dropped and fails when the
   listener detaches its connections instead of shutting them down), and
   receipts replaying after a restart. The host calls `close` before the
   engine's `shutdown_within` (`main.rs`, read; no host test, since the
   window-event path needs a running app). New in `agent_calls_tests`:
   `a_wait_in_flight_when_quit_begins_ends_at_once_and_holds_nothing` (the
   engine ends the wait itself even if the listener did not drop it: the
   shutdown settles the target's Turn and the re-read refuses; it fails when
   the wait ignores settlement events), `a_start_session_racing_quit_commits_nothing`
   (Quit during the version check leaves no Session and no receipt; it
   fails, committing a Session, without the commit's fence), and
   `a_request_id_returns_the_first_receipt_also_after_a_restart` extended:
   the started Session is held working across Quit and comes back whole
   (creator, an interrupted Turn, its receipt), and the relaunched engine,
   on a second listener, refuses the old credential and gives the resumed
   caller a new one on the new address. That last part holds by
   construction (credentials and the address live only in memory), so there
   is no code to remove to see it fail.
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
   Done on 2026-12-09, docs only, each line checked against the source.
   The [architecture](../architecture.md) engine map gains the delegation
   and message modules (`agent_session_start`, `agent_messages`,
   `agent_delegate`, `agent_tasks`, `agent_task_requests`,
   `agent_task_wait`, `agent_pending`, `agent_introduction`,
   `delegated_tasks`, `delegated_children`, `child_request_notices`,
   `delivery_push`, `subagents`); the gate, the descendant walk and the
   eleven tools are named; the engine's `bytebite-code-runtime` edge also serves
   the resource readout, and the host registers OpenCode too. The four
   provider specs already carried the endpoint (none still said
   `mcpServers: []`); each gains its waiting-call length, and Antigravity
   the introduction sent on `session/new`. The glossary gains Agent
   endpoint; Agent message is no longer Proposed. The
   [spec](../specs/session-delegation.md) was already `agreed`.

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

- **Slice 3** (2026-12-07) is on `main` in four commits (3a reads, 3b stop,
  the schema 15 store step, 3c start), reviewed once and fixed as below
  (second review). Per-request costs
  it adds: `read_session` reads at most `limit + 1` (51) message rows
  through a partial index plus at most two Turn rows, each text's first
  part only (64 KiB at most), under the lock; `wait` costs one lock hold
  per read, a read only when its Turn settles, its Session is deleted or it
  lags (each O(1) in memory plus at most two indexed rows), and, for every
  engine event of the whole app while it waits (each streamed fragment
  included), one clone of that event into its subscription and an enum
  match to discard it: W waiters cost W clones per event, as the engine has
  one broadcast and no settlement-only signal; `stop_session` is the user's
  Stop plus a catalog lookup;
  `start_session` hashes its input (up to the 1 MiB body) before the lock,
  holds a blocking thread through the version check like a first message,
  and reads one receipt row by primary key at entry and commit. How many
  Sessions an agent starts is bounded only by what admission already
  enforces for the user (one blocking thread per start while its check
  runs, the endpoint's 32 connections, each serving one request at a
  time, and the provider's own process caps); there is no per-agent limit.
- **State:** slice 1 is on `main` (since `3e2363f3`): the endpoint crate,
  `agent_credentials`, `agent_calls`, the attachment hook in
  `provider_runtime`, Quit revocation in `lib.rs`, the host's
  `agent_endpoint.rs`. Slice 2 is on `main` (2026-12-07): the origin check
  and the Codex, Claude Code and Antigravity injection, reviewed by Gemini 4
  Neon High and fixed as below.
- **Last review:** Gemini 4 Neon High, read-only, of the range after
  `5b7c0fe5` to `1f05fdf2` (2026-12-07; it ran nothing). Each finding was
  checked against the code before acting. Fixed, each with a test seen to
  fail without its change:
  1. The origin lookup ran twice per request on tokio workers. The handler
     trait's gate is now async and returns what it accepted; the engine runs
     the lookup once on a blocking thread and the answer only checks that
     the credential is still live
     (`a_credential_revoked_after_the_gate_accepted_it_is_refused_by_the_answer`).
     One query sizes the descriptor list and sockets are read newest first.
  2. Stop and Quit now interrupt Claude's `mcp_set_servers` handover as they
     interrupt `initialize`
     (`stop_does_not_wait_for_claude_to_answer_the_agent_tools`).
  3. A provider behind a wrapper that does not `exec` it was refused
     silently. By the lead's decision a process below the runtime's root is
     admitted, in a bounded walk (four levels, 64 processes) with the unique
     ID and parent checks on every process trusted
     (`a_connection_held_below_the_root_process_is_the_roots`). The
     refusal is still not logged: see open findings.
  4. A refused server entry failed the Turn on Codex and Antigravity. The
     adapter now withdraws the credential and opens the conversation once
     more without the entry; a timeout or broken connection still fails
     (`a_refused_server_entry_costs_the_tools_not_the_turn`, both adapters).
  5. A credential streamed across deltas reached the assembled Item. The
     engine now scrubs each delta with the last 46 bytes of its live Item
     (`a_credential_split_across_deltas_never_reaches_a_live_item_or_history`,
     one engine test for assistant text, reasoning, output and unreferenced
     text).
  6. Eviction could cut an agent's connection during its first acceptance,
     and a client found with every slot admitted was held with no limit
     (GEN-309). A connection at the gate or younger than 250 ms is never
     evicted, and a waiting client is closed after the header limit (three
     tests in `bytebite-code-agent-endpoint::endpoint`).
  7. Claude Plan allowed an endpoint tool for a background child before the
     Turn's `init` verified it; the allow now needs a verified Turn
     (`plan_allows_the_apps_tool_for_a_child_only_after_the_turn_is_verified`).
  8. An unapplied ACP setting now names the latest value the agent reported
     (GEN-302, `an_unapplied_change_names_the_latest_value_the_agent_reported`).

  Declined: `memchr` for the credential scan (not a direct dependency of any
  crate here, and adding one is out of scope; the scan is linear and borrows
  when nothing matches); skipping the second scan in Codex's trace output
  (an opt-in diagnostics sink that should not depend on every caller having
  scrubbed); and moving `Job::drop`'s fallback cleanup off the async worker
  for an aborted slash-menu read, which is not contained: every uncleaned
  `Job` dropped in async code (cancelled attachments, adapter error paths,
  panics) would clean up later on a blocking thread instead of before the
  drop returns. That audit of those paths and the Quit flow is recorded in
  the [OpenCode plan](opencode-adapter.md#implementation-review)
  (2026-12-09): no defect, the cleanup stays where it is. Left as decided by the lead: `subagent_working`
  blocking archive (the comment in `session_archive.rs` claims no more than
  the behavior), `WORKTREE_STOP_WAIT` against the host's Quit limit, and the
  approval breadth and server name collision, now stated in the spec.
- **Measured** with the live runs below, against the real provider process
  holding the connection, seven lookups each: Codex 0.172.0 (60 to 74
  descriptors, 5 to 8 internet sockets) 7 to 12 µs median; Claude Code
  2.1.330 (32 to 36, 13) 11 to 16 µs; Antigravity 1.5.25 (90 to 98, 13)
  4 to 6 µs; the slowest single lookup 31 µs. The gate end to end, with its blocking
  hop, took 52 to 290 µs. The reviewer's estimate was 0.5 to 5 ms; a test
  process measured 0.1 to 0.35 ms on its first, cold lookup.
- **Live, after these fixes** (2026-12-07, one Turn each, staged binaries
  outside `~/Documents`): Codex on GPT-6 Luna at medium in Read only and
  Antigravity on Gemini 4 Hydrogen at medium in Manual called
  `capabilities` as their own Session with no Request. Claude Code on Claude
  Haiku 5.5 at medium in Plan reached the endpoint (every protocol request
  accepted at the gate) but the Turn failed with "OAuth session expired and
  could not be refreshed"; not retried, since signing in again is the
  owner's.
- **Second review:** Gemini 4 Neon High, read-only, of the range after
  `1f05fdf2` to `66bb422d` (2026-12-07; it ran nothing). Each finding was
  checked against the code before acting; all were real. Fixed, each with
  a test seen to fail with its change reverted:
  1. `start_session` committed `effort: None` when the target's model did
     not offer the inherited effort, which Claude Code and Antigravity fail
     at once. The effort now resolves as the user's own selection does (an
     inherited one steps to the model's default; a model with no usable
     effort is refused), and with the caller's own model missing from the
     catalog only the caller's own effort is accepted, also when named
     (`start_session_never_commits_an_effort_its_target_cannot_run`; the
     scripted second instance now offers other efforts and, like the real
     providers, refuses a Turn without one).
  2. Completed Items brought a streamed credential back: Antigravity's
     finished reply and reasoning and Codex's accumulated output and
     reasoning arrive whole in `ItemUpdated`, and `TextCompleted` too. The
     engine now scrubs every whole text and output it ingests, once, for
     every provider, rather than each adapter
     (`a_credential_split_across_deltas_never_reaches_a_live_item_or_history`
     now completes each Item with the raw text and ends the Turn as
     completed). `append` reads only the window and the delta's first 47
     bytes, copied to a 96-byte stack buffer, instead of copying and
     rescanning the whole delta under the lock; a credential whole inside
     one delta stays the adapter's per-frame removal, as before.
  3. The listener's connection list grew by one entry per connection for
     the life of the app (GEN-309): it was pruned only when every slot was
     taken. It is now pruned as each client arrives, so it holds at most
     the open connections and the new one
     (`finished_connections_leave_the_list_as_new_clients_arrive`, which
     reads the new `AgentEndpoint::tracked_connections`).
  4. `wait` read the store on every change to a working Turn. It now reads
     only when its Turn settles, its Session is deleted or it lags
     (`a_wait_reads_again_only_when_its_turn_settles`). The broadcast cost
     per waiter stays, as recorded above: no cheaper signal exists.
  5. A caller in Plan counted at its runtime mode, so a Claude Code or
     Antigravity Turn planning read-only could stop a Full access Session or
     start a Codex one at `danger-full-access`. By the lead's decision a
     caller in Plan has the narrowest level for both tools on every
     provider, written into the spec with what Plan permits per provider
     (`a_caller_in_plan_has_the_narrowest_ceiling_whatever_its_runtime_mode`).
  6. An explicit title scheduled title generation and cancelled it after;
     it is now never scheduled (`an_explicit_title_starts_no_title_generation`,
     which configures a title model for the scripted peer).
  7. A withdrawn credential still passed the answer's liveness check, and
     Claude treated a refused `mcp_set_servers` as accepted without
     withdrawing. Both are fixed
     (`a_credential_withdrawn_after_the_gate_accepted_it_is_refused_by_the_answer`;
     Claude's `a_refused_handover_works_on_and_its_credential_is_refused`,
     with a scripted refusal).
  8. `capabilities` reported the Session's next selection and modes; it now
     reports the calling Turn's, which the mutations enforce
     (`capabilities_reports_the_calling_turns_settings`).
  9. The descendant walk listed children past its budget (a 20-by-10 tree
     listed 220 processes to inspect 64). A listed process now counts
     against the 64 and a listing asks for no more than the room left, so a
     refusal costs at most 64 descriptor reads, 63 child listings (each a
     kernel scan of the process table) and 63 identity reads; the PID-reuse
     checks are unchanged (`a_wide_tree_is_listed_no_further_than_the_budget`).

  Adjusted: the review's remedy for a start during a background recheck
  (`check.checking`) was to admit it on the last passed check. Declined: a
  recheck clears the catalog it replaces (`begin_instance_check`), the last
  successful catalog is display-only, and the user's own first message
  cannot be sent while the draft's check runs, so the start still refuses,
  now saying the provider is being checked. Per-adapter scrubbing of
  accumulated text was also declined in favour of the single engine pass.
  What the cheaper `append` gives up: a credential whole inside one delta
  past its first 47 bytes, which only an adapter that skipped its per-frame
  removal or joined frames could send, reaches the live Item and, for an
  Item its adapter never completes, history at the Turn's end; the old scan
  caught it except in an Item's first delta. Every adapter removes it per
  frame, and none joins frames that could hold one (Codex joins only
  leading whitespace to reasoning); the lead chose this trade for this pass.
- **Resolved (2026-12-09):** a live credential refused for its origin was
  not logged, because the only endpoint kind in the local error log
  describes a bind failure that relaunching fixes. The gate now records a
  new kind, `host.agent_credential`, once per credential, shown through the
  log's existing text view
  (`a_credential_is_refused_on_a_connection_its_runtime_does_not_hold`).
- **Resolved (2026-12-09):** seen while testing item 7, a background child's
  request that opens before the next Turn's `init` became a Request that
  expired when that Turn ended, and the scripted Claude received no denial.
  The adapter behaves as specified: it holds the request as the child's,
  and the Turn's end denies it to Claude ("The parent Turn ended before this
  request was answered") while the engine expires the Request, so neither the
  user nor Claude is left waiting. The denial was lost because the scripted
  Claude's `subagents` scenario had no answer for the engine's read of the
  finished child's final output (`get_task_output` for `task-b`) and exited,
  so the denial met a closed pipe and the test passed on an empty journal.
  The scripted peer now answers that read, and
  `plan_allows_the_apps_tool_for_a_child_only_after_the_turn_is_verified`
  waits for the denial and checks the Request expired.

## Evidence by scope

The December 7 call above and the December 9
[delivery record](../archive/m2-delivery-2026-12-09.md) together cover one
live call per provider for [GEN-300](https://linear.app/gencberke/issue/GEN-300).
Antigravity was quota-limited on December 9. The December 23 scripted
Windows checks covered process ownership, two Sessions on one Codex process,
credential withdrawal and replacement after OpenCode Stop, and request
deduplication across restart. Slice 6 is documented above. These checks
do not establish the complete slice 5 start, wait and read sequence and
credential scans for every live provider on one build.
