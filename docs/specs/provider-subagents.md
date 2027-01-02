# Provider-native subagents

Status: agreed

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/orchestration-v2/{SubagentProjection.test,NativeChildWorkQuery}.ts`, `apps/server/src/orchestration-v2/Adapters/{CodexAdapterV2,ClaudeAdapterV2,AntigravityAdapterV2}.ts`, `apps/server/src/provider/acp/AntigravityProtocol.ts`, `packages/client-runtime/src/state/{subagentDisplay,threadExecution}.ts` and `apps/web/src/components/chat/{V2LifecycleRow,TimelineV2EventRow,ProviderSubagentBar,ChildThreadApprovals,NativeChildWorkDialog}.tsx`. Provider evidence: [provider subagents findings](../reference/m2-provider-subagents-findings.md), live Turns on Codex 0.172.0, Claude Code 2.1.330 and agy 1.5.24.

## Purpose

GEN-68 (O13): when a provider starts subagents of its own, the user follows
each one, its work and its progress, inside the parent Session's conversation,
live and in saved history. The provider runs and ends the child; the app
observes, attributes and records it. A child never settles its parent's Turn.

The same child entry later presents a delegated task the app launches on any
provider ([session delegation](session-delegation.md), GEN-69). This spec
defines the entry and its provider-native sources; GEN-69 adds the delegated
source, its Session and its result delivery.

GEN-399 keeps provider-native children under their provider's own policy.
In Ask, adapters decline identifiable child permission escalations without
opening a user card. Native Auto may still ask the user. Questions follow
their own response path. App-delegated Sessions have a separate
[permission ceiling](session-delegation.md#permissions-and-ceilings).

## Entities

| Entity | Identity, owner and fields |
| --- | --- |
| Child | One subagent as the parent Session records it. App id, owning Session, originating Turn and the position of the launching Item in it, first-seen order among its siblings, and the parent child when it was launched by another child. Origin: `provider` (this spec) or `delegated` (GEN-69). The provider reference and the runtime generation it is valid for (below). Title, role, brief, model, latest progress, result, failure reason, usage, start and end times, each only when the provider reported it. Whether it runs in the background. A state. The set of facts its provider cannot report, so the conversation can say so. |
| Child activity | The child's own Items: its messages, reasoning, tool calls and file changes, with the Item kinds the parent uses. Each carries the child's id, is ordered within the child by arrival, and belongs to the parent Session's history under the originating Turn. Child activity is never part of the parent's reply. |
| Child Request | An approval or question the child waits on. It is a Request of the parent Session with the child's id, answered through the provider's own request identity as any Request is. |

A child is durable from the moment it is recognized. It survives a restart as a
record and its activity as saved history, never as running work.

Provider reference per provider:

| Provider | Reference | Linked to its parent by |
| --- | --- | --- |
| Codex | The child's thread id. | A `subAgentActivity` Item with `kind: "started"` on the parent's thread naming `agentThreadId`, or a `collabAgentToolCall` with `tool: "spawnAgent"` naming it in `receiverThreadIds`. One spawn with two receivers makes two children. |
| Claude Code | The launching `Agent` call's tool-use id, and the `task_id` that `system/task_started` binds to it. | `task_started` with that `tool_use_id`, or a frame whose `parent_tool_use_id` names a known launching call. A `task_started` for shell work (`local_bash`) is a background task, not a child. |
| Antigravity | The `invoke_subagent` tool call's id, and the prefix before `:` in the `toolCallId` of the child's own calls. | The `invoke_subagent` call on the parent's session. See [open question 4](#open-questions) for matching prefixes to launches. |
| OpenCode | The child's session id (`childSessionId`), also the prefix before `:` in its calls' ids. | Its `opencode/session/child_update` reports, which name the root and the parent session ([OpenCode](opencode.md#subagents)). |

Child states:

| State | Meaning |
| --- | --- |
| running | The provider reports work, or the child was recognized and has not ended. |
| waiting | Running with at least one pending child Request. |
| completed | The provider reported success. |
| failed | The provider reported an error; the failure reason is kept when given. |
| stopped | Interrupted, cancelled or shut down, by the user or the provider. |
| ended | The provider gives no outcome and the child can no longer be working (Antigravity, after its Turn settles). The outcome is unavailable. |
| unknown | Observation ended without an outcome: the runtime died, the app restarted or quit, a stale generation was fenced, or the parent Turn settled while a child not running in the background never reported its end. The last observation is kept. |

Completed, failed, stopped, ended and unknown are terminal.

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| (none) | Linking evidence for an unknown reference | Record one child under the originating Turn at the launching Item's position, after its existing siblings. The launching call is presented as the child, not also as an ordinary tool Item. A first observation that is already terminal records the child terminal. |
| running or waiting | Progress, a child Item or a status the provider reports | Update the child in place. Keep fields an update omits. |
| running | A child Request arrives | Waiting. Answering or expiring the last pending one returns it to running. |
| running or waiting | The provider reports completion, failure or stopping | Record the terminal state, result or reason and end time. The parent Turn is unchanged and keeps waiting for its own terminal signal. |
| running or waiting | The parent Turn settles while the provider still reports the child working | The child stays running, marked as background. Its later evidence is routed by its reference to its original Turn (D-64). While it runs it keeps the runtime as a background task does (below). |
| running or waiting, background | It ends | Record the outcome as above. A provider-origin Turn the provider starts because of it begins with the child's end line in place of a user message ([runtime lifetime](provider-runtime-lifetime.md)). |
| terminal (not unknown) | The provider starts new work on the same reference: a Codex `sendInput`, `resumeAgent` or `followupTask` that starts a new child Turn, or a Claude `task_started` for a known task | The child returns to running in place, with its earlier activity and result kept above the new work. Any other late frame, progress or status cannot reopen a terminal child. |
| running or waiting | The parent's Stop | Stop interrupts the parent's active Turn as today. Codex: the app also interrupts each running child of that Turn, including a child Turn that starts after the Stop. Claude Code: foreground children end with the parent's Turn as the provider reports; a background child keeps running until it ends (D-64); the app has no separate Stop for it (owner, 2026-12-06). Antigravity: the cancel reaches the parent session the child shares. OpenCode: its cancel ends the parent's prompt and not its children (observed with 2.4.5), so a Stop while a child is open closes the `opencode acp` process instead: each open child shows stopped and the next Turn reloads the conversation (D-76). Each child shows stopped only when the provider confirms it, unknown if the Turn settles without a word. |
| running or waiting | The runtime ends, the generation is fenced, or the app quits | Unknown. Pending child Requests expire as today. |
| any | Restart | Restore children and activity from history. Children recorded running or waiting become unknown before any work is admitted. Nothing is resumed for them. |

**Parent Turn completion.** Only the parent's own terminal signal settles the
parent's Turn: Codex `turn/completed` on the parent's thread, Claude Code the
`result` frame of the root conversation, Antigravity the response to the
parent's prompt. A child's `turn/completed`, `task_updated`,
`task_notification`, completed `invoke_subagent` call or failure never
completes, fails or interrupts the parent Turn and never answers a sibling's
Request.

**A background child keeps the runtime as a background task does.** A Claude
Code child launched in the background, or any child still working when its Turn
settles, is carried by a background task of kind `agent` for as long as it
runs: it pins the runtime, holds queued messages that need a new runtime, and
gives the sidebar row and the Session popover's trigger their working ring
([runtime lifetime](provider-runtime-lifetime.md)). The app shows it only as
its child, never as a background task row, end line or popover entry, and
offers no Stop of its own (owner decisions below).

### Per provider

**Codex.** The shared reader routes a notification or server request whose
thread id is a linked child to that child; a thread id that belongs to no
Session and no child is still ignored or refused as today
([Codex](codex.md)). When the same thread starts another Turn, notifications bearing a retired Turn ID cannot replace the running child, add its old Items or start nested children under it. Stop still targets the current Turn. The child's `turn/started` (whose `rootTurnId` names the
parent Turn), its Items and its `turn/completed` become child activity. Status
comes from `subAgentActivity` (`completed`, `interrupted`) and from
`agentsStates` in any `collabAgentToolCall`: `pendingInit` and `running` are
running, `completed` is completed, `errored` and `notFound` are failed,
`interrupted` and `shutdown` are stopped; a state's `message` becomes the
result. A child whose own Turn completed with no state reported is completed.
Title: the last segment of `agentPath` in title case (`/root/ping` is "Ping"),
else "Subagent". The brief comes from `spawnAgent`. A started
`subAgentActivity` can report the child's resolved model and reasoning effort.
For each missing field, use the value requested on that child's spawn if available. A `wait`, `sendInput`, `closeAgent` or other collaboration call
updates the children it names and is an ordinary activity of the parent.
A child's `item/commandExecution/requestApproval` (or any request carrying the
child's thread id) is a child Request; the answer goes back on its request id.

**Claude Code.** Child frames carry `parent_tool_use_id` naming the launching
call: the child's prompt, its tool calls and results and, because the adapter
passes `--forward-subagent-text`, its own text. They become child activity and
never append to the parent's reply; siblings with the same block indexes keep
separate text and tool output. Title from `task_started`'s `description`, role
from `subagent_type`, brief from the launching call's prompt, model from its
input when given. `task_progress` updates progress (`description` or
`last_tool_name`) and usage. `task_updated` with a terminal status and
`task_notification` (`completed`, `failed`, `stopped`, with `summary` as the
result) settle the child; the launching call's tool result alone settles it
only when the launch was not backgrounded. With `is_backgrounded` the launch
returns at once; the parent Turn's `result` may arrive while the child runs,
and the child's later frames, its notification and the provider-origin Turn
that follows are routed as above. A `can_use_tool` control request whose
`agent_id` is the child's `task_id` is a child Request. A child launched from
inside a child belongs to the child that launched it.

**Antigravity.** `invoke_subagent` with `rawInput {Prompt, Role, TypeName}`
records the child: title from `Role`, else `TypeName`, else "Subagent"; brief
from `Prompt`. The call completes before the child works, so its completion is
not the child's. A returned `conversationId` identifies the prefix of the
child's calls even if several launches complete together. A successful
parent `manage_subagents` call with `Action: kill_all` stops all children
still running in this Turn immediately. A pending or failed call changes
nothing. Other running children end when the parent Turn settles. A failed `invoke_subagent` makes it failed with the call's output as the
reason. Tool calls whose `toolCallId` carries the child's prefix are child
activity, and a `session/request_permission` with such a call id is a child
Request. The child's text, outcome, result and model are unavailable.

**OpenCode.** With the client's opt-in at `initialize`, every child reports
through `opencode/session/child_update`: `created`, `running`, `completed`,
`interrupted` (stopped) or `failed` (with an error), and its own message,
thought and tool call updates, which become child activity and never join the
parent's reply. The `subagent` tool call that starts it is the child: title
from the child's title (the call's `description`), role from `agent`, brief
from `prompt`, model when the call names one. A child's request comes on the
conversation with the child's `_meta` and prefixed call id and is a child
Request. OpenCode runs every child in the background: the parent's prompt
ends while it works, so a child still working when its Turn settles stays
running as background work, carried by a background task of kind `agent` that
holds its runtime, and reports between Turns through the runtime's
background channel; its requests then are refused, as above. Stopping that
task closes the process and stops every open child (D-76). A child of a
child names its parent child.

### What each provider cannot report

The conversation shows a fact only when the provider reported it. Where a
provider cannot report one, the child keeps it unavailable and says so once in
its detail; the app never derives it from a title, a guess or a private file.

| Fact | Codex | Claude Code | Antigravity | OpenCode |
| --- | --- | --- | --- | --- |
| Brief | Unavailable when only `subAgentActivity` arrives | Reported | Reported | Reported |
| Model | Unavailable unless the spawn names it | Unavailable unless the launch names it | Unavailable | Unavailable unless the launch names it |
| Child's text | Reported | Reported with `--forward-subagent-text` | Unavailable | Reported |
| Progress while running | Child Items | `task_progress` and child frames | Prefixed tool calls only | Child Items |
| Outcome and result | Reported | Reported | Unavailable; ended with its Turn | Outcome reported; no result apart from its last reply |
| Usage | Unavailable | Reported in `task_notification` | Unavailable | Unavailable |
| Foreground or background | Not reported; observed by whether it outlives the Turn | `is_backgrounded`, chosen by the model | Not reported | Always background (observed with 2.4.5) |

## Commands and events

- The engine reports a child as an entity update (recognized, changed,
  terminal) with its Session, Turn, order and fields, and child activity
  through the existing Item updates with the child's id. Requests carry the
  child's id when they belong to one.
- Reading history returns a Turn's children with its other Items, within the
  same bounded pages ([paged history](paged-history.md)). A child's own
  activity is read by the child (`read_subagent_activity`), never in its
  Turn's pages, and the Session's children across all its Turns, loaded or
  not, by `read_session_subagents` (GEN-308).
- Answering a child Request uses the existing answer command; the response
  goes to the provider's original request identity.
- Stop of the parent addresses the parent's Turn as above. A child has no
  Stop of its own in the app (owner, 2026-12-06).
- The child's id, state and fields are contract types in the engine; their
  TypeScript types are generated. Adapters report provider facts through the
  provider interface; the engine owns ids, order and persistence and depends
  on no adapter, host or UI type.

**What the user sees** ([design](#presentation)): each child is one row
in the parent's Turn where it was launched, with its title and, while it runs, what it
does now, then its outcome and time;
it opens in the side panel's Subagents tab to the brief, any result or
failure, its activity and what its provider cannot report. A child's Request
appears in the composer's place with the shared card, its title naming the
child, and the Session counts as waiting for the user. The row stays in view
when its Turn folds, whether the child still runs or ended, and the Session
shows Working until they all end.

**While the agent only waits** (owner, 2027-01-02). When the working Turn's
agent is held by a wait for its subagents (Codex's `wait`, or the app's
`task_wait` or a waiting `delegate`) and does nothing else, its work so far
folds under "Worked for … · waiting for subagents" with its last words and the
subagents below. The Turn stays open: Stop and the queue work as before. What
the agent does afterwards stands below them under its own "Working for …". The
Turn's end folds everything under its one line. The engine says when this is
so in the Session summary's live `subagentWait`; it is never saved, so history
has one Turn. A wait that ran out of time counts as waiting until the agent
does other work. A wait call has no row of its own unless it failed.

## Invariants

- One spawn with two Codex receivers yields two children; a later `wait` or
  `sendInput` on a receiver updates the same child.
- Interleaved Claude Code siblings with identical block indexes keep separate
  text and tool output, and no child text appears in the parent's reply.
- A child's completion, failure or Stop never changes the parent Turn's state;
  the parent Turn settles only on its own terminal signal.
- A child Request is answered on its own request identity and cannot answer
  the parent's or a sibling's Request.
- Duplicate final frames, or the streamed and completed forms of one Item,
  yield one result. Late progress cannot regress or reopen a terminal child;
  only new work on the same reference reopens it.
- A background child's events after its Turn settled update that child in its
  original Turn and never the active Turn.
- An event whose thread id or prefix matches no known child creates no child
  by title and changes no Turn.
- After a restart, history shows the same children in the same order with the
  same outcomes; a child that was running shows unknown.
- A fact a provider did not report is absent from the child, never filled from
  another field.

## Failure modes

Unattributed child-looking events stay out of every child and Turn. A progress
frame without an identity cannot create a child. A child event from a stale
runtime generation is fenced. A malformed child Item becomes a notice on the
child, not on the parent's reply. Runtime death makes running children unknown
and expires their Requests. A child that never reports an end while the
runtime lives stays running; Antigravity children end with their Turn, and
when that Turn is stopped or fails their end is unknown.

## Implementation notes

What the build (GEN-68) does where the rules above leave a choice:

- A child's Request is answered through the runtime's running Turn, whichever
  Turn launched the child. With no Turn running, a background child's Request
  is refused, as any request between Turns is today; it has no answer path.
- A child's own text never becomes its Turn's final reply: the reply is the
  parent's last completed message.
- Claude Code: a child's frames between Turns become its activity through the
  runtime's background channel. The background task of a backgrounded child
  links to the child's entry, so the app shows the child once: never as a
  background task row, end line or popover entry.
- Codex: a child thread is linked when `spawnAgent` or `subAgentActivity`
  names it, in the turn reader and in the shared host. A child's
  `requestUserInput` and MCP elicitation are refused, as before, because the
  question path answers only the parent's thread; its command and file
  approvals are child Requests. Codex children report only while their
  parent's Turn runs; their events after it settles are not routed.
- Antigravity: one `invoke_subagent` may launch several children
  (`rawInput.Subagents`); each is its own child. Prefixed calls are matched as
  [open question 4](#open-questions) recommends, and only in a Turn that
  launched a child.
- A Turn that settles leaves its children that the provider runs in the
  background (Claude `run_in_background` or `is_backgrounded`) running; any
  other child still running becomes unknown, since no provider reports a
  foreground child's end after its Turn.
- Progress and usage ticks are live only and never written; the rest of a
  child is history. A late report of the same end fills a result or failure
  the end left out and gives the final usage (Claude reports `task_updated`
  before the `task_notification` that carries the summary and usage; Codex's
  `wait` reports a result after the child's own Turn ended). A different end
  changes nothing, and an unknown child is never reopened.
- A child reference from an earlier Turn that starts running again without
  new work names another child in the active Turn (Antigravity prefixes can
  repeat across Turns). New work on it (`reopen`) reopens it in place and clears the prior result, progress and failure.
- A child's Items need their own references: unreferenced text from a child
  is refused, and a provider reference containing the separator U+001F is
  refused. Names, roles, models and progress are one plain line; briefs,
  results and failures keep line breaks. Control and hidden format characters
  (bidirectional controls, zero-width marks) are removed from both.
- A child's Request still open when its parent's Turn ends is refused at the
  provider: Claude denies it, Codex declines it, so a child never waits on a
  Request no one can answer. A child's malformed message or unsupported
  request is refused and noted on the child; the parent's Turn goes on.
- Claude Code: a frame naming a launch this runtime never saw reaches no
  child and no Turn. A background child's stream that started in an earlier
  Turn is skipped until its next message starts. `--forward-subagent-text`
  shipped in 2.1.211, below the supported floor 2.1.311, so it needs no gate.
- Codex: a child's own Turn starting is followed, so Stop interrupts it and
  new work (`sendInput`, `resumeAgent`, `followupTask`) reopens a settled
  child. A child's own collaboration calls are its activity. On the shared
  host, a child thread closing ends only its link, and a child is linked to
  one attachment for one parent Turn.
- Antigravity: a failed launch claims no prefix, a child's call does not end
  the parent's streaming message, and a launch carrying a child's prefix is
  that child's child.
- History (schema 14): child activity names its `subagent` Item in an indexed
  column, saved Requests keep the child's id and name, and a Session's
  children read across all its Turns in launch order as one paged
  collection. A Turn's own pages and counts leave its children's work out,
  through an index of the Turn's own Items, so a long child never slows or
  inflates them. Large briefs and results stay inline in the child's header:
  writes happen only on real changes, and paging their text is left to the
  detail view if it is ever needed.

## Presentation

Composites: `components/session-timeline/child-work-row.tsx` (compact timeline
row and group) and `components/session-timeline/child-work-panel.tsx` (right
side-panel detail tab), with view, wording, samples and fixture
`session-timeline/child-work` (redesigned under
[GEN-308](https://linear.app/gencberke/issue/GEN-308)). The approved style guide
governs appearance; the owner settled the flow on 2026-12-06:

- **Compact timeline row, dedicated `Subagents` tab in the right side panel:**
  In the parent Turn, a subagent appears as one quiet row (like a tool call
  showing the agent was launched). It does not expand inline with brief, work,
  or result in the chat timeline. The right side panel (`PanelTabs`, alongside
  Changes and Files) has a single **`Subagents`** tab. The Session popover
  shows live counts and opens this tab. Chat rows show the reported role when
  present and the title on one line of fixed height (owner, 2027-01-02). A running
  child adds its current activity; one that waits, is being stopped or has
  reported nothing adds its state; a settled one adds its outcome and duration.
  Clicking a chat row opens the child's full detail directly.
- **Composer notch** (owner, 2027-01-02): `components/composer/subagent-notch.tsx` stands on the
  composer's top left corner with the stacked marks of the children at work and one badge:
  approval, answer, running, failed, another ending, then done. The tooltip names each child and its state.
  It opens the Subagents tab. A child that ends stays on it until the user opens that
  tab or their next message starts a Turn. This memory lasts for the app run. If the
  list cannot be read, the notch says so and keeps the last known children.
- **Task names (GEN-319):** The [agent introduction](session-delegation.md#what-an-agent-is-told-about-where-it-runs)
  asks for a short task name. For a single-word native name, chat and panel
  may use a short opening line or sentence of the brief that starts with
  that name, or a marked task heading. Preserve the name alongside a different
  heading unless it is the generic Subagent label. Keep delegated titles,
  saved history and request attribution unchanged. No extra model call.
- **Panel list (2026-12-23, option B, GEN-319):** Show counts above one list.
  Waiting children come first, followed by running and then settled children,
  in launch order within each set. Show the state badge, title and available
  duration. Under the title, show the child's model or, when missing, its
  provider. Never infer the model from the task name or parent. Follow with
  the reported effort unless a collapsed row has a request, stop status or
  progress to show instead. Toggle one inline report at a time without reading activity.
  It identifies the provider and state and shows the available excerpt.
  `View activity` opens the detail. Back returns to the list and preserves
  the open report when it is still present.
- **Current activity in chat** (owner, 2027-01-02): the latest tool call, or the latest
  completed message before any. A delegated child's command still arrives wrapped in its shell, so
  the message shows instead until the engine sends the command alone.
- **Preview content in the panel:** A running child shows its last
  completed, nonempty assistant message for this task, or the labeled brief
  until one arrives. Tool activity, reasoning and streaming fragments never
  replace it. A settled child shows its failure, result or known outcome.
  A successful child with no separate result keeps its last message. These excerpts come
  from the listed child entry, including when a delegated Session has worked
  on more than one task. The pinned detail header places the child's catalog
  name and effort under its title. Missing settings are identified in the
  tooltip and accessible labels. If both are missing it reads "Not reported".
- **Wiring (GEN-308):** `screens/subagent-lines.tsx` maps a Turn's children to
  lines. `HistoryLaunches` shows them in place of folded work from the Turn's
  `launches` collection, in the groups its work showed. An older paired computer
  counts no launches, so there only the running children stay;
  `screens/subagents-pane.tsx` maps the Session's children (read once for the
  Session) to the tab, and only the open child reads its activity, page by
  page. A running child's elapsed time is its own ticking label; a line, its
  Turn and the timeline do not render with the clock. A child's question card,
  its awaiting line and its saved receipt name the child.
- **Long Sessions (GEN-312):** The shared list and its counts cover at most
  500 resident children. Even on a fresh visit, take running children first,
  then the newest settled children that fit. Preserve launch order within each set in the panel.
  The list has its own cursor scope. It does not restrict the separate detail
  read. Merge live reports while still paging. Advance from the last source
  cursor even if a newly settled child displaced a running one. Stop requesting
  pages after reading 500 rows plus one replacement per settlement observed
  during the walk, with at most 500 replacements. After filling, the list still takes new launches and
  reactivations, retiring the oldest settled entries first. If all 500 run,
  the oldest gives way. A line outside this window opens its own detail by
  id, even if a list page is still loading or failed. Keep Back available
  through loading, failure and Retry. When the focused detail Retry disappears,
  focus moves to Back as loading begins. Back restores focus to the opening
  row or, if it has left the list, the first visible one. An empty failed
  list focuses Retry. A keyboard retry on the first or a later page returns
  focus to a visible row unless the reader moved it elsewhere.
  A late reply cannot replace a newer selection. This read retains just
  that child until the reader leaves it, without displacing rows in the
  shared list.
- **Always presented as subagent work:** Even when a provider or backend tracks
  a long-running/detached subagent as a background task, the UI presents it as
  subagent work (never as a generic background task).
- **Four visible states:** `running`, `waiting` (awaiting approval or answer),
  `done`, and `failed`. Other endings keep a neutral ring and their own words (owner,
  2027-01-02): `stopped`, `outcome not reported` and `outcome unknown`. The
  right side-panel detail explains them.
- **Unified icon language:** Each subagent, and a group's header, uses its
  provider's full-size monochrome harness mark (`ProviderMark`) on the leading
  side (`RobotIcon` only where a provider has no mark), with a small state
  badge at the bottom-right corner, cut out of the mark (`badge-cutout`) so it
  reads on translucent surfaces. Use the Session rings for running, background,
  approval, answer, completed and failed states. A neutral empty ring identifies
  a child that stopped, ended unreported or was lost. In the chat a background child uses
  the running badge.

### Owner decisions (2026-12-06, GEN-308)

- **Badge colors:** the green dot is for a completed child only. A stopped,
  ended-unreported or lost child has a neutral dot.
- **Group header mark:** a group's header carries its children's harness mark,
  not the robot glyph. Since 2026-12-09 (owner) it stacks one mark per child,
  up to five: the first child's in front with the group's state badge, each
  next one behind it with only its left edge showing (`stack-cutout`).
- **Line height** (owner, 2026-12-09; one line since 2027-01-02): a chat subagent row, a group's header and
  a child's end line are one step taller than a transcript line
  (`control-md`), so a child reads apart from the tool calls around it.
- **No separate Stop:** the owner asked to remove the separate Stop and make it
  work as in the providers' native agents. A subagent has no Stop in the timeline, the Subagents tab or the
  popover, background-carried children included; it stops through its parent's
  Stop, as in the providers' own apps. A Claude background child still running
  after its Turn has no direct control: it runs until it ends, unless a queued
  message that waits for the runtime's background tasks is sent with "Stop
  tasks and send" (which stops every background task of the Session), or the
  runtime ends (delete, quit). Archive does not end it: see below.
- **Popover trigger:** a subagent still running after its Turn lights the
  Session popover trigger's working ring and count, named as a subagent, as
  background tasks do, without being listed as a background task.

### Owner decision (2026-12-07, GEN-309)

- **Archive waits for subagents:** archive applies only to a Session that is
  not working. A Session with a subagent still running after its Turn is
  refused for manual archive ("This Session has a subagent running. Wait for
  it to finish, then archive.") and skipped by automatic archive; one waiting
  on a Request is refused as a pending Request. Nothing about archive ends a
  child ([archive](session-archive.md)).

## Differences from the reference

- T3 Code makes each provider-native child a child thread that opens as its
  own read-only conversation and appears in the thread tree. ByteBite Code keeps a
  provider-native child as a compact row in its parent's Turn and opens its
  detail in the right side panel, without making it a Session in the sidebar
  (decided by owner on 2026-12-06, GEN-308).
- T3 Code reads Claude workflow members from transcript files, Claude
  background output from a private output file and Antigravity child work
  from agy's session store. ByteBite Code uses only the provider streams
  (questions 2 and 3).
- The Agent Client Protocol's `subagent_update` is not covered: agy 1.5.24
  does not send it. OpenCode's own child-session updates are covered
  ([GEN-302](https://linear.app/gencberke/issue/GEN-302) slice 4b). T3 Code
  also shows the parent's run that OpenCode starts after a child ends; over
  ACP that run has no prompt and no end signal, so ByteBite Code does not show it
  ([OpenCode](opencode.md#subagents)).

## Open questions

Each is built as recommended unless the lead or owner decides otherwise.

1. **Right side-panel detail, not a child Session (decided, GEN-308).** T3 Code
   opens a child as its own conversation and lists it as a child thread. The
   owner chose a compact tool-like row in the parent Turn that opens the
   subagent's detail in the right side panel, without listing provider-native
   children as Sessions in the sidebar. A delegated child (GEN-69) uses the same
   row and adds an Open Session action in the panel.
2. **No Antigravity session-store reads.** T3 Code reads an Antigravity
   child's steps from agy's local store on demand. Recommendation: stream only.
   The child's tool calls and approvals already arrive on the parent, and a
   private store format can change with any agy release.
3. **No Claude transcript reads.** T3 Code infers Claude workflow progress
   from transcript files. Recommendation: stream only, for the same reason.
4. **Antigravity prefixes and launches.** Use the launch result's
   `conversationId` when present. Without that mapping, a
   prefix equal to a launch's call id, or the only unmatched launch of the
   Turn, gives the child its launch; otherwise the prefix becomes its own child
   titled "Subagent" with its brief unavailable. The December 15 provider
   record contained the ids. Their availability in live ACP updates is unverified.
5. **Antigravity outcome.** Apart from confirmed group stops, agy reports no individual end or result.
   Recommendation: show it running until the parent Turn settles, then ended
   with "outcome not reported", as T3 Code settles it idle with the Turn.
6. **Unprobed cases.** A Codex child that outlives its Turn, children that
   start children on Codex and Antigravity, and what a failed or individually stopped
   Antigravity child looks like were not observed. Nor were Claude's
   `--forward-subagent-text` frames, `agent_id` on a child's `can_use_tool`,
   or raw ACP frames for simultaneous Antigravity launches. The build follows the
   provider sections above and is proven only against scripted peers.
   Recommendation: apply the rules above, which follow T3 Code, and record the
   first observation in the findings before claiming them supported.

## Acceptance

Follow a child while its parent is working and reopen its details. Check that a child ending does not settle the parent and missing outcome data never implies success.
