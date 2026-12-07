# OpenCode

Status: agreed; the ACP client additions, the adapter's checks, descriptor
and work-mode catalog (GEN-302 slice 2), Turns (slice 4: launch per mode,
settings, approvals, questions, withdrawn requests, Stop and resume, Turn
usage, scripted and live acceptance), efforts learned from Sessions
(slice 5) and OpenCode's own subagents (slice 4b, scripted and live OL6) are
on `main`. The slash menu list (slice 6) and the agent endpoint (slice 7)
are not built. Its visible rows exist (slice 3) and wait for the owner, and the
real app registers the provider since 2026-12-07. The adapter is in M2 (D-71, D-74,
[GEN-302](https://linear.app/gencberke/issue/GEN-302)); the owner settled its
three questions on 2026-12-06 as recommended and answered four more from the
build plan the same day, and the lead decided the last two on 2026-12-07 (see
[Owner decisions](#owner-decisions)). The probe was
[GEN-288](https://linear.app/gencberke/issue/GEN-288).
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
`OPENCODE_CONFIG_CONTENT`. The Turn loop, Request bookkeeping and question form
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
3. opens the conversation with `session/new {cwd, mcpServers: []}` for a
   first Turn, or `session/load {sessionId, cwd, mcpServers: []}` for a
   replacement runtime;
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
| Interrupt (Stop) | yes | `session/cancel` during a pending approval, a pending question and a running command (observed) |
| Approvals | yes, when a rule asks | `session/request_permission` with allow once and reject (observed) |
| Questions | yes | A form `elicitation/create` from the `question` tool, answered on its card (live OL5, 2026-12-07) |
| Steering a running Turn | later | Advertised in `initialize`; not tried |
| Rollback | no | Not offered over ACP |
| Fork | later | Advertised in `initialize`; not tried. Belongs to [Session fork](session-fork.md) |
| Subagents | yes (owner, 2026-12-06) | OpenCode delegates to child sessions, which run in the background. Their updates reach the client as described in [Subagents](#subagents) (observed with 2.4.5, live OL6, 2026-12-07). Shown as [provider subagents](provider-subagents.md) shows them for the other providers |
| Attachments | yes | `promptCapabilities.image` and `embeddedContext` (observed in `initialize`); mapping follows [message attachments](message-attachments.md) |

## Runtime modes

OpenCode has no permission modes of its own. Whether it asks is decided by
permission rules in its configuration, and its default rules never ask
(observed: a file write ran without a request). The owner approved this
mapping (D-74):

| App mode | Proposed OpenCode behavior |
| --- | --- |
| Manual (default) | Native mode `build`. The launch adds rules that ask before every edit and every shell command, then repeats the user's own global and project rules and each agent's rules they configured, with their edit and shell allows asking instead (decision 8). Each request is shown. |
| Accept edits | The same launch. The adapter answers edit requests with `allow_once` itself; command requests are shown. |
| Full access | Native mode `build`, launched **without** the app's rules (owner, 2026-12-06): OpenCode's own policy and the user's rules apply. The adapter answers any approval that still arrives with `allow_once` itself. Questions still wait for the user. |
| Plan (engine interaction mode only) | Native mode `plan`, on Manual's launch. The app offers no Plan control (D-60). The launch value also carries `agents.plan.permissions` repeating Plan's own read-only policy (`edit *` deny, `edit ~/.opencode/plan/*` allow), because the app's `edit *` ask would otherwise come after Plan's denial and turn it into asking (P1, observed 2026-12-06 in the resolved rules; correction from the GEN-302 plan), then each of the user's global and project denials that covers `edit`, as an `edit` denial, so the policy's allow of Plan's folder never overrides it, then the user's own `agents.plan` rules, changed as in Manual (decision 8). |

The rules are passed in the `OPENCODE_CONFIG_CONTENT` environment variable of
the launched process (observed to work). No file of the user's is written.
Manual, Accept edits and Plan share one launch, so changing between them on a
live runtime needs no restart. Full access is a different launch: changing to
or from it starts a new runtime, which reopens the conversation with
`session/load`. (Correction after the owner's answer of 2026-12-06; the agreed
text said all modes share one launch.)

Rule ranking (P1, observed 2026-12-06 with temp configuration): the launch
value ranks after the user's global and project files, and the last matching
rule wins. In Manual, Accept edits and Plan the app's asks therefore come after
all of the user's own rules, so on their own they would make an action the
user's configuration denies ask instead, and an allow the user wrote after a
broader denial (`shell *` deny, then `shell git status` allow) would no longer
win over that denial once the launch value repeated it. The launch value
therefore repeats each of the user's global and project rule lists, read at
launch, in full and in order after the app's asks (decision 8). One change
keeps Manual asking: an `allow` whose action is `edit` or `shell` becomes
`ask`, and an `allow` whose wildcard action covers them (such as `*`) stays
and is followed by an `ask` of `edit` and of `shell` on the same resource, so
the other actions it allows stay allowed. `deny` and `ask` rules, and other
actions' rules, are repeated unchanged. A rule with any other effect or
shape makes the configuration unreadable.
See the [plan](../plans/opencode-adapter.md#owner-answers-and-decisions).

(Settled by the slice 4 build, 2026-12-07, observed with 2.4.5 and temp
configuration.) The user's rules are read from `opencode --standalone debug
config`, not `debug agents`: it lists each configuration source the user has
(global, project, system or an inherited inline value) with its content
normalized to the `permissions` list, including the older `permission` map,
while `debug agents` mixes in OpenCode's own built-in agent rules (such as
`browser * deny`). Each source's top-level `permissions` are repeated in
order, as above. Agent rules (`agents.<name>.permissions`) rank after every
global rule, the launch value's included, but the launch value's agent rules
rank after the user's (observed with 2.4.5, temp configuration, GEN-302
outside review 3). Every agent's rules the user configured are therefore
repeated as that agent's rules in the launch value, changed the same way, so
a user's allow for `build` or for a subagent such as `general` still asks in
Manual; the user's `agents.plan` rules follow the app's Plan policy, so a
user's own Plan denial holds (lead, 2026-12-07; observed again with 2.4.5 in
temp configuration: a user's `agents.build` `shell * allow` and
`agents.general` `edit * allow` came after the app's asks and decided, and
the launch value's repeat of them as asks came after both). An agent defined
in a Markdown file (`agents/*.md`) is not listed by `debug config`, so its
own rules are not repeated: an allow there still runs without asking
(observed: such an agent's `bash: allow` resolved to `shell * allow` after the
asks). Because the launch value's `agents.plan` rules rank after every
global rule, the policy's allow of `~/.opencode/plan/*` would also override a
user's global denial covering it (`edit *`, `* *` or the folder itself);
each global or project denial whose action covers `edit` is therefore
repeated, narrowed to `edit`, between the policy and the user's own
`agents.plan` rules (lead, 2026-12-07, outside review 4; observed with 2.4.5
in temp configuration: with a global `edit *` deny the policy's allow came
last for the plan folder, and with the repeat the denial came last). Allows
and asks are not repeated there, since they would loosen Plan's read-only
policy, and the action is narrowed because a repeated `* *` deny would come
after the user's own later allows, such as `read *`, and stop Plan reading
(observed in the same probe). A user who denies every edit and then allows
edits again (`* *` deny, then `edit *` allow) therefore cannot write Plan's
folder in Plan. See the [plan](../plans/opencode-adapter.md#owner-answers-and-decisions).
A launch that cannot read them is refused with the
reason; it never starts with the asks alone. Stop or Quit during the read
ends the launch at once, without starting `opencode acp` (the engine races
every runtime opening against them; GEN-302, outside review 3). The value Manual, Accept edits
and Plan launch with is:

```json
{"permissions": [
   {"action": "edit", "resource": "*", "effect": "ask"},
   {"action": "shell", "resource": "*", "effect": "ask"},
   …each source's permissions, in order, edit and shell allows asking…],
 "agents": {"plan": {"permissions": [
   {"action": "edit", "resource": "*", "effect": "deny"},
   {"action": "edit", "resource": "~/.opencode/plan/*", "effect": "allow"},
   …each source's denials covering edit, in order, as edit denials…,
   …each source's agents.plan permissions, in order, changed the same way…]},
   "<agent>": {"permissions": [
   …each source's permissions for every other agent the user configured, in
    order, changed the same way…]}}}
```

Full access sets no `OPENCODE_CONFIG_CONTENT`; one the user's own environment
carries passes through unchanged. The runtime reuse key names the launch, so
the engine never reuses a runtime across it.

The adapter never answers with the `allow_always` option and never shows it,
so no permission rule is saved. An approval offers Allow once and Deny.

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
  which goes on to its own end. After a child ends, OpenCode wakes the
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
- When the Turn ends, also by Stop, a child still working is marked as
  background work; its reply so far closes and its running calls stay open,
  since OpenCode keeps it running. The
  runtime then reads between Turns and passes each child's reports to the
  engine, until the child reports its end or the runtime ends, also while
  a later Turn's settings are being applied (GEN-302, outside review 4). A
  child's request between Turns is refused, since no Turn can answer it
  (GEN-68).
- The conversation's own reply after a child ends, arriving between Turns,
  is not shown (no prompt and no end signal carry it). It is in OpenCode's
  history of the conversation.
- The child's result is not reported apart from its own reply, which is its
  last message; the child's outcome is.

Four points the build leaves to the lead, each changing what the user sees,
are listed in the [plan](../plans/opencode-adapter.md#subagents-on-opencode):
a child's approvals between Turns are refused, so in Manual a background
child cannot run what asks; the conversation's own reply after a child ends
is not shown; a background child does not hold the runtime; and agents
defined in Markdown files keep their own allows in Manual.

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
(plan, Design). A report that takes away the effort the open New Session
draft holds keeps the draft's model, at the model's default effort or with
none, rather than clearing its choice (GEN-302, outside review 4). A report
that changes nothing writes nothing.

## States and transitions

The states are those of [Antigravity](antigravity.md#states-and-transitions).
The differences:

| State | Trigger | Next state | Side effects |
| --- | --- | --- | --- |
| Waiting | User denies an approval | Running, then Ready | The response is written once. OpenCode then ends the prompt with stop reason `cancelled` although no Stop was asked. The Turn settles Interrupted with a notice that the denied step ended it |
| Running or Waiting | Stop | Stopping | `session/cancel` sent. OpenCode withdraws open requests itself with `$/cancel_request`; the adapter marks them cancelled and writes no answer to a withdrawn request |
| Stopping | `session/request_permission` or `elicitation/create` already sent before the cancel arrived | Stopping | Not shown and not answered, since OpenCode withdraws it with `$/cancel_request` like any open request; one still open at the prompt result is answered cancelled there (GEN-302, outside review 3) |
| Stopping | `session/update` | Stopping | Read as while Running: OpenCode fails the calls the cancel ended ("Command interrupted by the user", observed), and a call failed after Stop shows interrupted, as T3 Code shows it |
| Waiting | `$/cancel_request` for a shown Request without a Stop | Running | The Request closes as withdrawn |
| Running or Stopping | The prompt ends while a child works | Ready | The child stays running as background work; OpenCode keeps it going after a Stop too (observed with 2.4.5) |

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
| Other tool calls | Tool activity, titled from `title` |
| `usage_update {used, size, cost}` | Latest context usage. The cost is not shown |
| Prompt result `usage` | Turn usage (source `openCodePromptResult`), complete for a completed Turn and partial for a stopped one. OpenCode counts it for the Turn alone (`usage.turn`, summed over the Turn's steps). Its `inputTokens` leave out cached reads and cache writes and its `outputTokens` leave out thinking (read from the 2.4.5 bundle, where input is `nonCachedInputTokens` and output the visible output; the cache-read part confirmed live), so input is `inputTokens + cachedReadTokens + cachedWriteTokens` and output `outputTokens + thoughtTokens`, with reads, writes and thinking as their subsets (GEN-302, 2026-12-07) |
| `available_commands_update` | Slash commands for the [Slash menu](slash-menu.md). `session/new` sends one without a prompt, and `session/close` then `session/delete` remove the conversation from OpenCode's list (observed 2026-12-06), so the menu's read leaves nothing behind |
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
| The user's permission rules cannot be read | `opencode --standalone debug config` failed, timed out, printed more than 2 MiB (it prints every configuration source whole; GEN-302, outside review 3) or printed a form the app cannot read. The launch is refused with that reason and the Turn fails before `opencode acp` starts, because the app's asks alone would turn the user's allows and denials into questions. Full access does not read them. |
| Not signed in | Not yet observed. Show the agent's own error; never start a login. The 2.4.2 source answers a prompt whose provider failed authentication with the ACP `authRequired` error "provider authentication required" (read 2026-12-06). With no provider set up, `models` still lists OpenCode's free models (P2), so the check cannot detect a missing sign-in. |
| Provider error during a Turn | Read from the 2.4.2 source: the prompt fails with JSON-RPC internal error `-32603`, the provider's message, and `data` holding `service`, `errorName` and, when known, the HTTP `status` and `retryAfterMs`. The Turn fails with that message. Whether a quota error arrives this way, and with which status, is not observed; until it is, no usage limit is detected (see the plan), and Resume after a usage limit is not offered for OpenCode Sessions, with no screen copy of its own (decision 9). |
| Older release | Dismissible warning; work proceeds under the protocol checks. |
| Malformed or oversized frame | Protocol error; the Turn fails; the process is cleaned up. |
| Process exits without a prompt result | The Turn fails ("ended without a result"); pending Requests expire. |
| Conversation missing on `session/load` | OpenCode answers `-32602` "Invalid params: session not found: <id>" with `data.sessionId` (observed 2026-12-06). The Turn fails as invariant 6 says. |
| App quits mid-Turn | On relaunch, the owned runtime is reaped before any send; the Turn is interrupted; the Session stays continuable through `session/load`. |

## Acceptance scenarios

On the pattern of [Antigravity](antigravity.md#acceptance-scenarios).

Scripted, through real owned processes against `sphyrna-scripted-opencode`
(`pnpm test:engine --suite sphyrna-opencode::process` and
`--suite sphyrna-opencode::engine_sessions`):

- A first Turn reads the user's rules, launches with the value above, opens a
  conversation, applies the model and writes no prompt before each setting is
  acknowledged; Accept edits and Plan launch with the same value (Plan sets
  `plan`); Full access launches without it and reads nothing; the two
  launches have different reuse keys.
- A follow-up keeps its runtime; a restart loads the conversation without its
  replayed history and sets `default` over the effort it restored; changing
  to Full access starts a new runtime that loads the conversation.
- Settings acknowledged only by the update after their reply are applied; a
  refused setting, an effort for a model without one and unreadable rules
  write no prompt; a missing conversation fails without a new one.
- An edit approval shows Allow once and Deny, carries the request's diff to
  the completed item and echoes the number id; a denial ends the Turn
  Interrupted with its notice; Accept edits answers the edit and shows the
  command; Full access answers what still asks. The scripted agent evaluates
  the launch's rules as OpenCode does (last match wins): a user's allow after
  their own denial, allows after a wildcard denial and a user's allow for
  their `build` agent ask in Manual; a user's own Plan denial holds in Plan,
  as does a global denial of every edit, of every action or of Plan's
  folder.
- A question form is one card answered under `q0`/`q0_custom`, and the
  `question` tool is not work; a withdrawn request closes as cancelled
  without an answer; Stop during an approval, a question or a command sends
  `session/cancel`, and nothing answers the withdrawn request. The stopped
  command ends interrupted, also when OpenCode never reports its end.
- A process exiting without a result, a malformed frame and a provider
  failure fail the Turn; the failure carries no usage limit.
- Subagents (slice 4b, scenarios `subagent`, `subagent-background`,
  `subagent-stop` and `subagent-failed`): `initialize` carries the opt-in; a
  `subagent` call is the child it starts with its role and brief, not a tool
  row; the child's thought, command, approval (on its own request id) and
  reply are its own, and a child it starts is its child; an update that names
  the child as the conversation's own never joins the reply; a launch that
  fails is its failed call and a failed child keeps OpenCode's reason. Through
  the engine, the children and their work are history after a restart; a
  child still working when its Turn completes stays background work, reports
  between Turns until it ends, also while the next Turn's effort is set
  (`subagent-settings`), and its request between Turns is refused; Stop
  leaves the child running until OpenCode ends it.

A Session's model report reaches the engine, and the reported efforts are
offered for the next Turn without a recheck; learned efforts survive a
restart and are forgotten with their model (`sphyrna-engine::provider_checks`).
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
| OL3 one approval each way | Allow once: file change Succeeded, file written, Turn Completed. Deny: file change Declined, notice "OpenCode ended this Turn because you denied a step.", Turn Interrupted, no file |
| OL4 Stop during a command (Full access) | Turn Interrupted; the `sleep 47` process present before Stop and gone after it |
| OL5 one question | One question card, answered Blue; Request Resolved; reply `Blue`; no `question` work item |
| OL6 one delegation, Stop while the child runs (Full access, 2026-12-07) | Stop accepted while the child ran; the Turn Interrupted with partial usage; the child `Sleep probe` recorded with role `general` and its brief, kept running after the Stop as background work, then its reasoning, `sleep 20` Succeeded and reply `slept` arrived between Turns and it ended Completed. The conversation's own reply after the child ended was not shown. The child's and the conversation's sessions were deleted |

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

## Owner decisions

Settled by the owner on 2026-12-06 (D-74), each as recommended:

1. **Interface.** `opencode acp`, because the shared ACP client already speaks
   it and the work stays in a process tree the app owns. T3 Code uses the HTTP
   API of `opencode serve` instead; this departure from the T3 Code default
   (D-50) is approved.
2. **Asking in Manual.** OpenCode's own default never asks. The app passes ask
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
7. **Full access.** Full access is plain full access: it launches without the
   app's ask rules, and the owner accepts that it does not preserve the user's
   own deny rules. Manual still passes the ask rules. (As observed in P1, a
   launch without the app's rules leaves OpenCode itself enforcing the user's
   `deny` rules; what Full access gives up is the user's own `ask` rules, which
   the adapter answers with Allow once.)

Decided by the lead session on 2026-12-07 under the owner's standing
instruction for that run (the lead decides questions that follow from
existing rules and informs the owner):

8. **The user's rules.** In Manual and Accept edits the user's own OpenCode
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
