# Codex

Status: agreed

## Purpose

Run a Session through the local Codex app-server and correlate each command, approval and terminal outcome with the intended thread and Turn.

See the [provider version policy](provider-checks.md#version-compatibility) and [testing](../testing.md) for the recorded baseline.

Codex uses the installed CLI and existing sign-in. Setup detects missing CLI, sign-in or incompatible protocol and reports actionable errors; it neither installs the CLI nor copies credentials or launches a login flow. Passive checks do not create a conversation or launch hooks/MCP work. Because `codex app-server` serves its first `model/list` from disk while refreshing `models_cache.json` online in the background, passive inspection waits briefly (up to 3 s) when the on-disk cache belongs to an older CLI version or has aged past 5 minutes and queries `model/list` again once the refreshed cache lands, so newly released models appear right after an update; an empty home without auth or cache, or a fresh cache matching the CLI version, waits 0 ms. Models with empty reasoning-effort lists are skipped rather than failing the catalog, and an omitted default reasoning effort falls back cleanly (`medium` when present, otherwise the first listed effort). Setup can be retried. Workspace selection accepts ordinary non-Git folders; the live model catalog and supported effort options determine the effective selection recorded on each Turn, without sending a fixture name or a wire value of `default`. Provider file changes are not checkpoint-derived diffs.

A first send requests a durable provider conversation on the instance's app-server and stores its reference when the provider confirms it. Without confirmation the Session remains readable but cannot continue. A later send uses the ready attachment when available. Otherwise it resumes that reference on an attachment to a compatible runtime, with workspace, model and policy verified. The reference stays the same. Resume asks for no earlier Turns (`excludeTurns: true`, as T3 Code `bbdc7dc` does), since a long conversation's full Turns can exceed one protocol frame. One `thread/turns/list` page of a single latest Turn (`limit: 1`, `itemsView: notLoaded`) names the predecessor whose usage totals are the new Turn's baseline. The optional read waits at most 200 ms for a response. If it fails or times out, the Turn still starts and its usage stays partial. On a reused attachment, the preceding Turn’s last valid cumulative counters provide the next baseline. See [continuation](session-continuation.md) for recovery and sends. Before accepting a first or follow-up message, a release marked broken is refused without creating a Session, Turn or message Item, preserving the draft (D-54). The version probe happens outside the engine lock and receipt/setup state is revalidated before acceptance.

## Runtime mode

On Windows, the standalone app-server starts without the parent desktop session’s `CODEX_WINDOWS_REGISTERED_CORE` marker. Its sandbox cannot rely on the parent’s private provisioning service. This leaves the selected workspace and approval policy in force.

D-23 established `workspace-write` / `on-request` as the default. The owner
extended the selectable modes on 2026-11-16 (GEN-19): **Read only** maps to
`read-only` / `on-request`, **Accept edits** to `workspace-write` / `on-request`,
and **Full access** to `danger-full-access` / `never`. The approvals reviewer is
explicitly `user`. The shared server starts with the default policy. Each
thread start or resume verifies its own workspace, sandbox and approval
policy. Send the selected sandbox and approval policy with every Turn,
including a later Turn on the same attachment. Do not edit the user's global configuration or replace managed
policy. If the requested mode cannot be enforced, show the conflict and do not
silently broaden access or run in another mode.

In Accept edits, normal allowed workspace writes run without an additional ByteBite Code approval.
Codex enforces its own protected paths and writable-root rules; this is not a
promise that every path beneath the workspace is writable. Read only and Accept edits keep command-network access restricted; escalation
uses the native approval policy. Full access explicitly removes those sandbox
restrictions and disables permission approval prompts. This is distinct from Codex's connection to its model service.
Prompts and paths in messages are not permission grants.

On an approval, display the actual command/path or network target, reason and
requested scope. Command approvals use “Run this command?” and list the working
directory, additional permissions, and network host and protocol when
supplied. Details explain each decision, including any proposed rule. Preserve
native decisions and parameter payloads, including the
scope of an offered session grant or rule amendment. Show their consequences in
the option labels/details. Never promote a one-time answer into a broader grant,
invent an allow rule or automatically select the first affirmative option.
Provider-supplied option ids/order survive normalization; where the wire supplies
a decision variant rather than an option id, the adapter retains an exact mapping
from the displayed option reference to its valid native response. Labels are not
protocol values. A permission grant cannot exceed the requested permission set.
A permission request asks "Allow more access?" and names each requested target;
one the list cannot name is shown as Codex sent it. Its only grant is “Allow for
this turn”, sent with Codex's `turn` scope, so nothing outlives the Turn.
A file change asks "Allow edit?". Refusing is **Decline** on every card.
A native session grant submitted for “Allow for this turn” retires the
attachment for prompting at settlement. Once its existing background tasks
finish, Codex confirms the thread is unloaded before the next Turn resumes it.
Other threads on the same server stay attached.

Planning is a separate native collaboration setting. Every Turn explicitly sends
`plan` or `default`, including when resuming, with the selected model and effort.
Plan does not narrow the chosen sandbox; Read only is the permission choice for
restricting writes. Codex must confirm the effective mode, model, effort,
workspace, sandbox, approval policy and reviewer before the prompt is written.
A matching `thread/resume` response on attachment can establish that
confirmation. Otherwise ByteBite Code sends `thread/settings/update` and verifies
the corresponding `thread/settings/updated` notification.
Codex can omit the notification for unchanged settings. When a follow-up sends
the same settings as the preceding confirmed Turn on the same live attachment,
the adapter reads the running conversation with a metadata-only `thread/resume`
before sending the prompt. The current snapshot must fully match, including the
previously confirmed effective sandbox. If settings
drifted while idle, the read failed, or the request changed any setting, the
Turn needs a fresh matching notification. Earlier queued frames and notifications
from other conversations cannot confirm the Turn. A conflicting update for
the active conversation fails the Turn even if the read matched. Native proposed
Plan deltas become Plan Items and completed native text replaces streamed text.
Plans remain visible when completed work folds and are paged separately in saved history. The task
progress list (`turn/plan/updated`) is a separate [Turn progress](turn-progress.md) snapshot.

Selections configure the next accepted message. Active Turns and existing queue
entries retain their captured modes. Draft commands bind to the provider instance
and current draft revision so a delayed Full access selection cannot affect a
different draft. Exiting Plan and asking to implement is a later Turn on the same
conversation. The [mode journey](../journeys.md#gen-15-and-gen-19-provider-work-modes)
records the assembled and installed-provider evidence.

## Protocol and lifecycle

App ids identify Sessions, Turns, Items and Requests. The adapter correlates
native ids within each attachment of a [shared runtime](provider-runtime-lifetime.md#slice-7-shared-codex-process).
Assistant messages, reasoning, commands, tools, output and file changes keep
stable Item identities. An individual operation may remain unconfirmed even
when the Turn settles. Normal tool failure does not necessarily fail the Turn.
A terminal frame settles the Turn. Renderer reload retains live state without
replaying a response.

Pending approval is observable engine state. It makes the UI show attention and
the approval card while keeping Stop available; it does not settle the Turn.
The composer follows the Session continuation state.

### The app's agent endpoint

When an attachment opens, `thread/start`, or the cold `thread/resume` that
opens it, carries the app's [agent endpoint](session-delegation.md#agent-endpoint)
in its per-thread `config` under the one key `mcp_servers.bytebite-code`: `url`,
`http_headers.Authorization` with the attachment's own credential,
`default_tools_approval_mode = "approve"`, so the app's tools run without a
Request in Read only, Accept edits and Full access (verified live on
2026-12-07), and `tool_timeout_sec = 300`, so a waiting call (`wait`,
`task_wait`, a waiting `delegate`), which the endpoint holds at most 280 s
for Codex, is not cut by Codex's own default. The user's own servers stay. A reused attachment sends nothing
new; the bare `thread/resume` that reads settings keeps the loaded thread's
server. The title thread gets none. The adapter names the app-server process
as the credential's origin before sending it, and removes anything shaped like
a credential from Codex's output, its trace and its stderr tail.

### MCP connector approvals

Codex's `mcpServer/elicitation/request` appears in the shared approval card
when it identifies the live thread and Turn and brings a form that an approval
can answer. The card names the app or connector from the request metadata or
prompt, with the MCP server name as fallback. It shows the provider's prompt
and the server, and Details shows which form values the available grants send.

**Allow once** sends `action: accept` with the provider's one-time form values
and applicable non-persistent defaults. **Allow for this session** appears
when the provider offers that scope in the form or metadata and a valid
response can include every required field. It requests session scope by sending
the session values and `_meta.persist: session`. Installed Codex 0.167.0 forwards
that metadata to the MCP server. The server decides how long to remember the
grant. M1 omits permanent approval ([D-44](../decisions.md#d-44-claude-code-integration-modes-and-sign-in)).
**Decline** and **Cancel** send `action: decline` and `action: cancel`,
respectively. The Turn can continue after either decision. The composer keeps
Stop available while the approval is pending.

The adapter sends `action: decline` for URL elicitations, forms requiring
input beyond the approval options, requests without the required names
and requests without a matching live Turn. The matched conversation records
the reason for unsupported input. A request with no matching Turn creates
no history entry. While Stop is pending, the adapter
declines new elicitations and waits for Codex to report the terminal state.
Pending approval cards are withdrawn on Stop or expire if Codex exits.
A malformed or reused RPC identity is refused without sending an answer.

Source: T3 Code `bbdc7dc`,
`apps/server/src/provider/CodexMcpElicitation.ts` and
`apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts`.

## Active steering

Codex can advertise live steering after confirming an in-progress Turn in
Default interaction. Plan does not expose the operation.
The adapter sends `turn/steer` with its native thread ID and expected active
Turn ID. A response must return the same Turn ID. The intake and outcome
rules are in [Session continuation](session-continuation.md#steer-an-active-turn).

Text the app composes for the working Turn (a delegated task's result,
D-79) does not steer: `turn/steer` interrupts the response Codex is
writing. It goes by `thread/inject_items` as a user-role item wrapped in
`<subagent_notification>`, the form of Codex's own subagent results, and
can be read before the next model request. An empty RPC response
can also mean history only. The rule for its receipt is in
[session delegation](session-delegation.md#result-delivery).

The app's server entry sets `tool_timeout_sec` to 300, and a waiting call
on the app's tools is held at most 280 s.
Source: pinned T3 Code `CodexAdapterV2.ts` and the
[Codex controls findings](../reference/codex-controls-findings.md).

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Setup incomplete | Select workspace / refresh availability | Validate the selection and surface install/auth/policy/compatibility errors without starting model work. |
| Ready, no Session | Submit first message | Accept once, allocate app ids, open an attachment on the compatible owned runtime, verify its settings and start one native Turn. |
| Active Turn | Provider Item/text/output update | Update the corresponding stable Item; preserve order and reconcile final content without duplicating streamed deltas. |
| Active Turn | Supported approval request | Create one pending Request; show its target, reason and choices; the gated operation must not run before a permitting native response. |
| Pending Request | User chooses a valid option | Accept a response command once, disable competing answers and send the mapped response to the matching live runtime. A command receipt is not proof of provider execution. |
| Response submitted | Provider resolves its response path | Resolve the Request and retain the chosen response in a receipt. Tool/Item outcome still determines whether the operation actually ran or succeeded. |
| Pending Request | User declines | Send the native denial; do not perform the denied operation. The provider may continue its Turn. Denial is not automatically a failed Turn. |
| Pending Request | User chooses a native cancel option | Send that option with its native semantics; keep the Turn active until terminal evidence. |
| Active Turn, including approval waiting | Stop | Stop accepting Request answers, show Stopping and request native interruption. Pending approvals become cancelled/unanswerable; do not send a granting response as cleanup. |
| Active/Stopping Turn | Provider terminal evidence | Flush accepted updates, settle once with the reported outcome, publish final usage and retire remaining live response paths. Completion racing Stop remains completion. A healthy attachment remains available under the [runtime lifetime rules](provider-runtime-lifetime.md#runtime-and-attachment). |
| Pending Request without a submitted answer | Provider clears its response path / runtime is lost | Make it unanswerable; show an expired receipt ("No longer answerable"), or cancelled when caused by explicit cancellation. Do not claim the user approved it. |
| Any response path | Duplicate response / wrong Request / answer after closure | Return the existing receipt for the same command; reject a new invalid or competing response without another native write. |
| Active Turn | Protocol/process/launch failure | Fail usefully, retain accepted text and reported work, expire live Requests, and clean up the affected attachment or lost process. Do not imply disk changes were reverted. |
| Any live engine state | Renderer reload | Restore the same Session/Turn/Items/Requests and response-in-flight state, then consume ordered updates. Do not relaunch the provider or resend an answer. |
| Any state | Explicit app quit | Reject new commands, stop and reap owned processes, then exit. Relaunch restores truthful saved history; disk changes remain. |

If a response may have been written but its resolution cannot be confirmed, make
that uncertainty visible and retire the dead response path. Do not retry it on a
new runtime or report execution success from the local click alone. Late native
events cannot reopen a settled Turn or make a closed Request answerable.

A unified-exec process ID can identify a foreground command. Even a command
that Codex is still awaiting can appear in its terminal roster. During a Turn,
track a new command as background only if it remains live when the same Turn
starts another model message or reasoning Item, or completes normally. An idle
roster can also discover a surviving command. Discovery retries with backoff until a
complete roster for the current membership arrives. A foreground command that exits
before that evidence stays an ordinary command Item.

The first explicit terminal event for a tracked background command that
completed or failed can enqueue a [provider-origin continuation](provider-runtime-lifetime.md#continuation).
The provider input gives the label, reported exit code and retained output.
The queue honors holds and any required attachment replacement. An absent
roster entry, a stopped task and loss or Quit create no follow-up.

### Command actions

Codex reports `commandActions` with each `commandExecution` (GEN-212). When every
action reads, every action lists files or every action searches, the command
Item carries a read, list or search action whose target is the file, folder or
query (relative to the command's folder). For mixed, empty or `unknown`
actions, the row names the first program or script run, skipping a leading
change of folder and recognized wrappers. A recognizable subcommand can
follow the program name. When the executable cannot be read from the line,
the row says "Ran command" after success, following T3 Code's shared tool
wording at the pinned revision. Opening the row shows the full shell line.

### File changes and reasoning

A file change names one file or counts several, with each file's name and
patch available in the details. The adapter classifies creation from the
provider's `add` change kind. An Item that mixes change kinds uses "Edited"
for its count and shows each operation on its individual file card.

Reasoning with no readable text produces no Item. The adapter waits until a
delta or snapshot has text, keeps its original whitespace, and uses the
provider's full readable summary or content on completion. An empty
completion retains any text already streamed. Existing history shows a
reasoning disclosure only when its body has readable text.

### MCP calls and web activity

Following the pinned T3 Code adapter in
`apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts`,
`mcpToolCall` records a tool row named `server.tool`. Opening it shows its
arguments, structured or textual result, and any provider error message.
The provider's item status determines whether the call is running, succeeded
or failed. Protocol metadata, app resources and embedded binary data are
excluded from the conversation details.

`webSearch` records a web row with the reported query or action. A search
can contain several queries, an open-page action reports its URL, and a
find-in-page action reports its pattern and URL. The row uses the first
reported pattern as its target. Its expanded output shows results when
the provider sends them. The start and completion notifications determine
running and succeeded. This item shape carries no failure status. A search
that never reports completion keeps an unconfirmed outcome when the Turn
settles.

Both use the existing bounded history output, including the UTF-8-safe
8 MiB tail and truncation marker. MCP arguments use the same tail bound and
identify any omitted bytes. Command, file and function output Items
keep their current projections. Other nonblocking activity, including
subagent, image and compaction Items, remains a notice. A compaction the app
asks for (`/compact`) is `thread/compact/start`, whose native Turn is adopted as
the compaction Turn; its `contextCompaction` Item settles the app's compaction
notice instead ([compaction](idle-compaction.md), GEN-73).

The adapter emits assistant and plan fragments directly and uses the provider's
full text when an Item completes. It retains ordered file paths for approval
subjects and the prior fields that sparse tool and command updates use.
Command output keeps a bounded UTF-8 tail, advancing its start as bytes are
discarded. A completion that needs the retained output materializes that tail
as one string.
The engine owns the emitted text and file patches.

## Commands, events and invariants

Commands cover setup selection/refresh, message submission, answering a
Request, Stop and the snapshot/subscription boundary. State-changing
commands carry command ids and app-owned target ids. Adapter events normalize
native messages into provider-neutral engine vocabulary. Screens map generated
contracts into view types; composites receive no provider protocol objects.

1. Duplicate first submission produces one Session/Turn/runtime, and one Request
   response can be forwarded at most once. Several pending Requests remain
   separately correlated; answering one must not resolve or grant another.
2. A terminal event, not start/interrupt/approval acknowledgement or an idle status,
   settles the Turn. Accepted final text and Items survive racing controls.
3. Pending approvals are never treated as consent. No additional ByteBite Code gate is
   inserted for ordinary allowed writes, and no implicit escalation is inserted
   to avoid a provider approval.
4. Reload preserves identity, order and answerability without missing/duplicate
   Items or stale buttons. The engine is the authority for pending/submitted state.
5. A missing live response path cannot be answered. A stale answer cannot execute
   an operation after Stop, terminal settlement or process loss.
6. Pipe writes, handshake/control waits and shutdown are bounded. Model reasoning,
   command execution or a human's pending approval must not inherit the fake
   provider's 30-second output-idle failure rule. Observe process loss separately;
   Stop remains usable during legitimate silence and while waiting on approval.
7. Explicit Quit and runtime cleanup own the provider process and the work it
   launched. Cleanup is confirmed before discarding the owned-runtime record.
   Identify processes by ownership to protect unrelated Codex processes.
8. Declining or stopping does not roll back already-performed allowed edits. UI
   claims about changed files and test assertions distinguish proposed from
   completed work and inspect actual disk effects where required.

## Acceptance

All native scenarios operate the real Tauri UI, generated contracts, engine and
production Codex adapter. Deterministic scenarios replace only the external
Codex executable with a scripted native-protocol child. They do not substitute
the generic fake adapter for the Codex adapter, mock IPC or inject engine state.
Reuse the skeleton's runner, cleanup and artifact conventions ([testing](../testing.md)).

| Id | Deterministic native scenario | Required observations |
| --- | --- | --- |
| C1 | Setup, first message and ordinary allowed write | Missing CLI/auth/unsupported protocol is actionable; valid setup starts once. Partial text/work is visible, normal write has no approval card, final text and file contents are correct. |
| C2 | Approval waits, renderer reload, then allow | No gated disk effect before response. Same pending Request and runtime survive reload; a visible choice unblocks the intended operation once and leaves a truthful receipt/result. |
| C3 | Deny approval | Correct denial reaches the external peer; forbidden effect remains absent, Request closes, provider can report its remaining outcome without a fabricated success. |
| C4 | Stop while approval is pending | Stop remains usable; Stopping is visible, answer controls become inactive, no grant is sent, terminal outcome and text/work are retained. |
| C5 | Runtime/protocol failure with pending work | Useful visible error, no active/answerable orphan Request, retained output and reaped processes. |
| C6 | Explicit quit during running work, then relaunch | Owned runtime and its work are gone; truthful interrupted saved history on relaunch, prior file effects remain accurately understood. |

Headless checks add only the ordering/correlation that ordinary UI cannot force:
competing/duplicate answers, numeric/string RPC ids and multiple pending Requests,
resolution racing Stop/terminal, and final output after closed input. Keep shared
lifecycle conformance for the existing fake and the Codex adapter; reuse scenarios
where possible and retain the skeleton regressions. No coverage quota or broad
component-unit suite is required.

Real-provider acceptance is a separate explicit, bounded command. Use the installed Codex and existing account in disposable
workspaces; do not run it automatically on every `pnpm check`.

| Id | Real Codex through the native app | Required observations |
| --- | --- | --- |
| L1 | Read a fixture and create/update a named ordinary workspace file | Real selected model/runtime, streamed work, correct content on disk, no extra approval for the ordinary write, truthful Completed state. |
| L2 | A genuine provider approval, allow | Visible native approval, gated effect absent before response and present after permission, correlated Request receipt and operation outcome. |
| L3 | A genuine provider approval, deny | Visible denial reaches Codex; the denied effect stays absent and Request closes without a hang or silent privilege expansion. |
| L4 | Stop during active provider work | Native interrupt and terminal behavior observed, accepted text/work retained, owned process cleanup verified. |

For L2/L3 choose a harmless test operation demonstrably outside ordinary granted
access or in a provider-protected path. A sibling directory under a generally
writable temporary root is not evidence that approval was required. Record the
effective sandbox and target; do not force approval by changing the user's global
settings. Prompt instructions alone do not prove permission enforcement. No exact
model prose assertion is needed: assert visible lifecycle and real side effects.

Missing authentication, quota/network failure, unavailable native automation or
failure to elicit a real approval leaves the affected L scenario unverified and
the slice open. Report the blocker; never replace that evidence with a scripted
result. Bound calls and retries, retain version/model/build identity, and separate
live results from deterministic results. Inspect approval/receipt/tool states in
native light/dark and full/reduced motion, including keyboard focus.


The shared reader sends events to the matching thread attachment. Notifications
from unowned threads are ignored. Their requests receive a protocol refusal
or an MCP decline. A native subagent's thread is routed to its child once
[provider subagents](provider-subagents.md) is built; until then it is ignored
like any unowned thread. An item or terminal from an
earlier Turn cannot change the active Turn. A delayed tracked background
task frame can update its own task. A blocking request for another Turn is
refused, and a malformed resolution of an owned Request expires that Turn's
response path without claiming delivery. Unsupported nonblocking activity
becomes a notice on the matching Turn. An unsupported blocking request on
the matching Turn fails it explicitly. See [Provider registry](provider-registry.md#requests-a-turn-does-not-own).
Command output retains its most recent 8 MiB and a dropped-byte marker. The
separate 8 MiB JSON frame guard fails an oversized frame. Long reasoning,
commands and human approval waits do not inherit a short output-idle timeout.

Background terminal notifications also update a Session-owned task, including
after the originating Turn settles. Its output tail and Stop have their own
bounds and scope. A Turn-scoped native grant retires the attachment for further
prompts while existing tasks drain. See [runtime lifetime](provider-runtime-lifetime.md#slice-5-engine-and-host).


## Draft question adapter boundary

The adapter supports the live, non-secret question subset in the
[question draft](question-requests-draft.md#provisional-codex-adapter-subset).
Codex threads started or resumed by ByteBite enable Default-mode structured
questions. Both Default's nonblocking flag and Plan's blocking flag use the
same correlated response path while the Turn is live. Work opts into the
experimental API; passive checks remain nonexperimental. PC-14 preserves
uncertainty when native closure has no answer-specific outcome. Plan is
supported through the provider catalog but has no control in the app (D-60).
Earlier Plan-mode evidence is in the [journey record](../journeys.md#r5-j05-blocking-question-subset).
Installed-app Default-mode results belong to [GEN-283](https://linear.app/gencberke/issue/GEN-283).
