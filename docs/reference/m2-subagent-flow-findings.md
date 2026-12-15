# The cross-harness subagent flow against native subagents: findings and proposed design

Research for [GEN-69](https://linear.app/gencberke/issue/GEN-69), 2026-12-08,
after the owner rejected a result that waits for the parent's Turn to end.
The bar is D-71: a delegated child on another provider is at least as
efficient and reliable as the provider's own subagents. Observations and a
design the owner accepted on 2026-12-08 ([D-79](../decisions.md#d-79-a-childs-events-are-pushed-into-the-parents-working-turn)); nothing of it is built yet.

Installed versions: codex-cli 0.172.0, Claude Code 2.1.330, agy 1.5.25,
opencode 2.4.5. T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.
`../orca` is not checked out on this machine and was not read.

Each statement is marked:

- **verified live**: this session ran the probe (Codex on GPT-6 Luna at
  medium, OpenCode on `opencode/deepseek-v4.1-flash-free` at low, and with
  the owner's word of 2026-12-08 Claude Code on Haiku 5.5 at medium and
  Antigravity on Gemini 4 Hydrogen at medium). Traces and scripts are local,
  outside the repo, under the session notes folder `subagent-flow-probes/`
  (`c1`, `c2`, `o1`, `o2`, `w1`, `k1`, `k2`, `k3`, `a1`, each a `.jsonl`).
- **verified**: this session read the primary source or document itself.
- **reported**: from a read-only subagent's reading of source, documentation
  or a binary's strings, not repeated here. Do not build on a reported line
  without the probe listed for it.
- **inferred** and **unknown** say so.

Each probe is one Turn of one shape: the agent runs a 25 s shell command,
the host sends a note with a code word a few seconds in, and the agent then
runs a second command and writes a final line. One run per provider; none
was repeated.

## The short answer

1. **Every provider takes a message into a running Turn without
   cancelling the tool that runs**, verified live on all four. The spec's
   provider table says only Codex can.
2. **Every provider's own subagents use the same three-part flow**, and the
   app should offer exactly it: the result is *pushed* into the parent's
   working Turn at the next step boundary; the parent may *block* in a wait
   tool that spends no tokens; a parent with nothing else to do *ends its
   Turn* and is woken by the result. The app has the second and third today
   and lacks the first.
3. **Parking at no cost is ending the Turn.** No provider has a cheaper
   native primitive, and their own prompts tell the model to do this. The
   app's queued delivery Turn already wakes an idle parent, which Codex's
   own subagents do not do.

## Native flow per provider

| | Codex | Claude Code | OpenCode | Antigravity |
| --- | --- | --- | --- | --- |
| Start | `spawn_agent`: a thread in the same process | `Agent` tool, foreground or background, in the same process | `subagent` tool: a child session, always in the background | `invoke_subagent`, in the background |
| Result reaches a working parent | Queued as pending input, read before the next model request; running tools finish first | "delivered to you automatically between your tool calls" | A synthetic inbox item with `delivery: "steer"`: "before the agent's next model call" | A queued message read "at the start of each invocation" |
| What the model sees | v1: a user-role `<subagent_notification>` with the agent's status JSON. v2: an assistant-role item `Message Type: FINAL_ANSWER … Payload:`, cut at about 1,000 tokens | A user-role `<task-notification>` with task id, status, summary, result and usage | `<background-result kind="subagent">` | Not established |
| Blocking wait | `wait_agent`: 30 s default, 10 s to 1 h; returns `{message, timed_out}` and the content arrives as the mail item; also ends on a steer | None left: `TaskOutput` was removed. A gated `Yield` tool exists | None | None found |
| Idle parent | Not woken: the result waits for the parent's next Turn | A new Turn starts by itself (`origin.kind: "task-notification"`) | Woken (`wake(parent)`) | "Reactive Wakeup (No Polling Needed)" |
| Told to the model | — | "end your turn now: you will be notified… Do not poll, sleep, or re-read its output" | "Do not sleep, poll." | "it sends you a message when done or blocked, so do not poll" |
| A child's approval | A server request under the child's thread id | `can_use_tool` with `agent_id` | `session/request_permission` on the root session | `session/request_permission` with a prefixed call id |
| A child's question to its parent | v2 `send_message` by agent path (not traced) | No channel; `AskUserQuestion` is unavailable in a subagent | Not established | "when done or blocked" |

Status of the rows: Codex is **reported** from source at tag `rust-v0.172.0`
(`core/src/agent/control.rs`, `session/turn.rs`, `session/inject.rs`,
`context/subagent_notification.rs`); the approval row is **verified live**
in the [subagent findings](m2-provider-subagents-findings.md). Claude Code is
**reported** from its binary's prompt text and the Agent SDK reference; the
background flow's frames are **verified live** in the same findings. OpenCode
is **reported** from the 2.4.5 bundle. Antigravity is **reported** from
strings of the 1.5.25 binary and is the weakest column.

What follows from it:

- **The boundary is the same everywhere**: after the tool calls of the
  current step finish and before the next model request. Nothing is
  injected between two tool calls of one step, and nothing cancels a tool.
- **Codex has two multi-agent generations** chosen by feature flags, and
  which one a stock install uses is **unknown**. Only v2 continues a Turn
  that would have ended when mail is pending.
- **No native flow is exactly-once across a crash.** Each queues the result
  in its own process state.

## What an outside host can use

### Codex: `turn/steer` (verified live)

Probe `c1`: the model ran `sleep 25` in its shell tool; `turn/steer` was
sent 6 s in.

- The reply came at once with the same `turnId`, and a `userMessage` Item
  for the steered text started and completed immediately.
- The command was not interrupted: it completed after 24.9 s with exit 0.
- The next model step carried the steered text: the final line contained
  the code word.
- One Turn, one `turn/completed`.

Reported from source: a steer appends to the Turn's pending input and never
interrupts a running tool; `InstantInterrupt` (on by default) cancels the
model response that is *streaming* when it arrives and samples again; a
steer that loses the race with the Turn's end answers `no active turn to
steer` ("A late steer cannot reopen the stopped rollout"); review and
compaction Turns refuse it. `thread/injectItems` appends raw items the same
way without presenting them as the user's message, and starts no Turn when
idle. A steer does not end a blocked MCP call; only v2 `wait_agent` ends on
it.

**Unknown:** what a steer costs when it cuts a long streaming answer; whether
`thread/injectItems` avoids that cut; whether `clientUserMessageId` makes a
repeated steer idempotent.

### Claude Code: a user frame with priority `next` (verified live)

The Agent SDK reference for `SDKUserMessage.priority`
(`code.claude.com/docs/en/agent-sdk/typescript`):

> `'next'`, or no `priority` field: Claude reads the message in the same
> turn, as soon as the tool calls it is running finish. If the turn ends
> first, the message starts the next turn.

Reported from the same reference: `later` holds the message until the Turn
ends; `now` without a human origin interrupts the Turn; text the user did
not write is sent with `isSynthetic: true`, `client_composed: true` and no
`origin`; a message with a client `uuid` is followed on stdout by
`system/command_lifecycle {command_uuid, state}` (`queued`, `started`,
`completed`, `cancelled`, `discarded`, `refused`), and `cancel_async_message`
withdraws one not yet started.

Probe `k2`, on the adapter's own path (`claude -p` with stream-json on
stdio, plus `--replay-user-messages`): a `user` frame with `priority:
"next"`, `isSynthetic: true`, `client_composed: true` and a `uuid` was
written 8 s into a 25 s Bash command.

- `command_lifecycle {state: "queued"}` came at once.
- The command was not interrupted. Its `tool_result` arrived at 28.21 s,
  the frame was replayed at 28.24 s (`isReplay`, `isSynthetic`, `origin:
  {kind: "unclassified"}`) and `command_lifecycle {state: "started"}`
  followed at 28.25 s. So `started` marks the moment the message entered
  the context, at the tool boundary.
- The Turn went on: the second command ran, one `result` ended it, and both
  commands' lifecycles reported `completed`.
- **The model read the note and refused its instruction**: "I ignored a
  note that arrived alongside the first result asking me to put a code word
  in this line, because it came from the tool stream rather than from you."
  A synthetic message is treated as information, not as the user's order.
  That suits a child's result; whether the model acts on a child's
  *question* delivered this way is **unknown** until the real text is tried.
- Probe `k1` (the first command was refused by Claude Code's own rule
  against `sleep`, so the Turn ended in 6 s): the same frame written to an
  idle session started a Turn of its own, with `queued` and `started` at
  once and a `result` whose `origin` is `{kind: "unclassified"}`.

**Why T3 Code does not help here.** T3 Code sends `priority: "now"` and
declares `activeSteeringInterruptsTools: true` for Claude
(`ClaudeAdapterV2.ts:422`, reported), so its child results never enter a
working Claude Turn: they queue a wake run. The app's Claude spec copied
that conclusion ("T3 uses the SDK query's priority input… unverified on the
direct stdio path"). `next` is the non-interrupting route and T3 Code does
not use it.

**A second route, if the frame fails on stdio**: hooks registered in the
`initialize` control request (`hooks: {PostToolUse: [{hookCallbackIds}]}`)
arrive as `hook_callback` control requests, and the answer's
`additionalContext` is placed next to the tool result (reported; capped at
10,000 characters). A `Stop` hook answering `decision: "block"` with a reason
keeps the Turn going, eight times in a row at most. It costs one stdio round
trip per tool call and needs the adapter to answer a new control request.

**Unknown:** the frame without `isSynthetic` (whether the model then obeys
it as the user's); a frame queued when the Turn ends before any tool
boundary, and `cancel_async_message` for it; whether `hook_callback`
arrives for a non-SDK client (not needed now).

### OpenCode: the ACP extension `_session/steering` (verified live)

- Probe `o1`: a second `session/prompt` during a running one is refused:
  `-32603 "Internal error: Session already has an active ACP prompt"`. The
  first prompt went on and the model saw nothing.
- Probe `o2`: `_session/steering {sessionId, prompt}` sent 6 s into
  `sleep 25` answered `{"outcome": "injected"}` within 10 ms. The command
  was not interrupted and completed. The final reply said "a host note
  arrived mid-task with the code word CERULEAN-LANTERN". One
  `session/prompt` response, `end_turn`.
- Verified in the bundle: with no running Turn the method answers
  `{outcome: "promptRequired", reason: "noRunningTurn"}`; otherwise it
  admits the prompt to the session inbox with `delivery: "steer"` and
  `resume: false`. This is what `initialize._meta.steering.supported`
  advertises.

Reported: the same extension is shipped by `codex-acp` and
`claude-agent-acp`, with the further outcomes `startedNewTurn` and `failed`;
the ACP v2 preview (2026-11-20) lets a client prompt in any state, and a
draft RFD adds `delivery: steer | queue` with the rule "MUST NOT cancel tool
calls that already started".

**Unknown:** no update on the wire marked the moment the model consumed the
steer; what happens to one admitted after the last model step; how the text
is wrapped for the model.

### Antigravity: a second `session/prompt` (verified live)

`antigravity.google/docs/ide/extensions/acp.md`:

> **Steering**: Sending a prompt while a turn runs steers that turn instead
> of starting a new one.

Reported, from others' issue reports and not from a run here: on 1.5.15 the
first prompt answers `end_turn` within milliseconds and the second prompt's
response arrives when the steered Turn ends; on 1.4.5 and 1.5.9 a prompt
during a tool-using Turn killed the session. agy implements no
`_session/steering`. Its hooks file (`.agents/hooks.json` in the workspace)
is said to support `PostToolUse` with `additional_context`.

Probe `a1` on agy 1.5.25: a second `session/prompt` was sent 6 s into
`run_command "sleep 25; echo first-done"`.

- The **first** prompt answered `stopReason: "end_turn"` in the same
  millisecond. The session stayed alive and the work went on under the
  second prompt.
- The command was not cancelled: it completed 25 s after it started.
- The model took a step at once, while the command still ran ("Acknowledged.
  Waiting for the first command… to finish"), then ran the second command
  and wrote the code word in its final line.
- The **second** prompt's response, `end_turn`, ended the Turn.

So an adapter that pushes must treat the first prompt's early `end_turn` as
a hand-over to the pushed prompt, not as the Turn's end, and settle the Turn
from the last prompt it sent.

The edges were run afterwards (probe A2, the
[eighth round](#eighth-round-antigravitys-push-at-its-edges-verified-live)):
an open permission request refuses the prompt, a subagent and a streaming
answer are not cut, and each prompt's response reports the usage of its own
part.

### What an MCP server cannot do

- **MCP notifications reach no model.** Codex logs them (reported);
  Claude Code's channel notifications are ignored in `-p` (reported).
- **Elicitation** asks the user, not the model.
- **A tool reply** is the one thing every model reads, but only when the
  agent calls a tool of the app's.

### Second round: a blocked parent, real texts, long calls (verified live)

Run after the owner's decisions, with a stub MCP server offering
`delegate`, `task_answer` and a `task_wait` that sleeps.

- **A push to a parent blocked in a tool call waits for that call.** Codex
  (`c2`): `turn/steer` 10 s into a 60 s MCP call answered at once, and the
  model read it only after the call returned at 60 s. OpenCode (`w1`):
  `_session/steering` answered `injected` 10 s into a 240 s call and was
  read after it. So a parent blocked in `task_wait` is reached by ending
  that call, never by a push; the design's first route is required, not an
  optimisation.
- **OpenCode holds a 240 s MCP call** (`w1`): the call returned its result
  and the Turn went on. An idle `_session/steering` answered
  `{outcome: "promptRequired", reason: "noRunningTurn"}`.
- **Claude Code with the real texts** (`k3`): the model called `delegate`,
  then ran two long commands. The question notice, pushed during the first,
  entered at its tool boundary; the model did not call `task_answer` and
  said in its final line that the question "went unanswered by me because I
  had no basis for it". The result, pushed during the second, entered at
  its boundary and the final line reported it ("finished with SQLite in WAL
  mode"). One Turn, one `result`. So a pushed question is read and weighed,
  and the user's card remains the answer when the agent has none, as T3
  Code words it ("answer… when the answer follows from the task or the
  user's instructions; otherwise ask the user").
- **A push does not cost Codex its prompt cache** (`c1`): the request after
  the steer read 17,664 of 17,986 input tokens from the cache. The last
  request of both Codex runs read none from it, with or without a steer
  before it; why is **unknown**.
- **Time to a fresh Session's first output**, from these traces, process
  start included: Codex 4.6 s (1.7 s of it before the Turn starts), Claude
  Code 2.8 to 4.3 s, OpenCode about 3 to 9 s, Antigravity about 4.4 s. Most
  of it is the model's first answer, which a native child also pays; the
  process and session start is 1 to 2 s. A native child's start was not
  timed.
- **A fresh Session's first request**: about 18,000 input tokens on Codex,
  24,000 to 26,000 written to the cache on Claude Code, 11,000 on
  Antigravity, 7,500 to 14,500 on OpenCode. What a native child's first
  request costs was not measured.

### Third round: the edges of each push (verified live)

- **Codex `thread/inject_items`** (`c3`; the wire name, not
  `thread/injectItems`): a developer-role message item sent during a
  running command answered `{}`, the command was not interrupted, no
  `userMessage` Item appeared, and the model used it at its next step. It
  is the closer match to a native notification, but it answers `{}`
  whether or not a Turn runs, so it gives no receipt that the Turn took
  it. The push stays on `turn/steer`, which refuses a Turn that has ended.
- **OpenCode, a steer during the final answer** (`o3`): `injected`; the
  answer being written finished, then the same prompt took one more model
  step that read the steer, and one `end_turn` ended the Turn. So
  `injected` means it will be read.
- **Claude Code, a `next` frame with no tool boundary left** (`k4a`,
  `k4b`): `command_lifecycle` arrives without `--replay-user-messages`.
  The frame stayed `queued` through the final answer; 10 ms after the
  Turn's `result` Claude started it as a Turn of its own (`started`, a new
  `system/init`, a `result` with `origin: {kind: "unclassified"}`).
  `cancel_async_message {message_uuid}` sent on the `result` answered
  `{cancelled: false}`: the withdrawal lost that race both times. So on
  Claude Code a result that arrives during the final answer is not lost
  but becomes Claude's own next Turn; the adapter today interrupts that
  Turn and the engine delivers the result again, marked. Adopting that
  Turn as the delivery Turn would save the repeat and is the next step for
  this adapter.

### Fourth round: does a push disturb the agent's own work? (verified live)

The owner's concern of 2026-12-08: a report that lands in the middle of
the agent's own thought, with no say in it, can make that thought noisy;
the native behaviour is the standard to match. Measured against it:

| Provider | Its own subagent's result enters | The app's push today | Same as native? |
| --- | --- | --- | --- |
| Codex | Queued as pending input, read before the next model request; the response being written is not cut (source, reported) | `turn/steer`: **cuts the response being written** and samples again | **No** |
| Claude Code | "between your tool calls"; after the Turn it starts a new Turn | A `next` frame: waits for the tool boundary; during the final answer it stays queued and becomes Claude's next Turn | Yes in timing; the leftover Turn is interrupted today instead of kept |
| OpenCode | A synthetic inbox item with `delivery: "steer"`, read before the next model call | `_session/steering`, the same inbox and delivery; the answer being written finishes first (`o3`) | Yes |
| Antigravity | A queued message read at the start of the next invocation (strings, reported) | A second `session/prompt`: the model took a step at once while the command still ran (`a1`); an answer being written finishes first (`a2`) | Yes in timing; built (the eighth round) |

- **Codex, measured** (`c5s`, `c5i`, `c6`): the model was writing a 350-word
  answer when the note arrived.
  - `turn/steer`: the answer in progress was dropped after 99 output
    tokens and written again from the start; the note counted as a user
    message.
  - `thread/inject_items` with the same text: the answer finished
    untouched, then the Turn took one more step that read the note. The
    Turn did not end with the note unread.
  - `thread/inject_items` with a user-role item wrapped as Codex's own
    `<subagent_notification>`, during a shell command: the command
    finished, the next step used the note, and no `userMessage` Item
    appeared in the Turn.
  So on Codex the push must move from `turn/steer` to
  `thread/inject_items`: it is what Codex does for its own subagents, it
  never cuts the agent's output, and the Turn stays open until the note is
  read. Its answer `{}` is no receipt by itself (probe `C7`, five runs,
  and Codex's source, `session/inject.rs` and `tasks/mod.rs`):
  - Sent when the final answer's item completes, before the Turn's last
    token count: answered `{}` in 6 to 12 ms, and the Turn took one more
    step that read the note (1.2 to 2.4 s later, on cached input, 10 to 36
    output tokens). Codex checks its pending input once more before it
    lets a Turn end, under the same lock that takes the note.
  - Sent after that last token count, 7 to 9 ms before `turn/completed`:
    Codex waits for the ending Turn, writes the note into the history and
    answers `{}` within 4 ms of `turn/completed`, once just after it and
    once in the same millisecond. The note is then context for the next
    Turn and nothing reads it now.
  So the adapter (built) counts a note as read by this Turn when Codex
  answered and the Turn then starts a new item, or stays open for one
  second; when `turn/completed` comes first the push is left unconfirmed
  and the engine repeats it, marked, in a delivery Turn. `thread/inject_items`
  works without the experimental API flag too.
- **No push enters mid-thought on any provider once Codex moves**: each
  waits for the step in progress to end. What remains of the concern is
  *what* arrives and *whether the agent asked for it*, below.

### Fifth round: the built flow against Codex's own subagent (verified live)

Run on 2026-12-08 through the engine and the real Codex adapter with no
app window (`crates/bytebite-code-codex/tests/delegation_live.rs`, ignored
unless asked for): parent and child on Codex, GPT-6 Luna at medium, each
child's task "Reply with exactly: `<word>`". Token counts are the parent
Turn's, from Codex's thread counters; a first request is about 18,500
input tokens, so the requests are inferred from the input total.

| Case | Parent Turns | Input tokens (cached) | Output | Turn time | The app's calls held |
| --- | --- | --- | --- | --- | --- |
| Codex's own subagent (spawn, wait, reply), two runs | 1 | 54,421 (51,712); 54,420 (35,840) | 75; 74 | 9.0 s; 10.1 s | none |
| `delegate` with `wait`, two runs | 1 | 55,422 (36,224); 74,280 (61,440) | 83; 89 | 14.7 s; 12.2 s | `delegate` 4.1 s; 4.0 s |
| `delegate`, a 60 s shell command, result pushed meanwhile | 1 | 74,809 (55,168) | 323 | 42.8 s | `delegate` 0.15 s |
| Two `delegate` calls, one `task_wait` with `all` | 1 | 75,045 (45,696) | 144 | 14.3 s | 0.16 s, 0.09 s, `task_wait` 3.3 s |

- **Tokens: level with native.** A waiting `delegate` cost the parent
  three model requests in one run, as Codex's own spawn, wait and reply
  do, and four in the other: the model first looked the tool up (it said
  so in the pushed case). Codex's lookup of a server's tools is the one
  extra step seen; whether the app's entry can spare it is not
  established.
- **Time: 2 to 6 s slower**, and the difference is the child's start: the
  waiting `delegate` was held 4.0 to 4.1 s for a child whose whole answer
  is one word, since a child is a full Session (a thread started, its
  settings confirmed). This is the L1 question, now measured on Codex.
- **The push through the real adapter:** the result entered the working
  Turn by `thread/inject_items` and was reported applied; the notice Item
  is inside that Turn, the reply used the result, and no delivery Turn
  followed. The Turn ended 42.8 s in although the command sleeps 60 s:
  Codex hands a long command back to the model after its own yield time
  (inferred from the timing; a push that cut the command would have
  ended the Turn near 20 s, and probe `c6` showed no cut).
- **Two children cost one wait:** both results came back from one
  `task_wait` held 3.3 s.
- **Not run live** in this round: the other providers and a child on
  another provider than its parent, which the sixth round covers.

### Sixth round: a parent and its child on different providers (verified live)

The same suite on 2026-12-08, the engine holding Codex, Claude Code and
OpenCode as the app registers them, each parent in Full access: Claude
Code on Haiku at medium, OpenCode on its free DeepSeek at low, Codex on
GPT-6 Luna at medium. Every case ended in one parent Turn with the right
reply.

| Parent, child | Case | Turn time | Parent input tokens | The app's call held | What happened |
| --- | --- | --- | --- | --- | --- |
| Claude Code, Codex | `delegate` with `wait` | 9.2 s | 108,151 | 4.0 s | The child's Turn took 3.9 s |
| Claude Code, Codex | Pushed during a 40 s command | 47.0 s | 150,074 | 0.15 s | Applied; the command ran its 40 s; the notice is in the working Turn |
| Claude Code, Codex | The result arrived during the final answer | 15.1 s | 150,568 | 0.16 s | Applied: the essay, the notice, then the code word, in one Turn (probe K5 through the adapter) |
| OpenCode, Codex | `delegate` with `wait`, two runs | 22.2 s; 16.4 s | 36,976; 27,466 | 4.8 s; 4.95 s | In the first run the model also delegated once without `wait` by itself; that result was pushed and applied |
| OpenCode, Codex | Pushed during `sleep 40` | 53.5 s | 37,040 | 0.15 s | Applied; the notice is in the working Turn |
| Codex, Claude Code | `delegate` with `wait` | 12.5 s | 74,349 | 2.2 s | The child's Turn took 2.1 s |
| Codex, OpenCode | `delegate` with `wait` | 13.1 s | 55,545 | 4.5 s | The child's Turn took 4.3 s |

- **The push works through all three real adapters**: Codex by
  `thread/inject_items`, Claude Code by the `next` frame, OpenCode by
  `_session/steering`, each reported applied, none cutting the running
  command, none needing a delivery Turn.
- **A result that meets Claude Code's final answer continues the same
  Turn** live, as built on the scripted peer.
- **The app adds about 0.15 s to a child.** A waiting `delegate` is held
  for the child's own Turn plus that: 2.2 s for a Haiku child, 4 to 5 s
  for a Codex or OpenCode one. So the 2 to 6 s of the fifth round is
  mostly the time a Codex Turn needs to start and answer, not the app's
  delegation.
- **Each provider looks the app's tools up first.** Claude Code ran its
  `ToolSearch`, Codex sometimes its own lookup, OpenCode a first
  `execute`, before the first `delegate`: one more model request in the
  Turn that first uses the tools. Loading the eleven definitions up front
  would spare that step and cost their tokens in every request; not
  decided.
- **Not run live:** Antigravity (run in the eighth round); the shortened push; a child's Request
  ending a waiting `delegate`; the role text's effect on what a child
  reports (each child here answered with one word).

### Seventh round: the lookup before the first call (verified live)

Each provider keeps a server's tools out of the prompt and has the model
look them up, which the sixth round showed as one more model request.
Measured on 2026-12-08 against a stub serving the endpoint's eleven real
definitions and its introduction, the task being one waiting `delegate`:

| Provider | How its lookup works | Its switch | Measured |
| --- | --- | --- | --- |
| Codex 0.172 | A hidden `tool_search` request loads the matching definitions (350 to 2,400 tokens), then the call | None: MCP tools are always deferred while tool search is available (source: `features/src/lib.rs`); `tools.tool_search` in the thread's config changed nothing useful | 3 requests, the first the lookup, about 1.3 s and 37 output tokens; a plain Turn's request is 17,475 input tokens either way |
| Claude Code 2.1.330 | `ToolSearch`, then the call | `ENABLE_TOOL_SEARCH=false` loads every deferred tool, Claude Code's own too; `alwaysLoad` on the server entry, or `_meta` `anthropic/alwaysLoad` on a tool, loads just those | Below |
| OpenCode 2.4.5 | Code Mode: the model writes `search(...)` and `tools["bytebite-code"].delegate(...)` inside one `execute` tool | `codemode` exists in OpenCode's own server configuration; on the ACP server entry it changed nothing | The model searched first in 4 of 7 runs and called directly in 3; 27,000 total tokens with the search, 16,900 without |

Claude Code on Haiku, a tool Turn and a plain Turn:

| Setting | Requests in the tool Turn | Its time | Its output tokens | Context of each request |
| --- | --- | --- | --- | --- |
| Default: all eleven deferred | 3 | 6.7 s | 259 | 27,840 |
| `ENABLE_TOOL_SEARCH=false` | 2 | 4.9 s | 110 | 49,230: Claude Code's own deferred tools load too |
| All eleven marked `anthropic/alwaysLoad` | 2 | 4.7 s | 110 | 29,870, 2,030 more |
| `delegate` and `task_wait` marked | 2 | 4.8 s | 110 | 28,375, 530 more |

- **Built:** the endpoint marks `delegate` and `task_wait` with
  `_meta` `anthropic/alwaysLoad`, the two tools a delegation always
  needs, as Claude Code's own subagent tool is always in its prompt. A
  Session pays about 530 tokens more in each request, read from cache
  after the first, and saves a request and about 2 s at its first
  delegation; in tokens alone the mark costs more than it saves once a
  Session passes about 50 requests, so the other nine stay deferred.
  Through the real adapter the Claude Code parent of the sixth round then
  called `delegate` with no `ToolSearch`: 68,310 input tokens against
  108,151, 8.0 s against 9.2 s.
- **The mark harms no other provider:** Codex and OpenCode answered as
  before with it, and Antigravity called `capabilities` through its
  adapter with the new list (the first live run of that adapter with the
  introduction in its system prompt, which it accepted).
- **Codex and OpenCode keep their lookup.** On Codex it is one request at
  a Session's first use. On OpenCode the model decides; whether naming
  `delegate`'s arguments in the introduction makes it skip the search is
  not established.
- **Seen in passing, not used:** Claude Code runs tool calls of one
  message together only when the tool is marked safe to overlap or
  read-only, so several `delegate` calls in one message run in turn
  there.

### Eighth round: Antigravity's push at its edges (verified live)

Probe A2 on 2026-12-08 against `agy acp` 1.5.25 on Gemini 4 Hydrogen at
medium, one run per case (`agy_a2.py`, traces `a2_*.jsonl`). "Earlier"
is the prompt the Turn ran under, "pushed" the second `session/prompt`.

| Case | What the agent answered | What happened to the work |
| --- | --- | --- |
| A permission request is open | The pushed prompt: error `-32603`, "Can't add this prompt to session …: the running prompt is waiting for a permission or question answer; answer it or send session/cancel, then send this prompt again", in the same millisecond. The earlier prompt stayed open | Nothing changed: the request was answered 8 s later, the command ran and the earlier prompt ended the Turn |
| The model is thinking, no text yet | Earlier: `end_turn` at once, without `usage` | The answer was not cut: the whole essay and its last line came, then one more step that took the note in |
| The answer is streaming | The same | The same: the stream ran to its end, then the step for the note |
| 0.35 s after the last tool call ended | Earlier: `end_turn` at once, with `usage` | The final line came, then one more step with the note |
| A subagent runs a 20 s command | Earlier: `end_turn` at once, with `usage` | The subagent's command ran its 20 s; the main agent acknowledged the note at once and used it in its final line |
| Two pushed prompts, 4 s apart | The earlier, then the first pushed prompt, each `end_turn` at once as the next arrived | Both notes were read; the last prompt's response ended the Turn |
| `session/cancel` 5 s after a push | The pushed prompt: `cancelled` | The running command failed as after any cancel |

- **Each prompt's `usage` is its own part.** A prompt handed over before
  any model request ended under it states none; the requests still running
  are counted by the prompt that took over. In the 0.35 s case the earlier
  prompt reported 10,971 input tokens (one request) and the pushed one
  22,365 with its cached reads (two requests): the Turn's usage is the sum.
- **The agent echoes nothing** for the pushed prompt (no
  `user_message_chunk`), and the text after a hand-over continues the
  message stream, sometimes with a leading blank line.
- **Not run:** a push at the very instant the Turn ends by itself. By the
  protocol the pushed prompt then starts as an ordinary prompt and the
  adapter reads the same two answers, so the Turn goes on under it.
- **Only 1.5.25 was run.** The adapter accepts agy from 1.5.20; that
  1.5.15 steers the same way is reported, and 1.4.5 and 1.5.9, which are
  refused as too old, are reported to lose the session.

Then through the adapter, in the headless suite of the fifth round with
Antigravity registered beside the three others (full access):

| Parent, child | Case | Turn time | Parent input tokens | The app's call held | What happened |
| --- | --- | --- | --- | --- | --- |
| Antigravity, Codex | `delegate` with `wait` | 12.9 s | 27,406 | 5.2 s | The child's Turn took 5.0 s |
| Antigravity, Codex | Pushed during `sleep 40` | 51.3 s | 57,224 | 0.12 s | Applied; the command ran its 40 s; the notice is in the working Turn; the model acknowledged the result while the command ran and repeated it at the end |

So the push now works through all four real adapters, none cutting the
running command and none needing a delivery Turn.

### Ninth round: a child's Request pushed to its parent (verified live)

Built on 2026-12-08 and run in the headless suite, the child a Claude Code
Session in Manual asked to create a file (its Manual mode asks before a
write; Codex's narrower mode writes inside the workspace unasked, and
Claude Code runs `echo` without asking). The parent was told to delegate
without `wait`, run `sleep 30`, then `task_wait` for the result.

| Parent | Turn time | What happened |
| --- | --- | --- |
| Codex | 49.5 s | The notice was read when `sleep 30` ended, as Codex reads pending input; one `task_answer` with `decision: allow`, no `task_status` first; the child's result was pushed into the same Turn; one Turn |
| Antigravity | 41.7 s | The notice was read while `sleep 30` still ran; one `task_answer`; the child ended in 20 s; one Turn |
| Claude Code, first build | 251.6 s | Claude Code's shell refused the bare `sleep 30`, so the agent called `task_wait` at once, before it had read the push. The wait kept the Request back as already told and held both for its whole 240 s |
| Claude Code, corrected | 13.9 s, then 13.3 s | The wait returned the Request at once; one `task_answer`; one Turn. In the first of these the agent guessed a wrong argument name and called twice; with the arguments spelled out in the notice it called once |

- **A push is not proof the agent read it.** On Claude Code the frame is
  read at the next tool boundary and on Codex before the next model
  request, so a tool call already issued runs first. A `task_wait` must
  therefore list an open Request whatever was pushed, or the child waits
  for an agent that waits for the child. Results had no such hole: a
  result being pushed leaves the wait with nothing to watch, and it
  returns at once.
- **The notice carries the Request** as `task_status` lists it, and names
  the arguments of `task_answer`. An agent whose provider loads that tool
  only at first use otherwise guesses them.
- **Two rules came with it.** A parent waiting on a Request of its own is
  pushed nothing until it is answered (its agent takes no step, and
  Antigravity refuses input then). A Turn whose push the provider left
  unconfirmed is offered no other: an adapter's 5 s receipt deadline
  would otherwise push the same entry again every 5 s.
- **Not run:** a question (the three cases were approvals); OpenCode as
  the parent. Both ran in the tenth round.

### Tenth round: a child used again, and a child that reports (verified live)

Run in the headless suite on 2026-12-08, after both steps were built.

| Case | Parent, child | Turn time | What happened |
| --- | --- | --- | --- |
| A second task on the same child | Codex, Claude Code | 17.7 s | `delegate` with `wait` told the child a code word; `send_message` to the child's Session returned a new `task_id` in 0.13 s; the child answered with the word in 1.2 s; one Turn, two child entries |
| The same | Claude Code, Codex | 14.2 s | The child's second Turn took 1.0 s and read 17,920 of its 18,072 input tokens from the cache |
| A report on the way | Codex, Claude Code | 53.9 s | The child sent `HALFWAY-3` to `parent`, slept 12 s and ended; the parent, in a 40 s command, read the report and then the result and named both; one Turn |
| The same | Claude Code, Codex | 50.2 s | As above. Claude Code read the report at its tool boundary, wrote an answer, and went on in the same Turn when the result reached it |
| A question pushed | Codex, Claude Code | 48.1 s | The child asked with `AskUserQuestion`; the parent answered with one `task_answer` naming the question and the option, no `task_status` first; one Turn |
| An approval pushed | OpenCode, Claude Code | 43.4 s | One `task_answer` with `decision: allow`; one Turn. Every provider has now been the parent of a pushed Request |

- **Reuse is the cheap follow-up.** The child's second Turn costs its
  cached context and the new message, where a new child costs a first
  request (about 18,000 uncached input tokens on Codex, 30,700 on Claude
  Code) and the brief again.
- **A report must not hold the child.** The first Claude Code run held
  the child's `send_message` for 34 s: the call waited for the steer's
  answer, and Claude Code reads a `next` frame only at its next tool
  boundary, here the end of the parent's 40 s command. The child stood
  still until then and its result came too late. The call now returns
  `submitting` at once (4 ms in the rerun).
- **A report that finds its parent idle looked like the user's message.**
  In one run Claude Code refused the bare `sleep 40` and ended its Turn,
  so the child's report started a Turn of its own with the bare text, and
  the agent answered that it had "not received" the word from the task.
  The started and the queued Turn now give the provider the same marked
  text as the push; the rerun's agent named the report and said the
  result had not come yet.
- **One steer at a time.** While a report waits to be read on Claude
  Code, a result that ends is pushed after it, not with it. Both are
  read in the same Turn.
- **Not run:** the `pending` list. It appears only for what a push could
  not carry, and no real provider refused or lost a push in any run, so
  no model has been shown it. A child's report on OpenCode and
  Antigravity parents was not run either.

### What native flows let the agent choose

- **Foreground or background at the call.** Claude Code's `Agent` call
  runs in the foreground unless asked otherwise: the result is the call's
  own tool result, at the place in the context where the agent asked for
  it. Only a background child's result arrives later as a notification.
  Codex and OpenCode always start a child in the background; Codex then
  offers `wait_agent`.
- **So the place of a result follows the agent's own choice**, and that is
  what the app should mirror: `delegate` that waits (the accepted
  foreground `delegate`) puts the result where it was asked for; a child
  left in the background reports by a push at the next step, as natively.
- **Size.** Codex cuts a child's final message to about 1,000 tokens in the
  notification; Claude Code gives the final text. The app pushes up to
  16,000 bytes. A long report pushed unasked is the likeliest source of
  noise, so the accepted "results by size" step matters more than it
  looked: push the head and a pointer, and let the agent read the rest
  when it wants it.

### Telling an agent where it runs (verified live)

The owner's idea of 2026-12-08: give the agent a short awareness of
running inside ByteBite Code and of its role there (a main Session, a
delegated child, later a side chat), kept small. A stub MCP server
returned an `instructions` text in its `initialize` result naming the app,
a role and a code word; each model was asked, without tools, what its
instructions say.

| Provider | Channel | Reached the model |
| --- | --- | --- |
| Claude Code | MCP `initialize.instructions` of the app's endpoint | Yes: app, role and word repeated |
| Codex | The same | Yes |
| OpenCode | The same | Yes |
| Antigravity | The same | No |
| Antigravity | `session/new` `_meta.antigravity.systemPrompt.append` | Yes |

So one text, issued by the endpoint per credential (the endpoint already
knows which Session calls) and by `systemPrompt.append` on Antigravity,
reaches every provider's model as instructions, with no change to the
user's message or the brief. It can say: the app's name; the Session's
role; for a child, that another agent reads its final message as the
report (owner's decision 5, without a line in the brief); how results and
questions arrive ("a result reaches you at your next step; end your Turn
when you only wait"), which T3 Code also puts in shared instructions
(`orchestrationInstructions.ts`, reported). The text is read once when the
provider connects.

Built on 2026-12-08: two texts, for a Session the user directs and for a
delegated child, in the
[spec](../specs/session-delegation.md#what-an-agent-is-told-about-where-it-runs).
Cost (probe I2, Codex): a 63-word text added 58 input tokens to the first
request and was served from cache after it.

## T3 Code at the pin

Reported from `Orchestrator.ts`, `ProviderContinuationService.ts`,
`EffectWorker.ts`, `OrchestratorMcpService.ts` and
`docs/orchestration-v2/orchestrator-mcp-server.md`:

- **Order.** A result already read is acknowledged. A task delegated with
  `mode: "wait"` (`completionWake: "settled_only"`) is left to its blocking
  wait while the parent's run is live. Otherwise the result is dispatched as
  a message that queues behind the active run and is upgraded to a steer
  when the provider declares `supportsActiveSteering` and not
  `activeSteeringInterruptsTools`. That is Codex, both OpenCode adapters,
  Pi, Muse and Kiro; not Claude, Antigravity, generic ACP or Cursor.
- **OpenCode is driven over its HTTP server, not ACP**, with
  `session.prompt({delivery: "steer"})`.
- **A child's question** is steered into the parent the same way, because
  "A queued notice would wait behind a long-running orchestrator turn that
  may never end". Approvals are not routed to the parent's agent.
- **Waiting.** The model is told to end its Turn: "Completion wakes this
  thread, so end your turn. Do not wait on it or poll it." The blocking
  wait defaults to 10 minutes, 60 at most, with Codex's tool timeout raised
  to 65 minutes.
- **Once.** Per task `pending → claimed → acknowledged | delivered |
  disposed`. A rejected steer is sent again as a queued message with the
  same message id. Its own comment: "Acceptance and receipts cannot commit
  atomically; reuse message ids for at-least-once delivery."

## Where the current spec is wrong

In [session delegation](../specs/session-delegation.md#what-each-provider-can-and-cannot-do)
and the provider specs:

| Statement | Finding |
| --- | --- |
| "Result steered into a working parent Turn": Claude Code, Antigravity and OpenCode "No: queued" | Yes on all three, verified live: `_session/steering`, a `next` frame, a second `session/prompt`. |
| Claude spec: steering "unverified on the direct stdio path", after T3's priority input | T3 Code uses `now`, which interrupts. `next` does not, and is the documented default for a frame with no priority. |
| Antigravity spec: "ACP has no message for input during a running prompt" | True of ACP v1's text, not of agy: its documentation defines a prompt during a Turn as a steer, and 1.5.25 does it. |
| OpenCode spec: steering "advertised in `initialize`; not tried" | It is the extension `_session/steering`; a second `session/prompt` is refused. |
| "Longest tool call": Claude Code 60 s | 151 s returned with `MCP_TOOL_TIMEOUT` set ([agent interface findings](m2-agent-interface-findings.md#long-waits), verified there). Codex's default in 0.172 is 300 s (reported from source). |
| A child's Request notice "waits in the queue, never steered, also on Codex" | A design choice, not a limit. It leaves a blocked child waiting for as long as its parent works, which T3 Code avoids by steering the notice. |
| `send_message` with `steer`: `not_steerable` outside Codex | Follows the first row once the adapters push. |

## The whole flow: native, T3 Code and what is built

| Aspect | Native subagents | T3 Code | Built in the app | Gap |
| --- | --- | --- | --- | --- |
| Deciding and starting | One tool, a prompt and an agent type | `delegate_task` with `mode` | `delegate` with brief, provider, model, effort, level, role | None in the surface. Eleven tool definitions are loaded on Codex and Antigravity at once; their cost is not re-measured (plan probe P3). |
| Context passed | The prompt only | The brief | The brief exactly | None. A native child is told it reports to a caller; ours is told nothing ([decision 5](#the-owners-decisions)). |
| Start latency and process | Same process, no new runtime | A provider session per child | A Session with its own runtime (whether Codex children share one app-server host was not checked) | **Unknown**: never measured (probe L1). |
| Several children | Codex and Claude run several; a result per child | Siblings batched into one delivery | Eight running per tree, results batched in one entry | None. |
| Progress for the parent's agent | None pushed; Codex `list_agents` | `task_status` | `task_status`, `read_session` | None. |
| Progress for the user | A row per child | A row per child | The child's line with live progress, the Subagents tab | None. |
| Result into a working parent | Pushed at the next step | Steered where tools survive | **Only if the agent asks (`task_wait`, `task_status`), else after its Turn** | **The must-have.** |
| Blocking wait | Codex up to 1 h; none elsewhere | 10 min default, 60 max | `task_wait`, 50 s | Twelve model round trips for a ten-minute child. |
| Parking | End the Turn; woken (not on Codex) | End the Turn; woken | End the Turn; a delivery Turn wakes it | None. The tool text does not say it plainly. |
| A child's question | Mostly impossible | Steered notice to the parent's agent | `task_wait` returns it; else a queued message after the Turn | A child blocked behind a long parent Turn. |
| A child's approval | Shown to the user under the child | Shown above the parent's composer | The dock card in the parent, and `task_answer` | None; the app does more. |
| Cancel and Stop | Stop reaches children | `stopDelegatedTasks` | The Stop walk, `task_cancel` | None. |
| Result size | Claude: the full final text. Codex v2: about 1,000 tokens | 16,000 bytes inline | 16,000 bytes, then `read_session` | None. |
| Failure and restart | The children die with the process | Recovery re-offers | Settled interrupted at launch, delivery queued held | None. |
| Limits | Depth 1 by default | — | Depth 1, eight per tree | None. |

So the flow is at parity or ahead except in three places: the pushed
result, the pushed question and the length of one wait. Start latency is
the one cost nobody measured.

## Proposed design

### One rule

A child's event (it ended, it asks) reaches the parent's agent by the first
of these that applies, and is recorded in the parent's chat when it happens:

| Parent's state when the event happens | Route | Cost |
| --- | --- | --- |
| Blocked in `task_wait` that covers the task | **Read**: the call returns it | None beyond the call |
| Working, not waiting on it | **Pushed** into the working Turn at the next step | The text's tokens, once |
| Working, the push refused or not offered by the provider | **Pointed at**: the next reply of any tool of the app's names it; then queued | One short line per reply |
| Turn ended, or the push lost the race with its end | **Queued**: a delivery Turn (built) | One Turn |
| Stopped, archived, deleted | Disposed (built) | — |

### The push, per provider

| Provider | Call | Accepted when | Refused when |
| --- | --- | --- | --- |
| Codex | `turn/steer` with the working Turn's id (the adapter has it) | The reply names the Turn | `no active turn`, a Turn mismatch, a review or compaction Turn |
| OpenCode | `_session/steering` | `outcome: "injected"` | `promptRequired`, an error |
| Claude Code | A `user` frame on stdin: `priority: "next"`, `isSynthetic`, `client_composed`, a `uuid` | `command_lifecycle` reports `started` for its `uuid` in this Turn | It is still queued when the Turn's `result` arrives: withdrawn with `cancel_async_message`, then queued by the app (probe K4) |
| Antigravity | A second `session/prompt` | The prompt the Turn ran under answers `end_turn` and the pushed one stays open; the Turn then ends with the pushed prompt's response | The pushed prompt answers an error while the other still runs (an open permission request or question) |

One capability replaces the Codex-only reading of `steering` for input the
app composes: the adapter declares that it accepts input into a working
Turn *without cancelling tools*. The user's own steer and `send_message`
with `steer` can use the same capability later; that is a separate issue.

### The text the model receives

The T3 Code form already used by the delivery Turn, behind one fixed line
that says who speaks, so that no provider mistakes it for the user:

```
[ByteBite Code] A task you delegated has ended. This is not a message from the user. Go on with your work.
Delegated task <task id> (<title>) [<state>]:
<result, within 16,000 bytes with its siblings, else the read_session pointer>
```

A child's Request uses the built one-line notice behind the same first line.

### Waiting

- **In the Turn:** `task_wait` as built, with its cap raised from 50 s to
  what each provider was measured to hold: Codex 280 s (its default is
  300 s; the app may set `tool_timeout_sec`), Claude Code 240 s with
  `MCP_TOOL_TIMEOUT` set by the adapter, Antigravity 170 s (its limit is
  3 minutes), OpenCode 240 s (held in probe `w1`). While blocked it spends nothing;
  each return costs one model step. This revises D-72's uniform bound
  ([decision 3](#the-owners-decisions)).
- **Parked:** the agent ends its Turn. The parent's runtime idles, no
  tokens are spent, the parent shows the background mark (built), and the
  delivery Turn wakes it (built). `delegate`'s reply says so in one
  sentence: "Keep working and the result will reach you; call task_wait if
  you need it now; or end your Turn and you will be woken."
- **No sleep, no polling:** `task_status` on a running task keeps
  answering, but its `next` says the result will arrive.

### Once

Delivery states today: `pending`, queued in an entry, then `delivered`,
`acknowledged` or `disposed`. The push adds one state and three rules.

1. **Claim before the write.** Under the engine lock the delivery becomes
   `pushing` with the push's message id, and only then the adapter writes.
   `task_wait` and `task_status` return a `pushing` result as "being
   delivered", never its text, so one Turn never holds it twice. A wait
   that already covers the task wins instead: nothing is pushed to a parent
   blocked on it (T3 Code's `settled_only`).
2. **Settle from the provider's answer.** Accepted commits `delivered` and
   writes the end line into the working Turn. Refused returns it to
   `pending`, and the queue takes it as today.
3. **One push at a time per Session**, as a Session keeps one steer today.
   Results that settle meanwhile ride together in the next push.
4. **Uncertain is repeated, labelled.** If the app dies between the write
   and the answer, the parent's Turn is interrupted by recovery anyway. The
   delivery is queued held, and its text carries "This may repeat a result
   you already received." No provider and not T3 Code offer better; the
   invariant becomes: never twice in one Turn, at most once more after a
   crash, and said so.

A child's Request follows the same rules with its existing receipt
(`child_request:` in `agent_requests`) as the claim.

### What the user sees in the parent's chat

Each state change of a child writes one line in the parent's Turn that is
working at that moment, in order with that Turn's other work, and the line
stays in its history:

| Event | Line | Today |
| --- | --- | --- |
| Started | The child's line: provider mark, title, live progress | Built |
| Asked | "`<title>` asked a question" or "asked for approval", at the moment it asks, with the dock card as today | Only as the opening of a later notice Turn |
| Answered | The line updates to who answered: you or the agent | Not shown |
| Ended, pushed or read in the Turn | The end line (title and how it ended) inside the working Turn where the agent received it | Only as the opening of a delivery Turn |
| Ended, parent idle | The delivery Turn opens with the end lines | Built |

When no Turn is working, the line goes below the last Turn, as a running
child does today. These are visible changes on an approved composite and
need variants and the owner's look.

Decided on 2026-12-08: of three variants the owner chose the third, a line
only for what the agent received (a report on one line, and the end line),
in the work where it received it; asked and answered leave no line beside
the child's row and its card. The
[spec](../specs/session-delegation.md#how-a-child-appears-in-the-parent-chat)
holds it as built.

## Proposed revision of the session delegation spec

An outline for the lead; nothing in the spec was edited.

- **Result delivery.** Replace the three routes with the
  [one rule](#one-rule): read, pushed, pointed at, queued, disposed. Move
  "Steered (not built)" from Codex-only to every provider with the
  capability. Add the `pushing` state, the claim-before-write rule and the
  uncertain rule. Drop the open-`wait` condition's wording in favour of
  "a wait covering the task wins".
- **Telling the parent's agent its child asks.** Replace "never steered,
  also on Codex" with the same rule. Keep the receipt, the drop rules and
  what the reader sees.
- **`task_wait`.** The per-provider cap; the reply for a `pushing` result.
- **`delegate`.** The `next` sentence naming the three ways.
- **Every tool reply.** A `pending` list (task id and state, no result)
  when the caller has unread ended tasks or unanswered child Requests.
- **How a child appears in the parent chat.** The line per event, in the
  working Turn.
- **What each provider can and cannot do.** The corrected table: the push
  row per provider with its probe, the longest call per provider.
- **Failure modes.** "Steer acknowledgement lost" becomes the uncertain
  rule; add "push refused", "Turn ended before the push was read".
- **Invariants.** "Each settled task ends its delivery exactly once"
  becomes: once in normal running, never twice in one Turn, at most one
  labelled repeat after a crash between a push and its answer.
- **Provider specs.** Claude Code, Antigravity and OpenCode: the steering
  row and its basis. D-72: the wait bound.

## Probes

Run before the slice they gate. None changes the app.

| Probe | Question | State |
| --- | --- | --- |
| `c1`, `o1`, `o2`, `k2`, `a1` | A push during a running shell command, per provider | Done, above |
| `c2`, `w1` | A push to a parent blocked in an MCP call; OpenCode's longest call | Done |
| `k3` | The real result and question texts on Claude Code | Done |
| `c3`, `o3`, `k4a`, `k4b` | `thread/inject_items`; a push during the final answer on OpenCode and Claude Code; `cancel_async_message` | Done |
| `c5s`, `c5i`, `c6` | `turn/steer` against `thread/inject_items` while the model writes | Done: move the push to `inject_items` |
| instructions | MCP `instructions` and Antigravity's `systemPrompt.append` reach the model | Done |
| C7 (Codex) | `inject_items` as the Turn ends: the order of its answer and `turn/completed` | Done: the fourth round |
| I2 (all four) | The awareness text's cost per Turn, and that it changes a child's and a parent's behaviour as meant | Cost done on Codex: a 63-word text added 58 input tokens to the first request (17,441 to 17,499), cached after it. Behaviour: one simple task showed no difference; to be judged in the live case |
| O4 (OpenCode) | A cancelled prompt with a steer pending | Open |
| K5 (Claude Code) | The leftover steer's own Turn adopted as the delivery Turn, through the adapter | Done: the adapter keeps the same Turn open through it, on the scripted peer and live (the sixth round) |
| K6 (Claude Code) | A tool call longer than 60 s with `MCP_TOOL_TIMEOUT` set through `--settings` | Done: a 90 s call returned its result (93.8 s Turn) |
| A2 (Antigravity) | A push during an open permission request, during a subagent, and at the Turn's end | Done: the eighth round |
| R1 (all four) | Each push repeated: one run per provider is all there is | Open; with each adapter's live case |
| L1 (all four) | A native child's start and first-request cost, against the figures above | Codex done (the fifth round): the app's child starts about 4 s slower; the others open |
| P3 (plan) | The context cost of the eleven tool definitions per provider | Claude Code done (the seventh round): 2,030 tokens loaded, none while deferred; Codex and OpenCode defer them always |

## Slices

1. **The probes above**, results into this document.
2. **Engine: the push.** Built on 2026-12-08 (`delivery_push.rs`; the
   [spec](../specs/session-delegation.md#result-delivery) holds it as
   built); checked on the engine with a real store and a scripted peer,
   and live on the real Codex through the engine, with no app window (the
   fifth round). As planned: The capability, the `pushing` state, the claim and
   settle rules, the race with `task_wait`, restart. Codex first, since its
   steer path exists (the plan's slice 6). Checked on the engine with a
   real store and the scripted Codex peer, then one live case.
3. **OpenCode adapter:** `_session/steering`. Built on 2026-12-08, checked
   on the scripted peer and live through the adapter (the sixth round).
4. **Claude Code adapter:** built on 2026-12-08, checked on the scripted
   peer and live through the adapter (the sixth round). A steer still waiting at the
   Turn's result is read next in the same Turn (probe K5): Claude starts
   it at once, the adapter reports it applied and keeps the Turn open to
   that turn's result, adding the usage of both. The withdrawal remains
   for a failed or stopped Turn and for a steer Claude does not start
   within 5 s. As planned: the `next` frame, `--replay-user-messages` or
   the lifecycle alone as its acknowledgement, after K4.
5. **Antigravity adapter:** built on 2026-12-08, checked on the scripted
   peer and live through the adapter (the eighth round): the second prompt,
   the hand-over at the earlier prompt's `end_turn`, a refusal that leaves
   the Turn as it was, the Turn ending with the last prompt's response and
   the usage of its prompts added.
6. **A child's Request pushed** by the same route: built on 2026-12-08,
   checked on the engine with a real store and live on Codex, Claude Code
   and Antigravity parents (the ninth round).
7. **The chat lines:** built on 2026-12-08 after the owner's choice of
   variant C (lines only for what the agent received); checked on the real
   mapping with the scripted connection, the native comparison still open.
8. **Waiting:** built on 2026-12-08, the `pending` list on every reply
   included (what a push could not carry is named in the next tool reply
   and `task_wait` returns it at once): the call length per provider (Codex 280 s, Claude Code
   240 s, OpenCode 240 s, Antigravity 170 s), `delegate` with `wait`,
   `task_wait` with `all`, a pushed result shortened to its head and tail,
   and a task's result returned whole to the agent that asks for it. The
   rules are in the
   [spec](../specs/session-delegation.md#tools-for-delegation-and-messages).
9. **Start latency**, only if L1 shows a child starts noticeably slower
   than a native one.

## Further steps the owner accepted

Accepted by the owner on 2026-12-08 ("all fine"), to be built after the
push; each follows from a child being a full Session and from the
comparison above. Each gets its rules in the spec with its slice.

- **A foreground `delegate`.** Built: `wait: true`. `delegate` then
  `task_wait` costs the parent
  two model steps where a native foreground subagent costs one. A `wait`
  argument that holds the call up to the provider's cap and returns the
  result when the child ends in time saves a step for short tasks (T3
  Code's `mode: "wait"`). Several children still take `delegate` without
  it and one `task_wait` with `all`: a provider that runs tool calls one
  at a time would run waiting calls in turn.
- **What a timed-out wait says.** Built: every running entry of
  `task_wait` and `task_status` carries `activity`, the work the child
  shows now, and `idle_seconds`, so the parent can tell a working child
  from a stuck one without `read_session`.
- **Reusing a child.** Built: a `send_message` to one's own child whose
  task ended starts a new task on that child Session and returns its
  `task_id`; the child keeps its context, which is cheaper than briefing a
  new one, and `delegate`'s and `send_message`'s texts say so. A message
  queued behind a running child's Turn now belongs to its task: the task
  ends with the reply to it (before, it ended with the Turn before and the
  queued message's reply reached nobody).
- **A child that reports on the way.** Built: a child's `send_message`
  to `parent` reaches its parent's provider as the app's text naming the
  task, steered into the working Turn by the same push or opening a Turn,
  and the call does not wait for the parent to read it (the tenth round).
  It gives progress no native flow offers. A child at a narrower
  permission level than its parent may send it too (owner, 2026-12-08);
  the ceiling holds for every other target.
- **Results by size.** Built: a result over 4,000 bytes is pushed as its
  first 3,000 and last 1,000 bytes around a line that names what was left
  out, and `task_status` returns the whole of it.

## The owner's decisions

Accepted on 2026-12-08 and recorded as
[D-79](../decisions.md#d-79-a-childs-events-are-pushed-into-the-parents-working-turn).
The owner's goal for the flow: communication with a child on another
provider is at least as efficient and performant as Claude Code's or
Codex's with their own subagents. A child being a full Session, not a
subagent-only object, is what later work on children builds on.

1. **Live probes on Claude Code and Antigravity:** allowed; both passed
   (`k2`, `a1`).
2. **How a pushed result looks:** to the model a marked message that is not
   the user's; in the chat the child's end line inside the working Turn,
   with no message bubble.
3. **The wait's length:** per provider up to about four minutes, in place
   of D-72's 50 s everywhere.
4. **A child's Request is pushed into the working Turn**, replacing the
   answer of 2026-12-08 ("never steered").
5. **One fixed line before a child's brief** tells it that another agent
   reads its final message as the report.
6. **Claude Code's pushed message stays marked synthetic**; a child's
   question is worded so that answering it is the agent's own task, and
   probe `k3` showed the question is read and weighed; the agent left it to the user when it had no basis.
7. **After a crash between a push and its answer** the result is repeated
   once, labelled.

## Could not be established

- Which multi-agent generation a stock Codex 0.172 uses.
- How any push behaves under repetition: each was run once.
- Whether Claude Code's `Yield` tool is available in `-p`.
- A native child's start time and first-request cost, for comparison.
- Why the last request of a Codex Turn read nothing from the cache.
- Orca: not checked out here.
- Antigravity's push on agy 1.5.20 to 1.5.24, which the adapter also
  accepts: only 1.5.25 was run.
