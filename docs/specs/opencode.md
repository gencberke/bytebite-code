# OpenCode

Status: agreed

[Owner decisions](#owner-decisions) include D-76, which supersedes the initial mode choices. See [GEN-302](https://linear.app/gencberke/issue/GEN-302) and the [probe](https://linear.app/gencberke/issue/GEN-288).

Source: the installed `opencode` 2.4.2 and the live ACP probes recorded in
[OpenCode protocol findings](../reference/opencode-protocol-findings.md).
T3 Code drives OpenCode over the HTTP API of `opencode serve` (inventory row
P12); this spec uses a different interface, which the owner approved (D-74).

## Purpose

The OpenCode adapter lets a Session use the user's installed OpenCode CLI as
its provider. It gives the guarantees the [Codex](codex.md),
[Claude Code](claude-code.md) and [Antigravity](antigravity.md) adapters give:
durable Sessions, explicit follow-ups, restart and resume, approvals,
questions, Stop and owned processes. It uses the providers and credentials the
user already set up in OpenCode. It does not install OpenCode, sign in or edit
the user's OpenCode settings (D-10).

Provider instances, their settings UI and the registry are covered by
[provider registry](provider-registry.md) and
[passive provider checks](provider-checks.md). This spec covers what an
OpenCode instance does.

## Structure

The adapter is a second user of the provider-neutral ACP client built for
Antigravity. It adds only what is OpenCode's own: executable search, checks,
the launch environment, modes, question fields and item mapping. It depends on
neither the engine, Tauri nor UI types.

The client needs one addition: OpenCode withdraws an open request with a
`$/cancel_request` notification, which the client must accept without treating
it as a protocol error.

(Correction from the GEN-302 build plan, 2026-12-06, [plan](../plans/opencode-adapter.md).) Reading the client shows three additions, not one.
The client already decodes `$/cancel_request` as an ordinary notification; it
needs a reader for the withdrawn request id. `session/set_config_option` must
also accept the requested value from the `config_option_update` that follows
its reply, as the Interface section requires (today it accepts only the
reply). And the launch must carry an environment value: the client and the
runtime pass only a configuration directory today, not a string such as
`OPENCODE_CONFIG_CONTENT`. (Since D-76 OpenCode launches without one; the
client keeps the capability.) The Turn loop, Request bookkeeping and question form
mapping are in the Antigravity crate, not in the client, so the plan decides
whether they are shared or adapted.

(Settled by the slice 4 build, 2026-12-07.) What both adapters would
otherwise carry twice moved into the client crate unchanged: Request
bookkeeping and form mapping (each adapter names its agent and its own-words
suffix), tool call items with edit patches, streamed replies and prompt
blocks. Each adapter keeps its own Turn loop, approval policy and settings.

## Interface

The adapter runs the installed `opencode acp` as a child process in the
Session's workspace. Every launch:

1. sends `initialize` with protocol version 1, no file system or terminal
   client capabilities, the form elicitation capability, and the app's name
   and version as `clientInfo`;
2. verifies protocol version 1 and `loadSession: true` in the reply;
3. opens the conversation with `session/new {cwd, mcpServers}` for a
   first Turn, or `session/load {sessionId, cwd, mcpServers}` for a
   replacement runtime, where `mcpServers` holds the app's agent endpoint
   when the app has one and is empty otherwise (see
   [Agent endpoint](#agent-endpoint));
4. applies the Turn's model, then its effort, then its mode with
   `session/set_config_option`. The effort option exists only after the model
   is set. Each setting counts as applied when the reply or the following
   `config_option_update` reports the requested value; no prompt is written
   before that. (Correction from the GEN-302 build plan, 2026-12-06, [plan](../plans/opencode-adapter.md).) A Turn without an effort, for a model that
   offers one, applies `default`, so an effort restored by `session/load` never
   carries over unasked.

`opencode acp` runs its own private server as a child, and a Turn's commands
run below it (observed). The adapter never calls a command that starts
OpenCode's shared background service during a Turn.

## Capabilities

| Capability | Value | Basis |
| --- | --- | --- |
| Continuation (follow-up, resume after restart) | yes | `session/load` in a fresh process replayed history and kept settings (observed); a follow-up after it completed (live OL2, 2026-12-07) |
| Interrupt (Stop) | yes | `session/cancel` during a pending approval, a pending question and a running command (observed); with children open, the process is closed instead (D-76) |
| Approvals | answered by the adapter | `session/request_permission` with allow once and reject (observed); in Full access, the only mode, the adapter allows once (D-76) |
| Questions | yes | A form `elicitation/create` from the `question` tool, answered on its card (live OL5, 2026-12-07) |
| Steering a running Turn | yes, when the agent advertises it | The user's steer from the composer and the app's own input take the same route (D-83; the user's steer was off from 2026-12-08 until the owner asked for it on 2026-12-14). When the runtime does not advertise the extension, the adapter reports steering unavailable for this Turn. The composer offers Queue and hides Steer. The ACP extension `_session/steering {sessionId, prompt}`, when `initialize` advertises `_meta.steering.supported`: `injected` is the receipt, the running tool is not cancelled and the one prompt response still ends the Turn; a steer during the final answer makes the Turn take one more step (observed live on 2026-12-08, [findings](../reference/m2-subagent-flow-findings.md#what-an-outside-host-can-use)). A second `session/prompt` is refused and never used. Steering opens at the Turn's first update; a steer with Skills is refused. Scripted peer, and live through the adapter on 2026-12-08 ([findings](../reference/m2-subagent-flow-findings.md#sixth-round-a-parent-and-its-child-on-different-providers-verified-live)). |
| Rollback | no | Not offered over ACP |
| Fork | later | Advertised in `initialize`; not tried. Belongs to [Session fork](session-fork.md) |
| Subagents | yes (owner, 2026-12-06) | OpenCode delegates to child sessions, which run in the background. Their updates reach the client as described in [Subagents](#subagents) (observed with 2.4.5, live OL6, 2026-12-07). Shown as [provider subagents](provider-subagents.md) shows them for the other providers |
| Attachments | yes | `promptCapabilities.image` and `embeddedContext` (observed in `initialize`); mapping follows [message attachments](message-attachments.md) |
| Worktrees | yes, provider-neutral | `opencode acp` starts in the Session's worktree and opens its conversation there ([session worktrees](session-worktrees.md); scripted `engine_sessions` case, GEN-302 slice 8) |
| Notifications | yes, provider-neutral | Driven by Requests and Turn ends ([notifications](notifications.md)); a quota error notifies as a failure, since none is a usage limit |
| Plan usage limits | yes | The OpenCode Go allowance of the signed-in Console workspace, from `opencode --standalone api GET /api/experimental/usage/limits` (observed with 2.4.5, 2026-12-14; [usage limits](usage-limits.md#sources), GEN-318) |
| CLI updates | yes | Recognized native, Homebrew and global package installs follow [provider updates](provider-checks.md#provider-updates) |
| Resume after a usage limit | no | No quota error is classified as a limit, so Resume is not offered ([limit recovery](limit-recovery.md), decision 9) |
| Slash menu | yes (slice 6) | OpenCode's commands, `compact` and Skills, all as command rows ([slash menu](slash-menu.md)) |
| Activity, archive, window close and Quit | yes, provider-neutral | Nothing in them depends on the provider ([activity view](activity-view.md), [archive](session-archive.md), [window close](window-close-and-quit.md)) |
| The app's agent endpoint and delegation | yes (slice 7) | See [Agent endpoint](#agent-endpoint) |

If a prompt result arrives before its pending steer's receipt, the adapter
keeps the prompt's outcome and usage and waits only until the steer's original
five-second deadline. It refuses new guidance after the prompt has ended. A
late steer refusal releases a reserved queue entry in place. An uncertain
receipt, including a timeout or a report that the steer started a new
prompt, closes the runtime when the original prompt settles. The next Turn
opens a new runtime with the saved conversation. The original outcome and
usage stay in history.

## Runtime modes

OpenCode has no permission modes of its own. Whether it asks is decided by
permission rules in its configuration, and its default rules never ask
(observed: a file write ran without a request). The app offers one mode
(owner, 2026-12-07, D-76, replacing D-74's asking in Manual):

| App mode | OpenCode behavior |
| --- | --- |
| Full access (the only mode; its control opens a popover describing it, not a menu with nothing to choose) | Native mode `build`, launched without any rules of the app's: OpenCode's own policy and the user's own rules apply, and OpenCode itself enforces the user's denials. The adapter answers any approval that still arrives with `allow_once` itself. Questions still wait for the user. |

The app offers no Plan for OpenCode: its catalog does not support Plan, so
the engine refuses Plan for it as for any provider without it. The launch
sets no `OPENCODE_CONFIG_CONTENT` and reads none of the user's configuration;
one the user's own environment carries passes through unchanged. Every Turn
shares one launch, so the runtime reuse key is the same for every Turn of a
Session.

A Session or draft stored in a mode its provider no longer offers continues in
the provider's default modes, read again whenever the engine loads Sessions:
an OpenCode Session saved in Manual, Accept edits or Plan (before D-76) and its
queued messages continue in Full access with Plan off. The default
permission setting (GEN-222) leaves OpenCode in Full access, since it has no
mode at another level. An agent in a narrower Session that starts or
delegates to an OpenCode Session is refused as widening, as for any provider
whose narrowest mode is wider than the caller's
([session delegation](session-delegation.md)).

(Superseded by D-76, 2026-12-07.) Until then Manual, Accept edits and Plan
launched with ask rules in `OPENCODE_CONFIG_CONTENT` that repeated the user's
own rules, read from `opencode --standalone debug config`; the
[plan](../plans/opencode-adapter.md#owner-answers-and-decisions) and the
commit history keep that design.

The adapter never answers with the `allow_always` option and never shows it,
so no permission rule is saved. A request that offers no `allow_once` is
shown, with the options it offers; a child's request between Turns is
refused (see [Subagents](#subagents)).

## Subagents

Observed with 2.4.5 on 2026-12-07 unless marked read (GEN-302 slice 4b; the
[findings](../reference/opencode-protocol-findings.md#child-sessions-observed-245)
hold the runs). Built as below and as
[provider subagents](provider-subagents.md#per-provider) describes.

- A child is an OpenCode session whose parent is the conversation or one of
  its children. The adapter opts in with
  `clientCapabilities._meta["opencode/child-session-updates"]: true` at
  `initialize`, so every child reports through the extension notification
  `opencode/session/child_update` with `{rootSessionId, childSessionId,
  parentSessionId, depth, title, type, …}`:
  - `type: "status"` with `status` `created`, `running`, `completed`,
    `interrupted`, or `failed` with an `error` (`interrupted` and `failed`
    read from the bundle);
  - `type: "update"` with `update`, an ordinary session update of the child
    (message and thought chunks, tool calls), whose
    `_meta["opencode/child-session"]` names the child, whose tool call ids
    are prefixed `<childSessionId>:` and whose titles are prefixed with the
    child's title.
- The model delegates with the `subagent` tool, input `{agent, description,
  prompt}` (`model` and a follow-up's `sessionID` read from the bundle). The
  call completes at once, its `rawOutput.metadata.sessionID` naming the
  child; the child's `created` status comes while the call runs and its
  `title` is the call's `description`.
- **Children run in the background.** The prompt ends while its children
  still work, and Stop (`session/cancel`) ends the prompt but not a child,
  which goes on to its own end; the adapter therefore closes the process
  instead (below). After a child ends, OpenCode wakes the
  conversation on its own with the child's last reply; that run's reasoning
  and reply arrive as plain `session/update`s with no prompt and no end
  signal.
- A child's permission request and question form come through
  `session/request_permission` and `elicitation/create` on the conversation
  (the root `sessionId`), with the prefixed tool call id and, for a
  permission, the child's `_meta`.
- Without the opt-in (read from the bundle), only children started in the
  current prompt report, as plain `session/update`s of the conversation with
  the same `_meta` and prefixes, and no status.

What the adapter does:

- `created` (or a child's first report of any kind) records a running child
  under its reference, the child's session id, with its parent child when
  `parentSessionId` is not the conversation and its title. The `subagent`
  call is shown as that child, never as a tool row: its `agent` is the role,
  `prompt` the brief and `model` the model when given; the call's result
  names the child, and a child created while only one launch from its
  caller is unlinked takes that launch's facts at once. A follow-up names an
  existing child and changes no brief. A launch that fails without a child
  is shown as the failed call it is. A launch's update that shows nothing
  new leaves the conversation's reply open, so text before and after a
  delegation is one reply; a launch the Turn's end cut short is forgotten,
  so it never takes the next launch's child (GEN-302, outside review 4).
- `running` after an end is new work on the child (`reopen`); `completed`,
  `interrupted` (stopped) and `failed` (with the error's message as the
  reason) end it, closing its reply and settling a call it left open.
- A child's updates are its own work: its reply and reasoning stream as its
  Items and its tool calls are mapped as the conversation's are, titled
  without the child's prefix. A plain `session/update` that carries a child's
  `_meta` is never the conversation's reply or work; it is dropped.
- A request whose tool call names a child (its `_meta`, else its prefix) is
  that child's Request, answered on its own request id as any other.
- When a Turn ends while a child still works, the child is marked as
  background work; its reply so far closes and its running calls stay open,
  since OpenCode keeps it running. Each such child is also reported as a
  background task of kind `agent`, linked to its entry, so the runtime is
  held while it works: neither the 30-minute quiet limit nor the cap on
  quiet runtimes closes it ([provider runtime lifetime](provider-runtime-lifetime.md),
  D-76). A child first seen between Turns, such as one a background child
  starts, and a child that works again between Turns are background work
  from the start, each run carried by a task of its own (GEN-302, outside
  review 5). The runtime then reads between Turns and passes each child's
  reports to the engine, until the child reports its end or the runtime ends,
  also while a later Turn's settings are being applied (GEN-302, outside
  review 4); a child's end also ends its task. A child's request between
  Turns is refused, since no Turn can answer it (GEN-68); the refusal reaches
  OpenCode whole even when the engine interrupts the wait, as every line the
  client writes does (outside review 5). The runtime remembers the 256
  children that ended last, as the engine does, and forgets older ones; a
  forgotten child that works again is carried by a task named apart from
  every earlier one (outside review 6). A Turn that fails or closes its
  runtime carries no child: its process ends, and the Turn's settling ends
  each child still working unknown (outside review 6).
- **Stop closes the process when children are open** (owner, D-76). OpenCode's
  cancel cannot end a child, so a Stop while any child is open sends no
  `session/cancel`: every open child ends Stopped (its open calls
  interrupted), the Turn settles Interrupted and the runtime closes, which
  ends `opencode acp` and the children's work below it. The next Turn opens a
  new runtime that reopens the conversation with `session/load`. A Stop with
  no child open still cancels the prompt and keeps the runtime, unless a
  child is created before the cancelled prompt's result: that child outlives
  the cancel too, so it ends Stopped and the runtime closes (outside
  review 6). A Stop that
  arrives after a later Turn's settings were applied and before its prompt
  was written ends the open children the same way, writing no prompt
  (outside review 5). Stopping a child's background task between Turns does
  the same: every open child ends Stopped, their tasks end, and the runtime
  closes once they have; one process carries all of them, so one cannot be
  stopped alone. A task's Stop that arrives after every child has ended
  changes nothing and keeps the runtime (outside review 6). Whichever Stop ends them, every task carrying a child ends
  Stopped, as the user stopped it, never Exited (outside review 5).
- The conversation's own reply after a child ends, arriving between Turns,
  is not shown (no prompt and no end signal carry it). It is in OpenCode's
  history of the conversation.
- The child's result is not reported apart from its own reply, which is its
  last message; the child's outcome is.

Of the points the build left open, the owner settled two on 2026-12-07
(D-76): Stop now ends children, and a background child holds its runtime.
Manual and its rules are gone, so the point about agents defined in Markdown
files no longer arises. Still as built: a child's request between Turns is
refused, and the conversation's own reply after a child ends is not shown
([plan](../plans/opencode-adapter.md#subagents-on-opencode)).

## Agent endpoint

(GEN-302 slice 7, 2026-12-07.) An OpenCode Session's agent calls the app's
tools as the other providers' do
([agent endpoint](session-delegation.md#agent-endpoint)):

- **Handover.** When a runtime opens its conversation, `session/new` or
  `session/load` carries one HTTP server, `{"type": "http", "name":
  "bytebite-code", "url", "headers": [{"name": "Authorization", "value":
  "Bearer <credential>"}]}`; a reused runtime never receives it again. The
  credential travels only over `opencode acp`'s input; nothing is set in its
  environment or arguments, and no file is written. OpenCode advertises HTTP
  servers (`mcpCapabilities.http`) and sends the header with every request.
- **Origin.** The credential is accepted from the `opencode acp` process and
  the processes below it, so OpenCode's own server and its child sessions'
  calls count as the Session's. Live, every connection was held by an
  `opencode` process and admitted.
- **Approvals.** OpenCode's own policy allows every tool, so the app's tools
  normally ask nothing. A request that still arrives, as a user's own ask
  rule would make it, is answered once with Allow once in Full access, the
  only mode, and creates no Request (D-76). A child's request between Turns
  is refused as every such request is.
- **Refusal.** When OpenCode refuses the request carrying the server, the
  credential is withdrawn and the conversation is opened once more without
  it; the Turn goes on without the tools, and a load is never replaced by a
  new conversation.
- **End.** The credential ends with the attachment, including a Stop that
  closes the process while children work (D-76): the closing process is
  refused at once, and the next Turn's `session/load` carries a new one.
- **Call length.** OpenCode held a 240-second call open (observed live), so
  the endpoint holds a waiting call (`wait`, `task_wait`, a waiting
  `delegate`) at most 240 s for an OpenCode Session.
- **Credential text** that OpenCode echoes in a reply, an error or its
  stderr is removed by the shared ACP client and stderr tail before it
  becomes an event or saved detail.
- **Delegation.** An OpenCode Session offers only Full access, so it can
  delegate, and it is a target only for a caller in Full access outside
  Plan; a narrower caller or one in Plan is refused as widening.

## Entities

- **Conversation reference:** the `sessionId` from `session/new`. It becomes the
  Session's provider conversation reference when the first prompt is accepted.
- **Request:** an approval or question with its own app id. The adapter keeps
  the native JSON-RPC request id exactly as received (OpenCode sends numbers),
  the tool call id and the offered options.
- **Question:** as in [Antigravity](antigravity.md#entities): one form is one
  question card, a field with choices is one question, shown in key order
  (`q0`, `q1`, …). OpenCode's own-words field is `<key>_custom`. The
  `question` tool call is not shown as work.
- **Turn model selection:** a `provider/model` value, an effort where the
  model offers one, and the mode.

## Checks

| Check | How |
| --- | --- |
| Install | Search `PATH` and `~/.opencode/bin` for `opencode`, or use the instance's configured path. |
| Version | `opencode --version` prints `opencode v2.4.2`; the version is the part after `v` (observed 2026-12-06; corrected from "the bare version"). 2.4.2 is the floor. |
| Models | `opencode --standalone models` lists the `provider/model` ids (D-74); whether it proves a sign-in is not known. It gives no effort values: a model offers effort only after a first Session has reported its values in an ACP session. Until then a model is chosen without an effort, and an effort named for it is refused. The listing has no display names and no default marker: each model is labelled with its id until a Session reports more, and the first listed model is the default (assumption, as for Antigravity). The listing is read up to 2 MiB, since a user with many providers lists thousands of models (other probes keep 64 KiB; GEN-302, outside review 3). Plain `opencode models` starts OpenCode's detached background service and leaves it running; with `--standalone` it lists the same ids and leaves no process (observed 2026-12-06; correction from the GEN-302 plan). |

Checks never start a Turn, write a transcript or start a login.

(Settled by the slice 5 build, 2026-12-07.) Each time a Session sets its
model, the adapter reports what OpenCode then lists for it: the model's
effort values in OpenCode's order, `default` included (`low`, `high`, `max`,
`default` for the free model, observed live), with `default` as the default,
and the display name of every model in the model option (for example
`OpenCode API / DeepSeek V4.1 Flash Free`, observed live with 2.4.5). A model
without an effort option reports none, which also forgets efforts learned
for it earlier. The engine saves the reports per provider instance in the
setting `bytebite-code.reportedModelOptions`, for listed models only, and
merges them into the instance's model list at once and on every check: a
model with no listed efforts takes the learned ones, and a model labelled
with its bare id takes the reported name. A check that no longer lists a
model forgets what was learned about it. Learned values survive a restart.
The effort control is absent for a model until then, with no notice
(plan, Design). When the Session first reports efforts, its own picker
shows the reported default if the next message has no explicit effort.
Displaying the default leaves the stored selection unchanged until the user
chooses an effort. A report that takes away the effort the open New Session
draft holds keeps the draft's model, at the model's default effort or with
none, rather than clearing its choice (GEN-302, outside review 4). A report
that changes nothing writes nothing.

## States and transitions

The states are those of [Antigravity](antigravity.md#states-and-transitions).
The differences:

| State | Trigger | Next state | Side effects |
| --- | --- | --- | --- |
| Waiting | User denies an approval | Running, then Ready | The response is written once. OpenCode then ends the prompt with stop reason `cancelled` although no Stop was asked. The Turn settles Interrupted with a notice that the denied step ended it |
| Running or Waiting | Stop with a child open | Ready | No `session/cancel`: every open child ends Stopped with its task, the Turn settles Interrupted and the runtime closes, ending `opencode acp` and the children's work (D-76). The next Turn loads the conversation in a new runtime |
| Ready, the next Turn's settings applied | Stop before its prompt with a child open | Ready (runtime closed) | No prompt is written; as for a Stop with a child open (outside review 5) |
| Running or Waiting | Stop with no child open | Stopping | `session/cancel` sent. OpenCode withdraws open requests itself with `$/cancel_request`; the adapter marks them cancelled and writes no answer to a withdrawn request |
| Stopping | The prompt ends while a child created after the cancel works | Ready (runtime closed) | The child ends Stopped with its task, as for a Stop with a child open (outside review 6) |
| Stopping | `session/request_permission` or `elicitation/create` already sent before the cancel arrived | Stopping | Not shown and not answered, since OpenCode withdraws it with `$/cancel_request` like any open request; one still open at the prompt result is answered cancelled there (GEN-302, outside review 3) |
| Stopping | `session/update` | Stopping | Read as while Running: OpenCode fails the calls the cancel ended ("Command interrupted by the user", observed), and a call failed after Stop shows interrupted, as T3 Code shows it |
| Waiting | `$/cancel_request` for a shown Request without a Stop | Running | The Request closes as withdrawn |
| Running or Stopping | The prompt ends while a child works | Ready | The child stays running as background work, held by its `agent` background task (D-76) |
| Ready | The user stops a child's background task | Ready (runtime closed) | Every open child ends Stopped and every task carrying one ends Stopped; the runtime then closes (D-76) |
| Ready | A background child starts a child of its own | Ready | The new child is background work carried by its own task at once (outside review 5) |

During `session/load`, OpenCode replays saved history as updates before it
replies. The adapter drops every update that arrives before the load reply.
Model and effort are applied again after a load even though OpenCode restores
them, so the acknowledged values are always the Turn's.

A Turn that ends leaves no tool call running (GEN-302, 2026-12-07). A call
OpenCode never ended is settled before the Turn: interrupted when the Turn
is, as T3 Code shows a stopped command, otherwise unconfirmed, since nothing
reported its result ([durable history](durable-history.md)); a denied call
stays declined. A shutdown leaves them to startup recovery.

## Events

| OpenCode update | Item |
| --- | --- |
| `agent_message_chunk` | Assistant text, streamed |
| `agent_thought_chunk` | Reasoning |
| `tool_call` / `tool_call_update` with kind `edit` | File change. The diff comes from the permission request's `diff` block or, when no request was made, from `rawInput {path, content}`; the completed update carries none |
| `tool_call` / `tool_call_update` with kind `execute` | Command, titled from `rawInput.command`, with its output from the update's content |
| `tool_call` named `question` | No item |
| `tool_call` named `subagent` | The child it starts (see [Subagents](#subagents)); a failed launch with no child is a tool row |
| `opencode/session/child_update` | The child's record and state, or one update of its own work |
| `session/update` with `_meta["opencode/child-session"]` | Dropped; never the conversation's reply |
| Other tool calls | Tool activity, titled from `title`. Expand to read captured input and output. The shared ACP adapter keeps up to 8,000 bytes of serialized input, including a notice counting any omitted bytes. |
| `usage_update {used, size, cost}` | Latest context usage. The cost is not shown |
| Prompt result `usage` | Turn usage (source `openCodePromptResult`), complete for a completed Turn and partial for a stopped one. OpenCode counts it for the Turn alone (`usage.turn`, summed over the Turn's steps). Its `inputTokens` leave out cached reads and cache writes and its `outputTokens` leave out thinking (read from the 2.4.5 bundle, where input is `nonCachedInputTokens` and output the visible output; the cache-read part confirmed live), so input is `inputTokens + cachedReadTokens + cachedWriteTokens` and output `outputTokens + thoughtTokens`, with reads, writes and thinking as their subsets (GEN-302, 2026-12-07) |
| `available_commands_update` | Slash commands for the [Slash menu](slash-menu.md). `session/new` sends one without a prompt, and `session/close` then `session/delete` remove the conversation from OpenCode's list (observed 2026-12-06), so the menu's read leaves nothing behind; a stopped read opens no conversation and has 1.2 s in all to learn and remove one it opened, inside Quit's 2 s wait for it (outside review 6). A runtime passes on each list its conversation reports: when it opens, during a Turn and between Turns, whenever OpenCode's commands or Skills change. The list holds OpenCode's commands, `compact` and the Skills it found, by name and without saying which are Skills, so every entry is a command, sent as `/name` text, which OpenCode runs (read from the 2.4.5 bundle; GEN-302 slice 6). `/compact` is not recognised as a [compaction](idle-compaction.md): nothing on ACP confirms one, so it runs as an ordinary Turn and OpenCode Sessions never compact automatically (GEN-73) |
| `config_option_update` | No item |

Tool text is bounded as for the other adapters.

## Invariants

1. No prompt is written before `initialize` was verified, the session was
   opened and every requested setting was acknowledged.
2. Every response to an agent request echoes that request's id unchanged and is
   written at most once. A withdrawn request gets no response.
3. Stop never answers a pending approval with allow.
4. The adapter never selects an `allow_always` option.
5. Updates replayed by `session/load` never become new history.
6. A missing conversation on `session/load` fails the Turn, keeps the user's
   text and creates no new conversation.
7. Checks create no conversation and start no login.
8. The adapter writes no OpenCode configuration file and leaves no process
   running that it did not start and own.
9. Saved history is readable without launching OpenCode.
10. A child's work never joins the conversation's reply or work, also when
    it arrives as the conversation's own update.

## Failure modes

| Failure | Required behavior |
| --- | --- |
| Executable missing or not runnable | The check names the path or folders searched. Sending is refused. |
| Not signed in | Not yet observed. Show the agent's own error; never start a login. The 2.4.2 source answers a prompt whose provider failed authentication with the ACP `authRequired` error "provider authentication required" (read 2026-12-06). With no provider set up, `models` still lists OpenCode's free models (P2), so the check cannot detect a missing sign-in. |
| Provider error during a Turn | Read from the 2.4.2 source: the prompt fails with JSON-RPC internal error `-32603`, the provider's message, and `data` holding `service`, `errorName` and, when known, the HTTP `status` and `retryAfterMs`. The Turn fails with that message. Whether a quota error arrives this way, and with which status, is not observed; until it is, no usage limit is detected (see the plan), and Resume after a usage limit is not offered for OpenCode Sessions, with no screen copy of its own (decision 9). |
| Older release | Dismissible warning; work proceeds under the protocol checks. |
| Malformed or oversized frame | Protocol error; the Turn fails; the process is cleaned up. |
| Process exits without a prompt result | The Turn fails ("ended without a result"); pending Requests expire. |
| Conversation missing on `session/load` | OpenCode answers `-32602` "Invalid params: session not found: <id>" with `data.sessionId` (observed 2026-12-06). The Turn fails as invariant 6 says. |
| App quits mid-Turn | On relaunch, the owned runtime is reaped before any send; the Turn is interrupted; the Session stays continuable through `session/load`. |

## Acceptance scenarios

On the pattern of [Antigravity](antigravity.md#acceptance-scenarios).

Scripted, through real owned processes against `bytebite-code-scripted-opencode`
(`pnpm test:engine --suite bytebite-code-opencode::process` and
`--suite bytebite-code-opencode::engine_sessions`):

- A first Turn launches `opencode acp` without `OPENCODE_CONFIG_CONTENT` and
  reads no configuration, opens a conversation, applies the model and mode
  `build` and writes no prompt before each setting is acknowledged; only Full
  access runs (Manual, Accept edits and Plan are refused before a launch), and
  every Turn shares one reuse key.
- A follow-up keeps its runtime; a restart loads the conversation without its
  replayed history and sets `default` over the effort it restored.
- A Session saved in Manual or Plan before D-76 reopens in Full access with
  Plan off, and its next Turn Completes in Full access
  (`a_session_saved_in_another_mode_continues_in_full_access`).
- Settings acknowledged only by the update after their reply are applied; a
  refused setting and an effort for a model without one write no prompt; a
  missing conversation fails without a new one.
- Every approval is answered with Allow once without asking, carries the
  request's diff to the completed item and echoes the number id.
- A question form is one card answered under `q0`/`q0_custom`, and the
  `question` tool is not work; a withdrawn request closes as cancelled
  without an answer; Stop during a question or a command sends
  `session/cancel`, and nothing answers the withdrawn request. The stopped
  command ends interrupted, also when OpenCode never reports its end.
- A process exiting without a result, a malformed frame and a provider
  failure fail the Turn; the failure carries no usage limit.
- Subagents (slice 4b, scenarios `subagent`, `subagent-background`,
  `subagent-stop`, `subagent-linger` and `subagent-failed`): `initialize`
  carries the opt-in; a `subagent` call is the child it starts with its role
  and brief, not a tool row; the child's thought, command, request (on its
  own request id) and reply are its own, and a child it starts is its child;
  an update that names the child as the conversation's own never joins the
  reply; a launch that fails is its failed call and a failed child keeps
  OpenCode's reason. Through the engine, the children and their work are
  history after a restart; a child still working when its Turn completes
  stays background work carried by an `agent` task linked to it, reports
  between Turns until it ends, also while the next Turn's effort is set
  (`subagent-settings`), and its request between Turns is refused.
- Stop and background children (D-76): Stop while a child works sends no
  `session/cancel`, ends the child Stopped and the Turn Interrupted, ends the
  `opencode acp` process, and the next Turn Completes after `session/load`;
  stopping a child's background task between Turns ends the task Stopped and
  the process, and the next Turn loads the conversation; a child still
  working holds its runtime while five other Sessions finish Turns under the
  cap on quiet runtimes, its process alive and its task running
  (`a_working_background_child_keeps_its_runtime_under_the_quiet_cap`).
- Outside review 5 (`subagent-grandchild`, `subagent-linger`): a child a
  background child starts between Turns gets its own running task; stopping
  the first child's task ends both children and both tasks Stopped, closes
  the process, and the next Turn loads the conversation
  (`a_grandchild_started_between_turns_is_carried_and_one_stop_ends_every_child`);
  stopping a later Turn while an earlier Turn's child works ends that child
  and its task Stopped and closes the process
  (`stopping_a_turn_ends_the_background_child_it_carries_as_stopped`). A Stop
  after a reused runtime applied the next Turn's settings and before its
  prompt reaches the runtime, which closes, and no prompt is written
  (`bytebite-code-engine`,
  `a_stop_after_the_settings_reaches_the_runtime_before_any_prompt`). A write
  dropped part way reaches the agent whole before the next frame
  (`bytebite-code-acp::dropped_write`). The runtime forgets all but the 256
  children that ended last, never a working one (`bytebite-code-opencode`,
  `only_the_latest_ended_children_are_remembered`).

- Slash menu (slice 6): the list is read from a conversation opened with no
  prompt and no setting, then closed and deleted, also when no list arrives
  in time or the read is stopped; every entry is a command, Skills included
  (`bytebite-code-opencode::process`). Through the engine, a draft's menu lists the
  commands before any Session, and a Session's runtime replaces them with
  the list it reports during and after a Turn
  (`the_slash_menu_lists_opencodes_commands_and_follows_its_changes`).

- Agent endpoint (slice 7, `bytebite-code-opencode::agent_endpoint`): the server
  arrives in `session/new` in the spec's shape with a `bbc_` credential, the
  conversation's call from `opencode acp` and a child's from a process below
  it are both answered as the Session, the ten requests for the app's tools
  are each answered once with Allow once and none is a Request, and no
  argument or environment value holds the credential; a follow-up reuses the
  runtime with no new server and a restart's `session/load` carries a new
  credential; an echoed credential is redacted in history and failure
  detail; a refused entry costs the tools, not the Turn, and its credential
  is refused; a Stop with a child working withdraws the credential before
  the process ends and the next Turn's load gets another. In the engine, an
  instance offering only Full access is refused as widening to an Accept
  edits or Plan caller and taken by a Full access caller
  (`a_target_offering_only_full_access_takes_only_a_full_access_caller`).

On the assembled app (`pnpm test:native --built --ui-parity --case opencode`,
2026-12-07), the same peer's `subagent-stop` scenario shows Full access as
the one mode with no choice and no Plan control, a Turn whose subagent
works, a Stop that closes `opencode acp` without `session/cancel` and ends
the child done, and a follow-up that loads the conversation in a new
process and completes.

A Session's model report reaches the engine, and the reported efforts are
offered for the next Turn without a recheck; learned efforts survive a
restart and are forgotten with their model (`bytebite-code-engine::provider_checks`).
The prompt result's usage is saved as the Turn's.

Live, on `opencode/deepseek-v4.1-flash-free` at `low` with OpenCode 2.4.5,
2026-12-07, through the engine (ignored tests in `engine_sessions`, run from
staged binaries; each conversation deleted afterwards with `session/delete`).
A first Session would teach the engine the free model's efforts at
`default`, which the owner's rule forbids, so each case starts from a store
holding the efforts OpenCode reported in GEN-288 under the engine's own
setting (slice 4 used a test-only provider wrapper instead):

| Case | What engine state showed |
| --- | --- |
| OL1 first message and follow-up | Two Turns Completed on one runtime, replies `one` and `two`, model resolved as asked |
| OL2 restart and resume | After a new engine, the same conversation reference, a third Turn Completed with reply `three`, no replayed items |
| OL3 one approval each way (retired by D-76; Manual is gone) | Allow once: file change Succeeded, file written, Turn Completed. Deny: file change Declined, notice "OpenCode ended this Turn because you denied a step.", Turn Interrupted, no file |
| OL4 Stop during a command (Full access) | Turn Interrupted; the `sleep 47` process present before Stop and gone after it |
| OL5 one question | One question card, answered Blue; Request Resolved; reply `Blue`; no `question` work item |
| OL6 one delegation, Stop while the child runs (Full access, 2026-12-07, before D-76) | Stop accepted while the child ran; the Turn Interrupted with partial usage; the child `Sleep probe` recorded with role `general` and its brief, kept running after the Stop as background work, then its reasoning, `sleep 20` Succeeded and reply `slept` arrived between Turns and it ended Completed. The conversation's own reply after the child ended was not shown. The child's and the conversation's sessions were deleted |

OL6 again after D-76 (2026-12-07, once, in a temp folder;
`live_stop_while_a_child_runs_ends_it_and_the_next_turn_resumes`): the free
model ended its prompt with `launched.` before the child ran `sleep 20`, so
the Stop arrived after the Turn had Completed and changed nothing. OpenCode
ends its prompt while a child works, so the case now stops the child where it
runs, between Turns.

OL6 as reworked (GEN-302, outside review 5, 2026-12-07, once from a staged
test binary in a temp folder;
`live_stopping_a_childs_task_ends_it_and_the_next_turn_resumes`): Turn 1
Completed with reply `launched` while the child `Sleep probe` (role
`general`, its brief kept) ran `sleep 127` as background work carried by a
running `agent` task. Stopping that task was accepted; the child ended
Stopped, its `sleep 127` Interrupted, the task Stopped, the runtime closed
and the `sleep 127` process was gone (one before, none after). The follow-up
`again` Completed on the same conversation reference in a new runtime. Both
OpenCode sessions were deleted. A Stop of the Turn while a child works is
still proven only by the scripted cases: the free model does not keep its
prompt open while its child runs.

Slice 7 live (2026-12-07, once, from a staged test binary in a temp folder;
`live_opencode_calls_capabilities_as_its_own_session_without_a_request`):
asked to call `capabilities` once, the Turn Completed with 0 Requests, the
endpoint answered the call as the Session, and every connection (five) was
held by an `opencode` process and admitted. The Turn's two tool items were
titled `execute`, which suggests OpenCode 2.4.5 reaches MCP tools through
its own code-mode tool (read from the bundle's `codemode` option, not
confirmed). The conversation was deleted afterwards.

OL4 then showed the stopped command's item as running: updates that arrived
between Stop and the prompt result were dropped, as for Antigravity. Fixed on
2026-12-07 (GEN-302): both adapters read those updates and settle every call
still open when the Turn ends.

Rerun of OL1/OL2 and OL4 after slice 5, the usage source and the Stop fix
(2026-12-07): the same results, plus each Turn's usage saved from OpenCode
(complete, input 8162, 8175 and 8188 with 1152, 8064 and 8064 cached reads;
the stopped Turn partial), OpenCode's own report replacing the stored seed
(efforts `low`, `high`, `max`, `default`, and 43 model labels), and the
stopped `sleep 47` saved interrupted and completed. Had `inputTokens`
already held the cached reads, the second Turn's input would be 111 against
8064 cached reads, so `inputTokens` leaves cached reads out, as read from
the bundle.

OL1 and OL2 again after the endpoint and command slices (2026-12-08, once,
from a staged test binary; the case now serves the app's endpoint): replies
`one`, `two` and, after a new engine loaded the same conversation, `three`,
all Completed. Each `opencode acp` process (one before the restart, a new one
after) connected to the endpoint with its entry and was admitted four times;
the log holds no credential. The conversation was deleted afterwards. An
earlier attempt the same night stopped at the relaunch because the test's own
endpoint handler still held the old engine; its conversation was not deleted.

Delegation live (GEN-69, 2026-12-08, `pnpm test:codex:live --built --case
DL1`): a Codex parent (GPT-6 Luna, medium, Full access) called `delegate` on
the first ask; the OpenCode child `Bird probe` on the free model at `low`
showed in the parent's chat, completed with `pelican`, was delivered once and
the parent replied `pelican`. The child's OpenCode conversation stays in
OpenCode's own list.

## Owner decisions

Settled by the owner on 2026-12-06 (D-74), each as recommended:

1. **Interface.** `opencode acp`, because the shared ACP client already speaks
   it and the work stays in a process tree the app owns. T3 Code uses the HTTP
   API of `opencode serve` instead; this departure from the T3 Code default
   (D-50) is approved.
2. **Asking in Manual.** (Superseded by decision 10, D-76, 2026-12-07.)
   OpenCode's own default never asks. The app passes ask
   rules for the launched process through `OPENCODE_CONFIG_CONTENT`, writing
   nothing to the user's settings (see [Runtime modes](#runtime-modes)). How
   those rules rank against the user's own rules is still to be observed when
   it is built. (Correction from the GEN-302 build plan, 2026-12-06, [plan](../plans/opencode-adapter.md).) OpenCode's permissions documentation says rules
   from every source are appended in precedence order and the last match wins.
   If the launch value ranks above the user's files, its `ask` rules override
   the user's `deny` rules, and Full access would then allow what the user
   denied. The plan's probe P1 settles the ranking without a prompt; if it
   confirms the risk, the plan asks the owner how to keep the user's denials.
   Observed 2026-12-06 (P1, temp configuration): the launch value ranks after
   the user's global and project files, so the risk is real. It also comes
   after the `plan` agent's own edit denial, so the same rules would make Plan
   ask before edits instead of refusing them. The owner's answer 7 below
   settles Full access; Plan repeats its own policy (see
   [Runtime modes](#runtime-modes)); decision 8 keeps the user's rules in
   Manual and Accept edits.
3. **Model list and effort.** The ids come from `opencode models`; effort is
   offered for a model only after a first Session has reported it. The
   provider check opens no throwaway session.

Answered by the owner on 2026-12-06, after the GEN-302 build plan (relayed by
the coordinator):

4. **Mark.** OpenCode is shown with OpenCode's own icon, drawn monochrome like
   the other provider marks.
5. **Live model.** Live acceptance cases may use
   `opencode/deepseek-v4.1-flash-free` at `low` effort.
6. **Subagents.** The plan's "subagents unavailable on OpenCode" was rejected:
   OpenCode delegates to child sessions, so subagents work on OpenCode as
   [provider subagents](provider-subagents.md) shows them for the other
   providers (see [Subagents](#subagents)).
7. **Full access.** (Its Manual part superseded by decision 10; Full access
   stands, as the only mode.) Full access is plain full access: it launches without the
   app's ask rules, and the owner accepts that it does not preserve the user's
   own deny rules. Manual still passes the ask rules. (As observed in P1, a
   launch without the app's rules leaves OpenCode itself enforcing the user's
   `deny` rules; what Full access gives up is the user's own `ask` rules, which
   the adapter answers with Allow once.)

Decided by the lead session on 2026-12-07 under the owner's standing
instruction for that run (the lead decides questions that follow from
existing rules and informs the owner):

8. **The user's rules.** (Superseded by decision 10: no rules are passed, so
   none of the user's are repeated.) In Manual and Accept edits the user's own OpenCode
   rules keep their order: the app repeats each global and project rule list
   in full after its ask rules, with an allow covering `edit` or `shell`
   asking instead, so Manual still asks (see [Runtime modes](#runtime-modes)).
   Plan shares that launch and also repeats the user's own `agents.plan`
   rules after its read-only policy, preceded by every global and project
   denial of theirs that covers `edit`, narrowed to `edit`, so a user's
   denial always holds in Plan (decided by the lead on 2026-12-07 after the
   fourth outside review, which showed the policy's allow of Plan's folder
   overriding a global `edit *` or `* *` deny; allows and asks are not
   repeated there, as they would loosen Plan's read-only policy). (Decided
   by the lead on 2026-12-07 after the third outside review, which showed
   that repeating only the denials
   overrode a user's allow written after a broader denial and that the app's
   Plan policy overrode a user's own Plan denial; it replaces the earlier
   "denials only" wording.) Every other agent's rules the user configured are
   repeated the same way as that agent's rules, so Manual and Accept edits
   ask also for `build` and subagents whose own rules allow edits or commands
   (decided by the lead on 2026-12-07; built in GEN-302 slice 4b).
9. **Usage-limit resume.** Resume after a usage limit is not offered for
   OpenCode Sessions. This spec records it; no new screen copy is added.

Decided by the owner on 2026-12-07 (D-76), after the build showed what Manual
and its rules cost:

10. **Full access only, and Stop ends children.** OpenCode offers one mode,
    Full access, and no Plan ("for OpenCode one permission mode is enough"),
    launched without the app's rules; a Session stored in another mode
    continues in Full access. A Stop while children are open closes the
    `opencode acp` process, the children settle Interrupted, and the next Turn
    resumes through `session/load`. A background child keeps its runtime
    through an `agent` background task. The OpenCode mark is dimmed.
