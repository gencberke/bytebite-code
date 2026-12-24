# Local Session communication and delegated tasks

Status: agreed

See the [owner answers](#open-questions) of December 7–8 and the linked plan for the scope of the decisions.

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` (the checkout was at the pin on 2026-12-07), `docs/orchestration-v2/orchestrator-mcp-server.md`,
`apps/server/src/mcp/{OrchestratorMcpService,delegatedTaskModes,McpHttpServer}.ts`,
`apps/server/src/mcp/toolkits/{orchestrator,thread}/tools.ts`,
`packages/contracts/src/{orchestratorMcp,orchestrationV2}.ts`,
`apps/server/src/orchestration-v2/{Orchestrator,ThreadManagementService,ThreadDeletion,DelegatedTaskQuestionReactor,DelegatedCompletionDelivery.test,ThreadStop.test,ThreadLaunchService}.ts`,
`packages/provider-acp/src/server/adapter.ts`, `apps/server/src/telemetry/ProviderDimensions.ts`.
For the [agent endpoint](#agent-endpoint): `apps/server/src/mcp/{McpSessionRegistry,McpHttpServer,OrchestratorMcpService}.ts`,
`apps/server/src/orchestration-v2/{ProviderSessionManager,Adapters/CodexAdapterV2,Adapters/ClaudeAdapterV2}.ts`,
`packages/provider-acp/src/server/{adapter,clientPolicy}.ts`; probes in the
[agent interface findings](../reference/m2-agent-interface-findings.md).
Child presentation: [provider subagents](provider-subagents.md) and its
[findings](../reference/m2-provider-subagents-findings.md). Build plan:
[session delegation plan](../archive/session-delegation.md).

## Purpose

Three packages share this spec and the one endpoint every provider uses (D-72):

- [GEN-300](https://linear.app/gencberke/issue/GEN-300) (built): the
  [agent endpoint](#agent-endpoint), its credential and five tools.
- [GEN-69](https://linear.app/gencberke/issue/GEN-69) (O14): an agent hands a
  brief to a child Session on any provider and model, the user follows that
  child in the parent's conversation, and the result comes back to the
  parent's agent under the [delivery rules](#result-delivery). D-71 sets the goal: only the brief leaves the parent's
  context and only the result enters it; several children run at once; a
  child's approval shows in the parent's chat; no result is lost or delivered
  twice across a restart; Stop reaches the children.
- [GEN-301](https://linear.app/gencberke/issue/GEN-301) (R1): an agent starts
  an independent top-level Session (built as `start_session`), addresses any
  Session later and exchanges messages with it. There is no parent task and no
  result owed to anyone.

Not covered: a provider's own subagents ([provider subagents](provider-subagents.md),
GEN-68), whose child entry this spec reuses; fork ([session fork](session-fork.md));
agents started outside the app (X1 later); other machines (A6 cut); scheduled
tasks (X6 later).

## Sources and how they are marked

- **T3 Code** rules were read from source at the pin, never run. Where nothing
  else decides a behavior, T3 Code's is written here as the behavior (D-50),
  naming the file it comes from. Appearance never comes from T3 Code.
- **Built** starts from a source review of `d8f1201f` and includes later
  implementation notes. See the [provider table](#what-each-provider-can-and-cannot-do)
  for current capabilities.
- **Observed** lines come from the live probes in the findings.
- **Inferred** marks a conclusion drawn from reading that no source states.
- A rule that departs from T3 Code, or where T3 Code has no answer, was put
  to the owner; the [answers](#open-questions) of 2026-12-07 settle each, and
  the text names the answer it follows.

## What is built and what is missing

Built:

- The [agent endpoint](#agent-endpoint): one loopback MCP listener, a
  credential per attachment, the caller taken from the credential only, and
  `capabilities`, `start_session`, `read_session`, `wait`, `stop_session`.
  Calls to the app's own tools never create a Request; the endpoint holds each
  caller to its permission ceiling instead.
- Store schema 15: the table `agent_requests` (calling Session, `request_id`,
  input digest, first receipt), written in the transaction that creates the
  started Session and deleted with the calling Session; and
  `SessionSummary.created_by_session_id`, generated into TypeScript.
- `send_message` (GEN-301 slice 2): the tool and its receipts, with the
  sender recorded on the Item or queued entry; see the
  [as-built notes](#sendmessage) and the [current tools](#tools).
- Store schema 16 (GEN-69 slice 1): the table `delegated_tasks` (task ID,
  parent and child Session, each indexed, parent task, state, delivery
  state, the ID of the queued entry a delivery rides in, and the rest of the
  record as JSON), with no foreign key to either Session so that a deletion
  of either leaves it; and the contract fields of the
  [store section](#state-the-store-holds), generated into TypeScript. The
  UI uses `delegatedBy.parentSessionId` to identify the parent for notifications.
- `delegate` (GEN-69 slices 3 and 4): the task, child Session, first
  Turn, child entry and receipt in one transaction; see the
  [as-built notes](#delegate). Listed on the endpoint and in the adapters'
  tool names since slice 4.
- Settlement and result delivery (GEN-69 slice 4): a task settles from its
  child's last Turn and its child entry follows it. See [result delivery](#result-delivery)
  for acknowledgement, push, queue and restart behavior.
- The parent's Stop reaching its delegated tasks and their descendants
  (GEN-69 slice 5); see the [as-built notes](#delegated-task-lifecycle).
- A later task on the same child (GEN-69): the owning parent's message to
  its child whose task has settled starts a new task there, the child's
  conversation kept; see the [as-built notes](#sendmessage).
- The owner's answers of 2026-12-07 (GEN-69 slices 6 and 9, in part): the
  task tools `task_status` and `task_cancel`, with acknowledgement by
  `task_status` ([as built](#taskstatus-and-taskcancel)); depth 1 and
  eight running tasks per tree ([limits](#limits)); the archive blocker for
  running tasks and its two actions ([as built](#stop-quit-restart-archive-and-delete));
  no notification for a child's end and one, opening the parent, for its
  Request ([notifications](notifications.md)), except where no parent hears
  of the result: a child whose parent was archived or deleted, and a Turn
  the user's own message started in a child; a child cut by an unexpected
  restart settling interrupted, as after Quit. The archive dialog A, the
  owner's choice, with the waiting archive's line and its Cancel
  ([as built](#stop-quit-restart-archive-and-delete)).
- Store schema 14 (GEN-68): a child is a `subagent` Item under the Turn that
  launched it; its own activity Items carry `child_item_id`; a child's Request
  carries `child_item_id` and `child_title`; the reads
  `read_session_subagents` and `read_subagent_activity`. A child running after
  its Turn lights the Session popover and refuses archive (GEN-309).
- A precedent for delivering an outcome to an agent: a background task's end
  becomes a queued entry carrying `background_task_id`, a short notice as its
  visible text, and a provider prompt built at dispatch from the durable task
  record; a Stop or failure holds it with the rest of the queue (D-51).
- Only Codex declared `steering` at `d8f1201f`. All four adapters now declare
  it. [Provider and Turn restrictions](#what-each-provider-can-and-cannot-do)
  determine when a steer is available. A steer has a
  durable receipt: submitting, applied, rejected or uncertain
  ([steer](session-continuation.md#steer-an-active-turn)).
- `task_answer` (GEN-69, agreed by the owner on 2026-12-07): the parent's
  agent answers its task's open Requests, which `task_status` lists with
  what they ask, and allows an approval once only at full access outside
  Plan (owner's answer of 2026-12-08); see [as built](#taskanswer).
- The child in the parent's chat (GEN-69 slice 7): the entry's live
  progress, the child's open Requests counted on the parent, a delivery
  Turn recording its tasks, and the UI that shows them on the child-work
  composite, with Open Session; a delegated child is off the sidebar while
  its parent is active (D-77). See the [as-built notes](#how-a-child-appears-in-the-parent-chat).
- The parent's agent told when its child asks (GEN-69, the owner's answer
  of 2026-12-08): one notice per Request, the child as its sender, pushed
  into the parent's working Turn with the Request itself (D-79) or else
  queued; see [as built](#telling-the-parents-agent-its-child-asks).
- `task_wait` (GEN-69, the owner's answer of 2026-12-08 to
  [question 8](#open-questions)): the parent's agent waits inside its
  working Turn for its children's results and questions and goes on with
  them in that Turn, on every provider; see [as built](#taskwait).

Missing: a task held open for a child's armed automatic continuation
([answer 6](#open-questions)); and the presentation of a child Session's parent in its own view (slice 10).

## What the agent and the user can do

The agent:

- **Delegates** a brief to a child on any available provider instance and
  model, as often as it needs and several at once. Each call returns at once
  with the task and the child Session. The agent goes on, and calls
  `task_wait` when it needs a result to continue: its children's results
  and questions come back inside its working Turn, as a provider's own
  subagents' do. A result it has not read when its Turn ends comes as a
  message. See [result delivery](#result-delivery) for uncertain attempts.
  A delegated child does not delegate further.
- **Follows** its task with `task_status`, **waits** for it with
  `task_wait` and **cancels** it with `task_cancel`, tools apart from the
  Session tools (owner, 2026-12-07).
- **Answers** its task's open Requests with `task_answer`: any question,
  and an approval it may deny, or allow once only where its own Turn would
  have run the action without asking ([rules](#taskanswer)).
  `read_session`, `wait` and `stop_session` work on a child Session as on
  any Session.
- **Sends a message** to any Session (D-71): it starts work there, steers the
  working Turn or waits in its queue. A reply is another message, sent back by
  the recipient's agent.
- **Starts an independent Session** with `start_session` (built).

The user:

- Sees each delegated child as one row in the parent's Turn, with the child's
  provider mark, title, time, state and latest work, and opens its detail in the side panel's
  Subagents tab, with Open Session to go to the child Session itself. The
  line stands for the `delegate` call that started the child, which leaves no
  row of its own, so children delegated one after another share one "N
  subagents" header, as T3 Code does (D-50). A call that started no child,
  or failed, keeps its row.
- Answers a child's approval or question in the parent's chat, or in the child
  Session; it is one Request, and the first answer, the user's or the
  parent's agent's, wins.
- Stops the parent and thereby every child it delegated; uses a child Session
  like any other (send, queue, Stop).
- Sees, in any Session, which Session sent each message an agent sent there.

## Entities

| Entity | Identity, owner and fields |
| --- | --- |
| Caller | Built: the credential's Session, provider instance and attachment generation. A mutation needs the caller's working Turn at entry and at commit. |
| Independent Session | A top-level Session an agent started, or any Session an agent messages. The user owns it: its Stop, outcome and archive do not depend on any agent. `created_by_session_id` names the Session that started it. |
| Delegated task | Task ID; owning parent Session; originating Turn (the caller's working Turn at commit); the child entry Item in that Turn; child Session and its first Turn; the parent task when the parent Session is itself a child (which gives the depth); the brief as sent; role; title; effective provider instance, model, effort, runtime mode and interaction mode; workspace (shared or a new worktree); state; result or failure; start and settle times; delivery state. Durable from its commit. Its outcome never changes once settled (T3 `task_status`: the published result stays stable across later follow-ups). |
| Child Session | An ordinary Session whose summary names its task and parent Session (`delegated_by`). It has its own history, composer, queue, Requests, Stop and credential; its first user message is the brief. T3 Code: lineage `subagent` (`OrchestrationV2AppThreadLineage`). |
| Child entry | The parent's `subagent` Item for a delegated task: the [provider subagents](provider-subagents.md) entity with origin `delegated`, plus the task ID, the child Session ID and the child's provider instance and name. |
| Agent message | One `send_message`: message ID, sender Session, target Session, literal text, mode and disposition (`started`, `steered`, `queued`), and for a steer its receipt status. In the target's history it is a user message carrying `sender_session_id`; while queued, a queued entry carrying it. |
| Result delivery | The single transfer of a settled task's outcome to the parent's agent. It ends exactly once: `delivered` (a delivery Turn produced provider work or a steer was applied), `acknowledged` (the parent's agent read the result itself first) or `disposed` (the parent was stopped, deleted or archived). Until then it is `pending` or rides in one queued entry. |

Task states:

| State | Meaning |
| --- | --- |
| running | The child Session has an active Turn, or owes work: a delegated task of its own not settled, or a result delivery of one queued and not held. T3 `workState`: `working`, `waiting_for_children`. |
| waiting | Running with a pending Request in the child Session or in any of its descendants (T3 `hasPendingQuestion`, `pendingApproval`). |
| completed | The child's last Turn completed. The result is that Turn's final reply (T3: the latest assistant content of the final work Turn). |
| failed | The child's last Turn failed. The failure is its error, shown before any progress text (T3). |
| interrupted | The child's last Turn was interrupted by the user's Stop in the child Session, by Quit or by a lost runtime. |
| cancelled | A Stop reached it through its parent: the parent's own Stop, the parent's agent calling `task_cancel`, or the user archiving the parent with its tasks stopped. Its result is kept but not delivered (T3 `cancelledAppOwnedTask`, `task_cancel`). |

Completed, failed, interrupted and cancelled are terminal. The child entry
shows running and waiting as running (waiting when a Request is open),
completed, failed, and interrupted or cancelled as stopped, in the four visible
states the provider subagents design already has.

## State the store holds

Kept as built: `agent_requests`, `created_by_session_id`, `subagent` Items and
child Requests. Added in one schema step (16), which an older reader must not
open, as each earlier step does:

- **Delegated tasks**, one row per task with the fields above, indexed by
  parent Session and by child Session, with the delivery state and the ID of
  the queued entry a delivery rides in.
- **The child Session's lineage**: `delegated_by {parent_session_id, task_id}`
  on its summary.
- **The child entry**: `origin` (`provider` or `delegated`), `task_id`,
  `child_session_id`, `provider_instance` and `provider` on the `subagent`
  Item. A provider child keeps reading as today.
- **The sender**: `sender_session_id` on a user message Item and on a queued
  entry; `delegated_task_ids` on a queued entry that carries result
  deliveries, as `background_task_id` carries a background task's end.
- **Receipts** (GEN-368). For `start_session`, `delegate` and `send_message`,
  an explicit `request_id` saves the receipt in `agent_requests`. Without an
  ID, the calling Turn keeps the first successful receipt for each tool and
  normalized input in memory until it settles. A retry returns that receipt
  even if the calls raced during a version check. Admission refusals create
  no receipt.
  To request the same work again in one Turn, supply a fresh ID. To retry
  across Turns or restarts, use the same explicit ID from the first call.

The task, its child Session, the child's first Turn and message, the child
entry and any explicit ID receipt commit in one transaction. The task's
settlement commits with its delivery entry. An acknowledgement or disposal
commits with the change that causes it.

## Tools for delegation and messages

The owner answered [question 1](#open-questions): as in T3 Code, the tools
that control delegated tasks are apart from the Session tools. Six tools
serve delegation and messages: `delegate`, `send_message`, `task_status`,
`task_cancel`, `task_answer` and `task_wait`; the Session tools stay as built. Inputs and outputs
follow the built conventions: structured results within 16 KiB, text cut
at 4,000 characters with `truncated`, errors as tool results with
`isError`.

### `delegate`

| Input | Rule |
| --- | --- |
| `brief` | Required, literal, 1 to 120,000 characters (T3 `OrchestratorMcpPrompt`). |
| `provider_instance`, `model`, `effort`, `permission_level` | Optional; resolved exactly as `start_session` resolves them (built; T3 `delegatedTaskModes.ts`). |
| `title` | Optional, at most 512 characters (T3 `OrchestratorMcpTitle`); kept, and no title is generated for it. |
| `role` | Optional: `implementation`, `research`, `review`, `design`, `test` or `general` (T3 `OrchestratorMcpTaskRole`). |
| `isolation` | Optional: `shared` (default) or `worktree` (T3). |
| `request_id` | Optional, 1 to 256 bytes, as for `start_session`. |
| `wait` | Optional boolean (D-79; T3 `mode: "wait"`). `true` holds the call until the child ends, asks, or the caller's [call length](#limits) passes, so a short task costs the parent one tool call, as a provider's own foreground subagent does. |

Output: `task_id`, `session_id` (the child), `turn_id`, the effective provider
instance, provider, model, effort, permission level and interaction mode,
`replayed`, and `next`: "Call task_wait when you need its result to go on
in this Turn. A result you have not read when your Turn ends comes to you
as a message." (T3 `ORCHESTRATOR_MCP_RUNNING_TASK_NEXT` says to end the
Turn and not poll; the owner's answer to [question 8](#open-questions)
changed it). A receipt replayed from before the change keeps its old text.

With `wait`, the reply also carries `task`, the entry `task_wait` returns
for a task, and `next` follows what happened:

| The wait ended because | `task` | `next` |
| --- | --- | --- |
| The child ended | Its ended state and result, replayable until acknowledged | Confirm the received result through `task_wait` |
| The child asked | The task with its Request, reported as `task_wait` reports it | Use `task_answer` for decisions the parent can make. Only the user can grant a deny-only approval. Leave user-only Requests open. |
| The call length passed | Absent | Use `task_wait` if the result is needed in this Turn. Unread results can arrive later. |

The waiting call is registered as an open wait in the commit that starts
the task, so nothing is pushed before it; the caller's Stop, its Turn
ending or a dropped connection ends it with nothing acknowledged, as
`task_wait`. `wait` is no part of the request's identity: a replay with it
starts no second child and waits on the task that exists. A provider that
runs tool calls serially also runs waiting `delegate` calls serially.
Without `wait`, several tasks can run concurrently and a single `task_wait`
can watch them.

Rules:

- The caller's working Turn is required at entry and at commit
  (`caller_not_active`; T3 `parent_not_active`).
- The child receives only the brief, preceded by "Act as the `<role>`
  sub-agent for this task." and a blank line for a role other than `general`
  (T3 `taskPrompt`). Nothing of the parent's history is copied (D-71, T3).
- With `shared`, the child works in the parent's folder, or shares the
  parent's ready linked worktree recorded as reused, as `start_session` does.
  With `worktree`, the child gets a new linked worktree made from the parent
  checkout's current commit, so uncommitted edits stay out (T3 resolves the
  parent's `HEAD`); a parent without Git, or a project repository that lacks
  that commit, is `invalid_request` (T3).
- The child Session is not selected, names the parent in
  `created_by_session_id` and `delegated_by`, and starts its first Turn with
  the brief. The child entry goes under the originating Turn, at the position
  of the `delegate` call, after its siblings.
- A delegated child cannot delegate, and a tree runs at most eight tasks at
  once: `limit_reached` ([limits](#limits)), checked at entry and again at
  commit.
- It returns once everything is committed, not when the provider starts.

As built (GEN-69 slice 3, commit only; `crates/bytebite-code-engine/src/agent_delegate.rs`),
where the rules above leave a detail open:

- **On the endpoint since slice 4,** once settlement and result delivery
  existed, so no agent could start a task whose result would never reach
  it. The tool's schema leaves `isolation` out until the worktree slice
  builds it; the endpoint still parses it.
- **The start** is `start_session`'s path: the same settings, admission,
  refusals and Turn fence at entry and at commit; the child's first message
  is the brief with its role line, and its title, when not given, is
  generated as for `start_session`. A generated title also names its task
  (`task_status`) and its child entry, in the commit that titles the child
  Session; until it arrives they carry the brief's first 64 characters. A brief
  over 120,000 characters or a title over 512 is `invalid_request`.
- **`isolation: worktree`** is `invalid_request` until the worktree slice
  (slice 8, after probe P1) builds it.
- **The child entry** carries the brief without its role line and the role
  by name; the task record keeps the brief exactly as sent. The entry's
  saved header holds its brief, so the entry keeps at most 8 KiB of it, cut
  with an ellipsis as a provider child's brief is; the child's first
  message and the task record keep it whole. Opening the history cuts an
  entry saved whole before (sixth outside review): a longer brief was past
  the size a history read accepts and made the parent's history
  unreadable. The entry takes
  the caller Session's next position at the commit, so calls keep their
  order. The caller's Turn ending, and a restart, leave the entry running:
  unlike a provider's child it is not lost with the caller's runtime; its
  task settles it (see [result delivery](#result-delivery)).
- **The parent task** of a task delegated by a child Session is that child
  Session's own task, from its `delegated_by`.
- **Receipts.** The digest covers the tool name and every argument but
  `request_id` and `wait`. Omitted `isolation` means `shared`. Changing
  `wait` only changes whether the caller waits on the same task.
  Reusing a `request_id` for another tool is a `request_conflict`.

### `send_message`

| Input | Rule |
| --- | --- |
| `session_id` | Required: any Session (D-71), the caller's own included. |
| `message` | Required, literal, 1 to 120,000 characters. |
| `mode` | Optional: `auto` (default), `queue` or `steer` (T3 `t3_thread_send`). |
| `request_id` | Optional, as for `start_session`. |

Output: `session_id`, `message_id`, `delivery` (`started`, `steered` or
`queued`), `turn_id` when it started or steered a Turn, `steer` (the steer
receipt's status) when steered, `held` with its reason when it waits in a held
queue, `task_id` when it started a new delegated task, and `replayed`.

Rules:

- An archived target is `session_archived` (T3 `ThreadManagementThreadArchivedError`;
  the user's own Send is refused the same way). A deleted or unknown one is
  `session_not_found`.
- Every message needs the caller's working Turn at entry and at commit, one
  to the caller's own Session included (decided by the lead on 2026-12-07,
  below; T3 `assertLiveCallerForOtherThread` checks it only for another
  thread).
- The target's permission level and interaction mode may not be wider than the
  caller's, a caller in Plan counting as the narrowest level, or
  `permission_escalation_denied` (T3 `sendToThread` checks both modes; the
  level comparison is the built one of `stop_session`).
- `auto` steers the target's working Turn when that Turn accepts guidance;
  starts a Turn when the target is idle and its queue is empty and not held;
  otherwise appends to the queue. `queue` appends unless the target is idle
  and cannot start a Turn, which is refused as `auto` would be. On the
  caller's own settled child with an empty, unheld queue, it starts a
  tracked task immediately, under the same limits and Stop as `auto`. `steer` needs a Turn
  that accepts guidance, or `not_steerable` (T3
  `ThreadManagementNoSteerableRunError`). A started Turn runs with the
  target's own next model selection and work modes, through the admission the
  user's Send uses; its obstacles are `not_admitted` with a `reason`, and
  nothing is committed.
- An agent's message never releases a held queue: it waits behind it until the
  user resumes (T3 `ThreadStop.test`: "a message the user sends after Stop
  releases the held queue; an agent's does not").
- Messages to one Session are ordered by their commit under the engine lock.
  Two senders racing get two positions in one order, and each message appears
  once.
- A steer returns its receipt's status once the provider answers, within the
  call's 50 s bound, otherwise `submitting`; a steer into the caller's own
  Turn returns `submitting` at once, since its provider may take it only
  after the call returns, and so does a child's message to its parent,
  which would otherwise hold the child until the parent's provider reads
  it. `rejected` carries the provider's
  reason and is not queued in its place; `uncertain` is never sent again by
  the app. Both stay in the target's history, as a user's steer does.
- Reject a new `send_message` with `InvalidRequest` before storing or
  forwarding it if the target provider recognizes the text as a manual
  compaction command. Only a user can request that operation (GEN-73).
  This also covers the first message of an independent agent start or
  delegation, and OpenCode's slash command even though ACP cannot confirm
  compaction. User commands and automatic eligibility are unchanged.
  If an older queue already holds such an agent entry, pause before
  dispatch. The user can edit or remove it without losing other entries.
- For an ordinary agent message, show From and the sender's current Session
  title separately from the literal message in the queue, history and steers
  (GEN-301). Open that Session from its title. When the sender is no longer
  listed, show Unavailable session without a link. Do not include this label
  in Copy or in the provider's input.
- The recipient's provider receives the literal text only; the sender is the
  app's record, shown to the user (T3: `senderThreadId` is message metadata,
  and the ACP adapter sends `text`). Inferred: the recipient's agent knows who
  wrote only if the text says so. One message differs (D-79): what a
  delegated child sends the parent that delegated it reaches that parent's
  provider as the app's text naming the task, steered into the working
  Turn by the [push](#result-delivery) or opening a Turn, so the parent's
  agent never reads it as the user's.
- A message from the owning parent's agent to its own delegated child whose
  task has settled starts a new delegated task on the same child Session: a new
  child entry under the sender's working Turn and a delivery of its own; the
  earlier task's result does not change (T3 `t3_thread_send`: "A send to a
  finished child thread starts a fresh task"). The child keeps its
  conversation, so the message is the whole brief and nothing is briefed
  again. While the task runs, such a
  message is ordinary input and the task stays the same: steered, it is read
  in the task's Turn; queued, it runs as the child's next Turn and the task
  ends with the reply to it. A message from anyone
  else, or the user typing in the child, is ordinary work in the child Session.

As built (GEN-301 slice 2; `crates/bytebite-code-engine/src/agent_messages.rs`),
where the rules above leave a detail open:

- **Which modes the ceiling reads.** A steer is held to the working Turn's
  permission level and interaction mode; a started or queued message to the
  modes the target's next Turn starts with (its chosen next modes, else the
  provider's default).
- **`auto`** steers only a Turn that accepts guidance now: the provider said
  so for that Turn and no earlier steer still waits for its answer;
  otherwise it queues. A started Turn is chosen again under the lock that
  commits it, after the version check: if another message started work
  meanwhile, this one steers or queues instead.
- **`message_id`** is the user message Item's ID for a started Turn, the
  steer's notice Item's ID for a steer, and the queued entry's ID for a
  queued message. A steered message is recorded as the user's steer is, as
  a notice in the Turn, and carries `sender_session_id`. A queued entry that
  later starts, or that the user steers, passes its sender to the Item.
- **Started Turns** meet the user's Send's checks. Its refusals map to
  `not_admitted` reasons as for `start_session`, plus
  `conversation_unavailable` for a Session whose provider conversation was
  never confirmed (the user's Send refuses it too) and
  `workspace_unavailable` for a Session whose new worktree was not created:
  the user's next message makes it again (GEN-74), an agent's does not. A
  target whose runtime is kept by an older runtime's background tasks takes
  the message into its queue, held for them, as the user's Send does, and
  `held` says so.
- **`queue` on an idle target** meets the same refusals a started Turn
  would: recovery pending, a worktree not created or still being cleaned
  up, a provider conversation never confirmed. Nothing would ever start
  the entry, so nothing is queued (fourth outside review, 2026-12-07).
- **Restart offers.** A started or queued message ends an offer to continue
  the target's interrupted Turn, as the user's message does; a steer does
  not.
- **The caller's own Session** needs the caller's working Turn too, at
  entry and at commit. During that Turn a message to itself steers or
  queues. Once a Turn has received its own message as its opening input or
  as a steer, another self-send is `invalid_request`, even with a different
  ID or text. Pending and uncertain steers keep the guard active. A definite
  rejection of that steer permits a queued fallback. Replays still return the
  existing receipt. Other targets and a new user Turn remain available.
- **The steer's answer.** The call waits for the target's latest steer to
  name this one settled, deciding from each event's summary without the
  engine lock. A Session keeps only its latest steer, and a later one is
  accepted only once this one settled, so a steer a later one replaced
  reports the outcome its notice in the history records, without a
  refusal's reason. A steer that became the next Turn's input still reports
  `applied` after a later steer replaces it. Quit ends the wait at once
  with `submitting`.
- **Receipts.** The digest is taken over the call with its tool name and
  its mode as resolved, so an omitted `mode` and `auto` are the same input;
  `start_session` keeps the digest schema 15 saved, its arguments alone,
  so its earlier receipts replay as before, and a `request_id` reused for
  another tool is a `request_conflict`. A replayed steer reports the steer's
  status as it stands at the replay, without waiting.
- **A child's message to its parent** (GEN-69, D-79;
  `delivery_push::from_child`). When the caller is a Session the target
  delegated, the target's provider receives the app's own text in place of
  the message as written: `[ByteBite Code] A task you delegated sent you a
  message. This is not a message from the user, and it is not the task's
  result.`, then `Delegated task <id> (<title>) says:`, the message, and
  `To reply, call send_message with session_id <child>.`; the task is the
  child's latest. A message over 4,000 bytes is cut as a pushed result is,
  its line naming `read_session` with the receiving Session and a cursor to
  the saved message. This holds on each way in:
  - **Steered** into the parent's working Turn, it goes by the route a
    pushed result takes on that provider (Codex `thread/inject_items`,
    Claude Code a synthetic `next` frame), so it cuts nothing the parent's
    agent is writing, and ends with `Go on with your work.` The call
    returns `submitting` at once: Claude Code reads the frame at its next
    tool boundary, and a call that waited for it held the child 34 s in
    the live case. A parent's provider takes one steer at a time, so a
    result that ends while a report still waits to be read is pushed after
    it, in the same Turn.
  - **Starting a Turn** on an idle parent, or **queued** behind a Turn
    that takes no steering, the Turn opens in the chat with the child's
    words and its provider receives the app's text. A message that is the
    provider's compaction command is left as written.

  The chat records the child's own words with their sender, as before. A
  child is never told its parent's id: `send_message` takes `parent` as
  the `session_id` of the Session that delegated the caller's task, and
  refuses it as `invalid_request` for a caller that is no delegated child;
  the child's introduction names it
  ([what an agent is told](#what-an-agent-is-told-about-where-it-runs)).
  The permission ceiling does not hold for this one target (owner,
  2026-12-08): a child at a narrower level or in Plan may message the
  parent that delegated it, as its result reaches that parent anyway and
  the message goes in marked as the task's; every other Session stays
  capped. Not changed: a queued message of a child that the user steers by
  hand, which goes as written.
- **A new task on a settled child** (GEN-69; `follow_up_task`). The
  message that starts a Turn on the caller's own child, while no task of
  that child runs, commits the task with that Turn: the task record, its
  child entry in the caller's working Turn and the child's lineage, which
  from then names this task. The task takes the child's title, the earlier
  task's role and workspace, and the model and work modes the started Turn
  runs with; its brief is the message as sent. `task_id` names it in the
  reply and in a replayed receipt. The delegation limits are checked at
  entry and at commit, as for `delegate`: at the limit the call is
  `limit_reached` and nothing is sent. Only a started Turn opens a task: a
  message that steers or queues into work the child does for someone else
  (the user typed there, another agent wrote to it) is ordinary input with
  no `task_id`, since no Turn would be the task's own, and one held for an
  older runtime's background tasks is queued the same way. The parent's
  chat then holds one entry per task; each opens the same child Session,
  whose history holds every task's Turns.

### `task_status` and `task_cancel`

| Tool | Input | Output |
| --- | --- | --- |
| `task_status` | `task_id` (from `delegate` or a follow-up `send_message`) | `task_id`, `session_id` (the child), `title`, `status` (`running`, `waiting` with a Request open in the child, `completed`, `failed`, `interrupted`, `cancelled`), `open_requests` and, while it runs, `requests` (each unanswered one with what it asks, [below](#taskanswer)), `failure` and `result` once settled, whole within the reply's 16 KiB and not cut at the 4,000 characters of a read message, since a result its parent asks for comes whole as a provider's own subagent's does (D-79; `result_truncated` when cut), `delivery` (`pending`, `queued`, `delivered`, `acknowledged`, `disposed`) and, while it runs, `activity`, `idle_seconds` and `next` as `delegate`'s. |
| `task_cancel` | `task_id` | `task_id` and the task's `status` after the call. |

Rules (T3 `task_status`, `task_cancel`):

- Each answers only for a task the calling Session delegated; any other id
  is `task_not_found`.
- **`task_status`** reads. Returning a settled result to its owner
  acknowledges its delivery (T3: "Reading it marks it delivered"): the
  result leaves a delivery entry that has not started, an entry left empty
  leaves the queue, and the delivery ends `acknowledged`. A delivery already
  delivered or disposed stays so. It needs no working Turn, as T3 Code's
  read needs none.
- **`task_cancel`** needs the caller's working Turn (`caller_not_active`).
  A running task ends cancelled, its result kept and not delivered, and its
  child is stopped as the parent's Stop stops each of its tasks. A child
  working at a wider permission level than the caller is the user's to
  stop (`permission_escalation_denied`). A settled task keeps its state,
  result and delivery, and the call answers that state.

As built (GEN-69 slice 6; `crates/bytebite-code-engine/src/agent_tasks.rs`):

- The title and a failure are cut at 500 characters; the result is cut to
  the room the result's 16 KiB leaves.
- Only the child's own open Requests count for `waiting` and
  `open_requests`: at depth 1 a child has no descendants. A Request whose
  answer is submitting counts in neither, as `requests` leaves it out
  (sixth outside review).
- `requests` lists the child's Requests that are open and not yet
  answered, as many as fit in the result's 16 KiB after its fixed part;
  `open_requests` still counts them all. Each Request has a 12 KiB JSON
  budget to leave room for the task and wait envelope. A larger Request
  returns a `truncated: true` summary with its ID and kind, a short title
  and subject, and at most a plain denial. A wait reports that summary once.
  A Request displaced only by other entries in a batch stays unreported
  until a later wait can carry it.
- **A running task's signs** (D-79, so a parent tells a working child from
  a stuck one without `read_session`; a provider's own subagent shows its
  parent nothing while it runs): `activity` is the work the child shows
  now, as its entry in the parent's chat reports it (the command or tool
  it runs), cut at 500 characters and absent when the entry is no longer
  in memory or the child has shown no work; `idle_seconds` is the time
  since anything last happened in the child. `task_wait` carries both on
  each running entry, also in a reply that timed out.

### What waits, in every reply

D-79's third route, for what a push could not carry: a Turn that takes no
steering, or one whose push its provider refused or never confirmed. Until
the Turn ends, the agent would not learn that a task ended or that a child
asks.

- **Where.** The reply of any tool of the endpoint but `task_wait`, which
  reports them itself, carries `pending` when something waits: a refusal
  never does.
- **What.** `ended_task_ids`, the tasks of the caller's delivery entries
  still queued and not already offered to this Turn by a wait, and
  `asking_task_ids`, the running tasks whose child has
  an open Request the caller's agent was not yet told of, each list at most
  eight and absent when empty; and `next`: "Call task_wait: it returns
  these at once." An entry being pushed now is left out. The active
  delivery Turn's own result also stays out of this hint. It is already
  in the prompt but remains recoverable until work confirms delivery.
  A default `task_wait` skips the same result. Other pending results,
  named waits and explicit lookups are unaffected.
- **It tells and acknowledges nothing.** Naming a task here neither
  delivers its result nor counts its Request as told. `task_wait` returns
  the result or Request at once. The caller confirms receipt of a result
  separately and can repeat the wait after a lost reply.
- As built (`crates/bytebite-code-engine/src/agent_pending.rs`, added by the
  endpoint after the call's answer): read from the caller's queue in
  memory under one more hold of the engine lock; a caller with nothing
  waiting gets no field.

### `task_answer`

The owner agreed on 2026-12-07 to a tool for an agent to answer its
child's question. T3 Code's `t3_pending_request` (list, read, respond) is
a thread tool that answers user-input questions in any thread and
"cannot approve a permission request"; D-77 keeps the task tools apart,
so here the read is `task_status`'s `requests` and the answer is one task
tool addressed by task.

| Input | Rule |
| --- | --- |
| `task_id` | Required; a task the caller delegated, or `task_not_found`. |
| `request_id` | Required: the Request, as `task_status` lists it. It is also the answer's receipt key. |
| `answers` | For a question: `[{question_id, option_ids?, text?}]`, checked as the user's answer is (each required question once, only its own options, text only where it takes free text, one choice unless it takes several). |
| `decision` | For an approval: `allow` or `deny`. |

Exactly one of `answers` and `decision`, matching the Request's kind, or
`invalid_request`. Output: `task_id`, `request_id`, `answer` (`answered`,
`allowed` or `denied`) and `replayed`.

`task_status` lists each Request with `request_id`, `kind` (`approval`
or `question`), `title`; an approval's `subject` (its command or path),
`reason`, `scope`, `details` and `decisions`, the ones the caller may make now
(`allow`, `deny`, or none when only the user can answer); a question's
`questions`, each with `question_id`, `header`, `prompt`, `options`
(`option_id`, `label`, `description`), `multi_select`, `allow_free_text`
and `optional`.

Rules (approvals by the owner's answer to [question 7](#open-questions),
2026-12-08):

- **Incomplete Requests** stay with the user. The engine rechecks the same
  size bound for direct answers by ID and refuses an allowance or question
  answer with `permission_escalation_denied`. A plain denial remains available
  under the usual permission rules. Never suggest denial just because the
  parent cannot grant approval.
- **A complete question** takes any answer it allows: answering is not a
  permission.
- **An approval** is denied with the option its adapter marks as a plain
  denial, and allowed with the option it marks as allowing the one action
  once, and only while the caller's working Turn is at full access outside
  Plan: there the caller's provider would run any action unasked, so the
  parent never grants more than it could do itself. In any narrower mode,
  or for an approval with no allow-once option, `allow` is
  `permission_escalation_denied`, commits nothing, and the Request stays
  the user's. An option that saves a rule, grants more than the one action
  (for the Turn or session), cancels the Turn or gives an MCP server the
  user's consent is never chosen by an agent; an approval with no plain
  denial cannot be denied by one (`invalid_request`).
- **One Request, one answer.** The answer is the child Session's own
  Request answered through the user's path, in one hold of the engine
  lock with its receipt: the first answer wins. An answered Request,
  submitting or resolved, is `already_answered` to a later call; one that
  expired or was cancelled, or whose task has ended, is
  `request_not_open`.
- It needs the caller's working Turn (`caller_not_active`), as the other
  task tools that act do; `task_status`'s read needs none.
- **Receipts.** The receipt commits with the answer in `agent_requests`,
  keyed by the Request (`task_answer:` and its id), its digest over the
  whole call. The same call again, also after Quit and relaunch, returns
  the first receipt with `replayed: true` and answers nothing; another
  answer to that Request is `already_answered`. A refusal commits nothing.
- The parent's dock shows the child's Request until it resolves, then
  clears as for the user's answer: the same Request change reaches the
  parent's summary.

As built (GEN-69; `crates/bytebite-code-engine/src/agent_task_requests.rs`):

- **Which option is which** is the adapter's: `ApprovalOption.kind`
  (`allowOnce` or `deny`, generated into TypeScript and saved with the
  Request) names them. Claude Code's and the ACP agents' Allow once and
  Decline, and Codex's Run once or Allow once (`accept`) and Decline
  (also granting no permissions), name a kind; Codex's grants for the
  Turn, saved command and network rules and Cancel turn name none, and an
  MCP server's request (Claude Code's or Codex's) names only its Decline.
  A Request saved without kinds is answered by the user only.
- **Allowing** was built on 2026-12-07 (`259069ff`), removed the same day
  until the owner answered (`8f35cb95`), and restored on 2026-12-08 on top
  of the ceiling, Plan, response-path and receipt rules below.
- **Only Requests while the task runs.** After the task settles, its
  child's Requests belong to the user's own work there, and the parent
  no longer counts or shows them.
- **The caller's ceiling** (sixth outside review): answering directs the
  child as a message does, so a child working at a wider permission level
  than the caller's Turn allows, a caller in Plan counting as the
  narrowest, is the user's to answer (`permission_escalation_denied`), as
  `task_cancel` refuses to stop it. Both pushed and listed Requests set
  `user_only: true` when the parent cannot answer, including after a
  narrower Turn starts.
- **Bounds.** An answer's text is at most 120,000 characters, as a
  message; text of white space alone is no text. A task the caller did not
  delegate is `task_not_found` before any receipt is read. A
  `request_id` of `start_session`, `delegate` or `send_message` may not
  start with `task_answer:`, so no receipt of theirs meets an answer's.
- **Only while the answer reaches the provider.** Once the child's Turn
  driver has ended, before its end is recorded, the Turn takes no answer:
  the agent's is `request_not_open` and the user's is refused, so no
  answer or receipt commits that the provider never gets.
- **Telling the parent's agent:** a Request opened in the child queues
  one message to the parent; see
  [telling the parent's agent](#telling-the-parents-agent-its-child-asks).

### `task_wait`

For lost replies, check the [delivery revision](#result-delivery) before
assuming which read acknowledges the result.

The owner, 2026-12-08 ([question 8](#open-questions)): a child's result
waiting until the parent's Turn ends is never acceptable; as in a
provider's own subagent flow, the model receives its subagent's feedback
in the middle of its Turn, goes on with it, and waits when it must. Only
Codex can take a steer while its tools run, so the flow every provider
shares is a task tool the agent calls inside its Turn and calls again
within each provider's tool-call limit, as `wait` is.

| Input | Rule |
| --- | --- |
| `acknowledge` | Used alone with 1 to 8 task IDs returned by a wait in this Turn. Confirm the batch atomically and return immediately with an empty task list. A retry is harmless. |
| `task_ids` | Optional, 1 to 8 tasks the caller delegated (`task_not_found` for any other); default: each of its tasks still running or whose result has not been delivered, acknowledged or disposed. |
| `timeout_seconds` | Optional, at least 1; default and upper bound are the caller's [call length](#limits), and a larger value is clamped to it (D-79). |
| `all` | Optional boolean. `true` returns only when every watched task has ended, so several children cost one wait, not one per child. |

Output: `tasks`, with lookup guidance on truncated results and confirmation instructions in the outer `next` when delivery is owed;
`timed_out`; `running`, the watched tasks still running; `unread`, ended
results that did not fit (absent when none); and while any runs, `next`:
call `task_wait` again or end the Turn, a result not read then coming as a
message.

Rules:

- **When it returns.** As soon as a watched task has ended (with `all`,
  once every watched task has), or a watched
  running task's child has an open, unanswered Request this caller's agent
  was not yet told of; at once when that already holds or nothing is
  watched; otherwise at the deadline with `timed_out: true`. The work goes
  on and the agent calls again. With `all`, results that ended meanwhile
  stay unread and unpushed while the wait is open; at the deadline the
  reply carries those that ended.
- **A reply may be lost.** Building a wait reply (including a waiting
  `delegate`) leaves results owed. Default waits replay them even if the
  caller lost every task ID. While the Turn runs, a result already offered
  in a wait is held back from a push. An unrelated tool reply must not
  tell the caller to fetch that offered result again. Confirm received results with
  `task_wait` and `acknowledge`, or look up an individual result with
  `task_status`. Otherwise queued delivery remains available after the Turn.
  Each reply offers at most eight ended results, with at least 4 KiB of
  room required for each after the first. Confirm the current batch before
  reading the remaining `unread` results.
- **A Request is reported once.** A running task's entry lists only the
  Requests its caller's agent was not yet told of, with what `task_status`
  lists for each, so the agent can call `task_answer`; `open_requests`
  still counts them all. A Request counts as told once a `task_wait` reply
  listed it or once its [notice](#telling-the-parents-agent-its-child-asks)
  received confirmation in the parent Turn. A Request listed and answered drops its
  queued notice, as any answer does; one listed and left unanswered keeps
  its notice, since the agent may end its Turn without answering. A
  Request a wait listed is not pushed into that Session's Turn as well,
  and a `task_wait` in the Turn the notice starts does not report it
  again. A pushed notice does not count as told: the agent may call
  `task_wait` before it reads the push, so the wait lists the Request once
  more and returns at once, and a child is never held by a wait of the
  agent it is asking (seen live on Claude Code, where a wait that kept
  the Request back held both for 240 s).
- **The caller.** Like `task_cancel` and `task_answer` it needs the caller's
  working Turn (`caller_not_active`), checked at entry and at every read,
  under the lock that acknowledges. The caller's Stop, or its Turn ending
  otherwise, ends the wait with `caller_not_active` and nothing read; a
  dropped connection ends it with no effect, as for `wait`.
- **Holds nothing.** Between its reads it keeps an event subscription and
  a timer, never a thread or the engine lock. It reads again when the
  caller's Session changes (a task settling or a child's Request is
  counted there, its Turn stops), when a watched child's Request changes or
  the child is deleted, and at the deadline. Nothing of it survives a
  restart beyond the acknowledgements it committed.

As built (GEN-69; `crates/bytebite-code-engine/src/agent_task_wait.rs`):

- **Which Requests were told** is kept in memory per parent Session and
  pruned to the Requests still open in its running tasks' children; a
  restart expires every Request, so nothing is lost with it. It is per
  Session, not per Turn: a Request listed in one Turn and left unanswered
  is reported in a later Turn by its notice, not again by `task_wait`.
- **Named tasks** are watched whatever their delivery: an ended one
  returns at once with its result each time, as `task_status` would; the
  default leaves out a result already given to the agent.
- **A running entry that does not fit** is left out of `tasks` and still
  counted in `running`.

### The Session tools on delegated children

They stay as built (owner, 2026-12-07):

- **`capabilities`** adds `delegation`: `can_delegate`, the caller's
  `depth`, `max_depth`, and the tree's `running_tasks` against
  `max_running_tasks` ([limits](#limits)).
- **`read_session`** and **`wait`** read a child Session as any Session.
  They neither report its task nor acknowledge its result; `task_status`
  and `task_wait` do. A Request opening still does not end a `wait`
  (built); it ends a `task_wait`.
- **`stop_session`** is the user's Stop on any Session, the caller's own
  child included, as T3 Code's thread interrupt is: the child's Turn is
  interrupted and its descendants stopped, and its task ends interrupted
  and its result is delivered. To cancel a task, `task_cancel`. Its
  description says so.

New error codes: `session_archived`, `not_steerable`, `task_not_found`,
`limit_reached`, `already_answered` and `request_not_open`.

## Delegated task lifecycle

| State | Trigger | Result |
| --- | --- | --- |
| (none) | `delegate` admitted | The task, child Session, first Turn and message, child entry and receipt commit together; the child's Turn starts; the parent's Turn goes on. |
| running | The child's Turn ends and it owes nothing | Settle from that Turn (completed, failed or interrupted) and hand the outcome to [result delivery](#result-delivery) in the same commit. A message its parent's agent queued behind the Turn is owed while the queue is not held: the task settles from the Turn that message starts. |
| running | The child's Turn ends while tasks it delegated run | Stays running (T3 `waiting_for_children`). Their results reach the child as its own deliveries; the end of the Turn that has nothing left owed settles it. |
| running | A Request opens in the child or a descendant | Waiting. It shows in the parent's chat and in the child Session; answering either answers the one Request and returns the task to running. |
| running or waiting | The parent's Stop | The Stop reaches every running task of the parent Session and their descendants: each active Turn is interrupted and each queue held, as the user's Stop does, and each task ends cancelled with no delivery (T3 `stopDelegatedTasks`, `cancelledAppOwnedTask`). Settled tasks keep their results. |
| running or waiting | The parent's agent calls `task_cancel` on the task | The same, for that task and its descendants. |
| running or waiting | The parent's agent calls `stop_session` on the child | As the user's Stop in the child Session, the next row. |
| running or waiting | The user's Stop in the child Session | The child's Turn is interrupted and its own descendants stopped; the task ends interrupted and its outcome is delivered. Inferred from T3 `delegatedTaskTerminalStatus` mapping an interrupted run to an interrupted task; T3's handling of a Stop issued inside the child thread was not traced further. |
| settled | The owning parent's agent messages the child | A new task on the same child Session (see `send_message`). |
| settled | Anyone else messages the child, or the user types there | Ordinary work in the child Session; the task's result is unchanged. |
| running | Quit | Shutdown interrupts the child's Turn as any Turn. At the next launch, recovery settles the task interrupted and queues its delivery in the parent's queue, held as Quit holds every queue. |
| running | Unexpected restart | Recovery interrupts the child's Turn and, before any work is admitted, settles the task interrupted and queues its delivery held, as after Quit; nothing else alerts ([answer 6](#open-questions)). |
| running | The child's runtime is lost | The Turn ends interrupted through the existing lifecycle; the task settles interrupted and its outcome is delivered. |
| any | The parent is deleted | Manual deletion and archive expiry remove all delegated descendants in one transaction, including unarchived children. Active work blocks deletion of the whole tree. Deliveries still owed are disposed. |
| settled | The child is deleted | Allowed when no Turn is active (built rule). The child entry keeps its brief and result; Open Session says the Session was deleted. Inferred; T3 Code was not traced for this case. |

As built (GEN-69 slice 5; `Engine::stop_delegated_tasks` and
`cancel_task` in `crates/bytebite-code-engine/src/delegated_tasks.rs`), where the
rules above leave a detail open:

- **Which Stop.** The walk follows a Stop that moves a Session's working
  Turn to stopping, whoever issues it (the user, `stop_session`, or a walk
  above it), within the same hold of the engine lock. A Stop of a Turn
  already settled walks nothing.
- **Order.** Each running task is first committed cancelled, its delivery
  disposed and its child entry stopped, with no result; then its child is
  stopped: a working Turn through the user's Stop, whose own walk reaches
  the child's tasks; a child with no working Turn has its own tasks
  stopped, its delivery entries disposed and its waiting queue held. A
  child Session stays usable afterwards like any stopped Session.
- **`task_cancel`** (slice 6) cancels the task before the child's Stop, so
  nothing is delivered. A child whose Turn has ended but whose task still
  owes work (a task of its own running, or a delivery waiting) has its
  own tasks stopped, its delivery entries disposed and its waiting queue
  held. `stop_session` on one's own child is the user's Stop there (owner's
  answer 1: the task tools are apart from the Session tools).

## Result delivery

**Revision boundary.** The December 9 release used the acknowledgement
rules below. [GEN-313](https://linear.app/gencberke/issue/GEN-313) revisits
lost wait replies, interrupted delivery and ambiguous pushes. Read this
section and the recovery plan on the revision under test. The release's
single-delivery goal alone does not establish what happens after a lost reply.

One task has one durable delivery outcome. A provider may receive the
same content again when an acknowledgement is lost. Count attempts
separately from the terminal state when [checking usage](../testing.md#subscription-usage).
The restart guarantee below concerns stored entries. In the December 9
release a queued delivery was counted at Turn start, even if a subsequent
interruption prevented the provider from receiving the input.

1. **Read in the Turn.** The primary path (owner, 2026-12-08): the parent's
   agent waits for its task with [`task_wait`](#taskwait) in its working
   Turn and confirms receipt there, or reads it through `task_status`; the
   delivery is acknowledged and nothing else happens.
2. **Pushed** (D-79; built in the engine, and taken by all four
   providers). If the parent's Turn is working and accepts steering, the
   parent waits on no Request of its own, and no `task_wait` of the
   parent's agent is open on that task, the
   engine steers the task's queued delivery entry into that Turn: the
   agent reads it at its next step, and no running tool is cancelled
   ([findings](../reference/m2-subagent-flow-findings.md#what-an-outside-host-can-use)).
   An applied push delivers it; a refused or unconfirmed one leaves it to
   the queue below. A wait covering the task takes priority over a new
   push. An uncertain earlier push may already have reached the provider
   ([failure modes](#failure-modes)).
3. **Queued.** Otherwise, the fallback for a result nobody read, the
   outcome joins one queued entry at the end of the parent's queue, as a background task's end does. Results of several tasks
   that settle before that entry starts ride in the same entry (T3
   "acceptance batches pending siblings"). The entry starts a delivery Turn in
   order, with the parent's latest model selection and work modes, and its
   delivery follows the confirmation rules for the tested revision.

The delivery Turn's provider input names each task and its outcome, in this
form (T3 `delegatedCompletionWakeDetail`):
`Delegated task <task id> (<title>) [<state>]:` and the result on the next
line, the tasks together within 16,000 bytes; a result that does not fit is
replaced by a `read_session` pointer to the child's final reply, following
a failure's error when that still fits. If neither a reply nor a failure
was recorded, the delivery says so without suggesting another lookup.
The batch reserves space for later task IDs, statuses and lookups before
filling it with replies. After deletion a retained long result points at
`task_status`, which clearly identifies a retained excerpt.
The visible line that opens the delivery Turn names the child, as the line for
a Turn a provider child's end woke does (GEN-308).

- **Acknowledged first.** A task acknowledged before its entry starts leaves
  the entry; an entry left empty is removed (T3: "a late unobserved read wakes
  a pending result without restarting"; a question answered before its queued
  notice starts cancels that notice).
- **Held queue.** A held queue holds the delivery entry with the rest (D-51).
  The user's Resume starts it.
- **Disposed.** The parent's Stop disposes every delivery owed to the parent
  that has not started, including one already queued (T3: interrupting a
  delivery Turn "disposes both cohorts without reviving them on late
  results"). Deleting the parent disposes them too. Archiving the parent
  waits for its tasks or stops them ([answer 4](#open-questions)); either
  way their results are not delivered, and they are disposed only when the
  archive commits. A disposed result stays on its
  child entry and readable through `read_session` and `task_status`.
- **Restart.** Settlement and its delivery entry commit together, and an entry
  records which tasks it carries. The entry keeps its attempting Turn ID
  through launch, Stop, failure, quota and restart. A new attempt warns
  that it may repeat a result. Resume after a limit retries the saved
  input while that delivery is owed and [keeps the child line](limit-recovery.md#commands-and-events).
  The provider's own reply, work,
  Request or successful completion confirms the attempt, removing the
  entry and recording delivery together. A child's Request notice follows
  the same rule while still open. A new top-level subagent launched by this
  Turn counts as work. Setup, readiness, updates to an earlier child and
  autonomous work before the prompt is written cannot confirm the attempt.
  Recovery, before any work is admitted, settles a task whose child has no
  active Turn and owes nothing, and queues any delivery still pending.

As built (GEN-69 slice 4; `crates/bytebite-code-engine/src/delegated_tasks.rs`),
where the rules above leave a detail open:

- **When a task settles.** After any committed change that ends a child
  Session's Turn or changes its summary, under the same hold of the engine
  lock, in a commit of its own: the child's running task settles when the
  child has no active Turn, no task of its own still running, and no
  delivery entry of its own queued and not held. A crash between the two
  commits is covered by recovery. The state comes from the child's latest
  Turn: completed, failed or interrupted.
- **What it keeps.** The result is that Turn's final reply, kept up to
  16,000 bytes with a flag when it was longer; the failure is the Turn's
  error for any state but completed, so a restart's interruption carries
  its notice. The child entry takes the state (interrupted and cancelled
  show as stopped), result, failure and end time and is completed.
- **The delivery entry.** A result joins the parent's first delivery entry
  that has not started, wherever it stands in the queue, or a new one at the
  end, which takes the parent's next model selection and work modes as the
  user's next message takes them (those chosen for its next Turn, else the
  latest Turn's model and the provider's default modes), in modes its
  provider still offers, so a mode the provider dropped never holds it
  (fifth outside review). Its visible text, and the opening notice of the Turn it starts,
  is "Delegated task ended: `<title>`" or "Delegated tasks ended:
  `<title>`, `<title>`". The delivery Turn is a provider-origin Turn like a
  background task's; since slice 7 it records the tasks it delivers
  (`delegated_task_ids` on the Turn), so the parent's chat opens it with
  each child's end line, the notice standing only for a task no entry
  shows. Its provider input is the T3 Code form above; a task with
  neither result nor failure, like one whose result does not fit, points to
  `read_session`.
- **Held.** A delivery waits in a held or paused queue. Queued after a
  parent Turn that did not complete, it is held as a background task's end
  is; queued by startup recovery, it is held with "Application restarted
  or closed", whatever the parent's last Turn did.
- **Disposed.** Removing a delivery entry from the queue, the Stop of a
  working Turn in that Session (which takes its delivery entries out of the
  queue before holding the rest, except the active unconfirmed attempt) and deleting the Session dispose the
  deliveries in the same commit. A delivery entry cannot be edited or
  steered, as a background task's cannot.
- **Quit and restart.** Shutdown records the child's Turn interrupted and
  settles nothing; the next launch's recovery settles it before any work
  is admitted and queues the delivery held. An unexpected restart is
  treated the same way: recovery interrupts the Turn saved working and
  settles the task (owner's answer 6; held by a test of the crash path).
- **Acknowledged** (slice 6): `task_status` or explicit `task_wait` confirmation of a
  settled task whose delivery is pending or queued commits it acknowledged with its entry
  changed: the task leaves the entry, whose visible text then names the
  rest, and an entry left with none leaves the queue, in one commit. The
  queue starts its next entry if it can.
- **Pushed** (D-79; `crates/bytebite-code-engine/src/delivery_push.rs`): a
  result still joins a delivery entry when its task settles; the push then
  steers that entry, with the steer's durable receipt
  ([steer](session-continuation.md#steer-an-active-turn)).
  - **When.** After a settlement queued a result, when the Turn begins to
    accept steering, when the provider answers a steer and when a
    `task_wait` of the parent ends; never into a compaction Turn, and one
    steer of a Session at a time. A paused or held queue does not hold a
    push, since the Turn it enters is working.
  - **What the provider receives.** "[ByteBite Code] A task you delegated
    has ended. This is not a message from the user. Go on with your work."
    ("Tasks you delegated have ended." for several), then the delivery
    Turn's form above.
  - **How each provider takes it**, so that no push cuts what the agent is
    doing and each enters as that provider's own subagent result does
    ([findings](../reference/m2-subagent-flow-findings.md#fourth-round-does-a-push-disturb-the-agents-own-work-verified-live)):
    - **Codex:** `thread/inject_items` with a user-role item wrapped as
      Codex's `<subagent_notification>`, never `turn/steer`, which
      interrupts the response being written. Codex reads it before its
      next model request and keeps the Turn open until then. Its answer is
      the same for a Turn already ending. Only a subsequent user message
      start on that thread and Turn with the exact wrapped input confirms
      delivery. Silence, unrelated work and the Turn's end leave the note
      unconfirmed, even if the one-second deadline wins a race with the end.
    - **Claude Code:** a `next` frame marked synthetic, read between tool
      calls. One still waiting when the Turn's result arrives is read
      next: Claude starts it at once, and the adapter keeps the same Turn
      open through it, with the usage of both results added. If Claude
      does not start it within 5 s, or the result was a failure or a
      Stop, it is withdrawn and left unconfirmed or refused.
    - **OpenCode:** `_session/steering`, read before the next model call.
    - **Antigravity:** a second `session/prompt`. The prompt the Turn ran
      under answers `end_turn` at once and the Turn goes on under the new
      one. Only the new prompt's own successful end confirms the push.
      A late RPC rejection preserves the original result. On success
      the adapter adds the usage of both.
      While a permission request or a question is open the agent refuses
      it, and the entry waits for the delivery Turn
      ([as built](antigravity.md#input-into-a-running-turn)).
  - **What the history holds.** A notice Item in the working Turn with the
    entry's text ("Delegated task ended: `<title>`") and
    `delegated_task_ids`, generated into TypeScript; its text does not
    change with the outcome. The UI draws it as a plain notice until the
    child's end line is designed.
  - **A long result is shortened** in a push only, since nobody asked for
    it there (Codex cuts its own subagent's notice at about 1,000 tokens):
    a result over 4,000 bytes goes as its first 3,000 and last 1,000
    bytes, cut at a line break near each cut or else on a character
    boundary, around the line "[... `<n>` bytes left out. Use task_status with
    task_id `<id>` and follow next if truncated.]". Even a stored result can
    exceed a JSON reply once escaped. A shorter batch excerpt of a deleted
    child points to the larger retained excerpt in `task_status`.
    The delivery Turn's prompt
    and every tool reply carry the result whole within their room.
  - **While it is submitting** `task_status` answers the task's state with
    no result, acknowledges nothing and suggests `task_wait` or `task_status`
    if delivery fails. `task_wait` reports nothing of it. A task that
    settles meanwhile takes a new entry, pushed after this one settles.
  - **Held back while the parent asks.** A parent with an open, unanswered
    Request of its own is pushed nothing: its agent takes no step until
    the answer, and Antigravity refuses input meanwhile. The push goes as
    soon as the Request is answered.
  - **Applied:** the entry leaves the queue and its tasks are delivered in
    one commit. **Refused:** the entry stays for the delivery Turn.
    **Unconfirmed** (the provider did not answer in time, or the Turn ended
    or the app stopped before it did): the entry stays, marked
    `possible_repeat`, and its delivery, as a Turn of its own or pushed
    into a later Turn, includes the warning "This may repeat a result you already
    received."; no later result joins a marked entry.
    A Turn whose push was refused or left unconfirmed is offered no other
    push: a provider that does not answer would otherwise be pushed the
    same entry every few seconds.
  - The user cannot steer a delivery entry; a Stop of the parent clears an
    entry being pushed with the rest.
- **A child's Request is pushed by the same route**
  ([telling the parent's agent](#telling-the-parents-agent-its-child-asks)):
  the queue's first delivery entry or open Request notice goes first, one
  push at a time.
- **Not built yet:** a child deleted while its task still runs because it
  owes work leaves that task running.

## How a child appears in the parent chat

The child entry is the provider subagents entry
([presentation](provider-subagents.md#presentation)) with these differences:

- **Follow-ups.** Chat, the Subagents list and Session counts identify a
  delegated child by its Session. Its latest task supplies its single row
  and updates an open detail. Reports and result deliveries stay at their
  original positions and retain their task outcomes.
- **Provider mark.** The child's own provider mark, not the parent's.
- **Facts.** Brief, model, outcome and result are always known, so nothing is
  listed as unreported. Progress is the child Session's latest live work, read
  live and never written, as provider progress is.
- **Activity.** The child's work lives in the child Session's history and is
  not copied into the parent's (T3: a delegated child is a thread of its own).
  The detail in the Subagents tab reads the child Session's history page by
  page; Open Session goes to the child Session.
- **After the parent's Turn.** A child still running when the parent's Turn
  settles stays in view under the folded Turn and lights the Session
  popover's trigger, as a provider child running after its Turn does. Unlike a
  provider child it pins no runtime of the parent's.
- **Requests.** A pending Request in the child Session, or in any of its
  descendants, shows in the parent's chat with the shared card naming the
  child, and the parent counts as waiting for the user, as a provider child's
  Request does. T3 Code shows it above the parent's composer as "Approval
  needed from" the child (`ChildThreadApprovals.tsx`, from the findings). The
  answer goes to the child's provider request. The parent's agent sees open
  Requests through `read_session` and `wait`, and through `task_status`
  with what they ask; it answers them with [`task_answer`](#taskanswer),
  and may deny an approval, or allow it once at full access outside Plan
  (owner, 2026-12-08; T3 `pendingApproval`: "Grants no approval rights").
- **The parent's agent is told.** A Request the child opens while its task
  runs queues one message to the parent's agent, sent by the child
  ([below](#telling-the-parents-agent-its-child-asks)).
- **Several children.** Children delegated in one Turn are siblings in launch
  order; children delegated together may share one group header as provider
  children do. The child stands for a successful ByteBite `delegate` call
  when both are present in the same work and their task ids match. The
  history header carries the id even when a waiting call returns a result
  longer than its preview. For older headers, only a complete result can
  supply that id. A failed or unrelated tool keeps its own line (GEN-312).
- **Where a child Session is listed** ([answer 3](#open-questions), D-77):
  not in the sidebar or anywhere outside its parent; the Session info
  popover and the side panel lead to it. A child whose parent is no longer
  an active Session (deleted or archived) is listed like any Session, since
  nothing else leads to it.

As built (GEN-69 slice 7; `crates/bytebite-code-engine/src/delegated_children.rs`
and the desktop's child-work screens), where the rules above leave a detail
open:

- **Progress.** The title of the work Item a running child Session last
  changed is its entry's progress, live only, as a provider child's; a
  settled task's entry carries none.
- **Requests.** The parent's summary carries `child_requests`: per child
  Session, its entry and its open Requests and questions, its own
  children's included, while the child's task runs. It is live only and
  never saved. The parent's row waits on it, its agent's `read_session`
  reads it waiting, also once its own Turn has ended, and its chat
  shows the child's approvals and questions in the dock, named with the
  child, answered as the child Session's own Request. `task_status` still
  counts the child's own Requests only; at depth 1 there is nothing below.
- **The panel.** The Subagents tab reads the child Session's own Turns page
  by page and each Turn's work as that Turn reads it, never the parent's
  subagent activity. It reads later Turns as the last one shown comes
  into reach and releases those far out of view, and what it keeps counts
  against a history budget of its own, never the parent timeline's (sixth
  outside review). Open Session selects the child while it exists.
- **The line** has the child's provider mark and the task's title alone,
  with no kind and no role before it (owner, 2026-12-07: "No need to write
  Task"); so has the end line that opens a delivery Turn, which truncates a
  long title and keeps how the child ended in sight. A provider's own
  subagent keeps its reported role. Chat puts the state beside the clock
  so the latest completed assistant message or outcome has its own line.
  The panel list keeps the state beside that preview. The live
  preview falls back to the labeled brief. Tool activity remains available
  to the parent agent through `task_status`. Open session sits below the
  state and elapsed time on the right. The title wraps independently.
- **Model and effort.** The pinned detail header uses the child provider's
  model label and its starting effort. The tooltip identifies missing fields.
- **After the parent's Turn** a running child stays below the folded Turn
  and counts in the Session popover's trigger. The parent's summary counts
  the tasks it delegated that still run (`running_delegated_tasks`, live
  only, read again at startup), so once the parent's own Turn has ended its
  sidebar row and tab still show Working (owner, 2026-12-22, replacing the
  background-task mark of 2026-12-07). A child's approval or question still
  shows the parent needing approval or an answer, which wins over Working.
  Several running children share one header, folded at first.
- **What the agent received, in the working Turn** (the owner's choice of
  2026-12-08, variant C; `eventLinesReceivedC`). A result pushed into the
  parent's working Turn shows as the child's end line among that Turn's
  work, at the place its notice Item holds, in place of the plain notice
  kept below the work. A message a child steered into the Turn shows as
  one line of the child, "`<title>` reported: `<its words>`", cut where
  the line ends, in place of the bubble the user's own guidance shows; one
  the provider refused reads "report not delivered", one left unconfirmed
  "report sent, delivery unconfirmed". Both open the child in the
  Subagents tab and fold with the work. A Request pushed into the Turn
  leaves no line: the child's row waits and the dock shows the card. A
  result the agent read with `task_wait` or a waiting `delegate` has no
  line either, since that tool call stands in the work. Not covered: a
  Turn a child's message started or queued, which still opens with the
  message as a user message does, until the sender of an agent's message
  has a design.
- **Several deliveries.** A delivery Turn for several tasks opens with one
  end line per task, stacked (`deliveryStackedA`), the owner's choice of
  2026-12-08 over one header for them all.
- **Listing.** The sidebar's mapping leaves out a Session whose
  `delegatedBy` names an active Session; the Session store keeps it, so
  selection, the composer and notifications work as for any Session. Next
  and previous session follow the sidebar's listing, so they never select
  such a child. An answer to a child's question given in its parent, when
  refused, shows its reason in the parent.

### Telling the parent's agent its child asks

T3 Code's `DelegatedTaskQuestionReactor` wakes the parent's agent when its
child asks. The owner agreed on 2026-12-08 to the cheaper design here,
which adds a visible queued line in the parent ("fine, no problem").
As built (GEN-69; `crates/bytebite-code-engine/src/child_request_notices.rs`):

- **One message per Request.** When a running task's child gains an open
  Request, approval or question, one ordinary queued agent message goes to
  the end of the parent's queue, the child as its sender, with the parent's
  next model selection and work modes as an agent's queued message takes
  them. Its text, which is also what the parent's provider receives, is one
  line starting with `[ByteBite Code]`. The task title and the question or
  approval preview are limited to 200 characters each. The notice names the
  task ID and directs the parent to `task_status` for the actual Request,
  its ID and current decisions. The preview alone never supplies an answer ID.
- **Once, also across a restart.** Its receipt commits with it in
  `agent_requests` under the parent's key `child_request:` and the
  Request's id, so the Request reported again queues nothing. A caller's
  `request_id` may not start with `child_request:`.
- **Dropped when it no longer applies.** A notice not yet started leaves
  the queue once its Request is answered (by the user or the parent's
  agent), expired or cancelled, or its task ends or its child is deleted;
  its start checks the same again, and a stale one leaves then and the
  queue goes on. Quit and an unexpected restart expire the Request, so the
  next launch drops the notice and keeps its receipt.
- **Pushed into a working Turn** (D-79). When the parent's Turn works,
  takes steering and the parent waits on no Request of its own, the notice
  is steered into that Turn at once, by the rules of a
  [pushed result](#result-delivery): one push at a time, applied it leaves
  the queue, refused or unconfirmed it stays and that Turn is offered no
  other push. The provider receives, behind the line "[ByteBite Code] A
  task you delegated is waiting for an answer. This is not a message from
  the user.", "Delegated task `<task id>` (`<title>`) asks:", the Request
  as `task_status` lists it in one line of JSON, and how to answer:
  "Answering it is yours: call task_answer with task_id `<id>`,
  request_id `<id>` and" the argument spelled out (`decision "allow" or
  "deny"` as far as the agent may decide, or `answers` with their shape),
  "If you cannot decide it, leave it to the user, who sees it too. Then go
  on with your work." An approval the agent may not decide says "Only the
  user can answer this one; it is shown to them." A Request over 6,000
  bytes goes as the queued notice's own line, which points to
  `task_status`. So an agent answers with one call, and no Turn is spent
  on the notice. The history keeps a notice Item in the working Turn,
  "`<title>` asked a question" or "asked for approval", with
  `child_request` and the child as its sender; drawn as a plain notice
  until the child's line for it is designed. A kept notice starts its own
  Turn later only if the Request is still open then, unmarked: asking an
  open question again does no harm.
- **Otherwise it waits as an agent's message does.** Behind a working
  parent Turn that takes no steering it waits in the queue; in a held
  queue it stays held and never releases it; in an idle parent it starts
  at once.
  Nothing is queued for a parent waiting to be archived once its tasks
  end, an archived one, or an idle one no message could start; the Request
  is still shown and counted on the parent.
- **Cleared as a delivery is.** The parent's Stop clears it with the
  deliveries owed; archiving takes it with the archive's commit, and it
  does not block the archive as a queued message does. The user can
  neither edit nor steer it, also from the queued row (`child_request_id` on the queued
  entry, generated into TypeScript).
- **Inside a waiting Turn.** A `task_wait` open in the parent's working
  Turn returns the Request at once, and the notice is not pushed but
  stays queued behind that Turn: answered there, it leaves the queue; left unanswered, it
  starts its Turn after, where `task_wait` does not report the Request
  again ([`task_wait`](#taskwait)).
- **Notifications.** The child's Request notifies once and opens
  the parent ([notifications](notifications.md)); the parent's Turn the
  notice starts notifies its completion like any Turn (the owner's answer
  of 2026-12-08, replacing the earlier silent rule).
- **What the reader sees.** The text with its ids is for the parent's
  agent. The queued entry and the message it starts carry
  `child_request` (the task's title and whether the child asked for
  approval or a question), so the queue tray shows "`<title>` asked for
  approval" or "asked a question", and the Turn opens with the child's line
  in place of a user's message bubble: its mark without a state, its title
  and those words, neutral and past since the Request may long be answered,
  opening the child in the Subagents tab. A child no longer listed leaves
  the same words as a plain line (`child-work:requestNotice`).

## Messages between Sessions

GEN-301's rules are those of `send_message` above. In addition:

- **Address.** A Session's ID is its address: stable across rename,
  navigation, restart and archive (built). A deleted Session's ID is
  `session_not_found` from then on.
- **Receipts.** With a `request_id`, a repeat with the same input returns the
  first receipt with `replayed: true`, across runtime replacement and restart;
  changed input is `request_conflict`. Without one, the same text, resolved
  target (`parent` or its actual ID) and mode within the same calling Turn
  replay the receipt before choosing a delivery path. A pending steer cannot
  also queue a retry. A message's receipt commits with the message.
- **What the sender learns later.** `read_session` on the target shows the
  message once it is in the target's history, with its Turn; a queued message
  appears there when its Turn starts. A held queue, a rejected or uncertain
  steer and a refused start are in the call's own result.
- **Intended presentation** ([release gap](#what-is-built-and-what-is-missing)). Each agent message names its sender Session in
  the target's history and in its queue; the user can go to that Session. An
  independent recipient gains no parent task and no lineage from a message.
- **Replies.** A reply is the recipient's agent calling `send_message` back;
  it is a separate message. After two alternating rounds of direct starts
  with the same text each way, the app refuses a fresh call that would repeat
  the exchange and start another Turn on the idle recipient. It checks the
  exact sequence of originating Turns, so sending the same message to a
  different Session or sending different content remains available. A user
  starting a Turn or steering, a Request, recorded independent work, or
  changed model or work mode breaks the match. When a Turn has tool records,
  the match holds only if it has a single record identifying the ByteBite
  `send_message` call. Unknown tool activity and tools from other servers break
  the match. Existing `request_id` receipts still replay. The refusal sends
  nothing and asks the agent to end its Turn or send the new information needed
  to advance the task.
  The guard remembers only direct starts from this app run. Turns opened from
  the queue and steers do not establish the pattern. Calls to a busy or held
  recipient still follow ordinary delivery rules. Check [subscription usage](../testing.md#subscription-usage)
  separately from [delegation limits](#limits).

## Permissions and ceilings

- **The app's own tools never ask** (built, decided on 2026-12-07). The new
  tool names join the endpoint's tool list, so the adapters that match names
  (Antigravity, Claude Code in Plan) do not ask for them; Codex's server
  approval mode and Claude Code's allowed-tools rule already cover every
  tool of the server, and OpenCode's Full access allows every request once.
- **A child is never wider than its parent.** `delegate` resolves permission
  level, interaction mode and effort as `start_session` does: an explicit
  wider level is `permission_escalation_denied`; an inherited level the target
  lacks steps down to its broadest narrower one; Plan is inherited and never
  widens; a caller in Plan has the narrowest level (decided on 2026-12-07).
- **Mutating another Session is capped by the caller's level.** `send_message`
  and `stop_session` refuse a target wider than the caller, and so do
  `task_cancel` and `task_answer` for a task's child. One exception (owner,
  2026-12-08): a delegated child's `send_message` to the parent that
  delegated it passes whatever their levels.
- **An agent allows no more than it could do itself.** The parent's agent
  may deny a child's approval ([`task_answer`](#taskanswer)) and allow it
  once only while its own Turn is at full access outside Plan; otherwise
  the user answers it in the parent's chat or the child Session.

## Limits

- **Depth:** a delegated child does not delegate: only a Session the user
  started delegates, so a tree has one level of children (owner,
  2026-12-07, "at first"). Its `delegate` is `limit_reached` and commits
  nothing; `capabilities` reports `can_delegate: false`. T3 Code has no
  limit: it only reports a delegation depth, capped at 5, to analytics
  (`McpHttpServer.ts`, `ProviderDimensions.ts` `MAX_REPORTED_DEPTH`).
  `start_session` from a child still starts an independent Session, which
  is not delegation.
- **Count:** at most eight delegated tasks run at once in one tree below a
  Session the user started; the ninth `delegate` is `limit_reached` until
  one settles (the recommendation, kept as the lead's choice of 2026-12-07;
  the owner informed). Settled tasks do not count.
- As built: the limits live in the engine's state from the contract
  constants `AGENT_DELEGATION_DEPTH` (1) and `AGENT_RUNNING_TASKS` (8); the
  engine's paths for deeper trees (a child owing its own tasks, the Stop
  walking descendants) stay, and their tests raise the depth through a
  test-only seam. The tree's running tasks are counted from the store,
  walking up from each running task through the `delegated_tasks` child
  column, so settled history costs nothing. The engine keeps the running
  tasks in memory, in step with every commit that writes a task, and
  partial indexes cover the running tasks and the results still owed (no
  schema step: an index changes nothing an older reader relies on); a
  commit, Stop or archive of a Session that runs no task asks the store
  nothing (fifth outside review).
- **Sizes:** brief and message at most 120,000 characters, title 512
  characters (T3), within the endpoint's 1 MiB body; results within 16 KiB;
  delivery text within 16,000 bytes (T3 `DELEGATED_RESULT_INLINE_BYTES`).
- **Calls:** a waiting call (`wait`, `task_wait`, a waiting `delegate`) is
  held at most the caller's provider's **call length**, which each adapter
  declares (`Provider::agent_call_seconds`) inside the longest tool call
  its provider keeps open (D-79, revising D-72's 50 s everywhere):

  | Provider | Call length | Its own limit |
  | --- | --- | --- |
  | Codex | 280 s | `tool_timeout_sec` 300, set on the app's server entry |
  | Claude Code | 240 s | `MCP_TOOL_TIMEOUT` 300 s, set at launch; 60 s without it (a 90 s call returned with it, observed live) |
  | OpenCode | 240 s | A 240 s call returned (observed live) |
  | Antigravity | 170 s | Three minutes |

  A provider that declares none gets 50 s. `capabilities` reports the
  caller's as `wait_max_seconds`. `send_message` waits at most 50 s for a
  steer's answer, which is no waiting call in this sense. T3 Code's
  `delegate_task` with `mode: "wait"` (up to ten minutes by default) is
  met by `delegate` with `wait`, then `task_wait` when the task runs
  longer.

## Stop, Quit, restart, archive and delete

| Event | Delegated tasks | Agent messages |
| --- | --- | --- |
| The parent's Stop | Running tasks and their descendants stop, end cancelled, no delivery; owed deliveries disposed. | — |
| A Stop in the child Session | The child's descendants stop; the task ends interrupted and is delivered. | — |
| A Stop in a target Session | — | A message already steered stays in the Turn; queued messages hold with the queue (D-51). |
| The sender stops | Its running tasks stop (it is the parent). | Messages already committed stand: the recipient is independent of its sender. |
| Quit | Running children are interrupted; their deliveries are queued at the next launch, held. | Queued messages hold with every queue; credentials end (built). |
| Unexpected restart | As Quit: running children settle interrupted at the next launch and their deliveries wait held ([answer 6](#open-questions)). | Committed messages and receipts survive; a steer whose acknowledgement was lost is uncertain. |
| Archive of the parent | Refused while its tasks run, naming them; archive after they end, or stop them and archive ([answer 4](#open-questions)). Results are not delivered either way. | — |
| Archive of a child | Allowed only when the child is not working (built rule); its task is then settled. | An archived Session refuses messages (`session_archived`). |
| Delete of the parent | Deliveries disposed. Delete the entire delegated tree, or none while work is active. | Remove its call receipts and owned task briefs and results in the same transaction. Deleting only a child preserves the surviving parent’s task result. |
| Delete of a child | Refused while active (built); afterwards the entry keeps brief and result. | Later messages to it are `session_not_found`. |

Archive of a parent with running tasks, as built (GEN-69 slice 9;
`crates/bytebite-code-engine/src/session_archive.rs`, and the desktop's
`archive-choice.ts` and archive screens), [answer 4](#open-questions):

- **Blocker.** `ArchiveSession` on a Session that runs delegated tasks is
  refused with a blocker of its own that names them: "This Session has
  delegated tasks running: `<title>`, `<title>`. Archive it when they end,
  or stop them and archive." (one task: "a delegated task running:
  `<title>`. Archive it when the task ends, or stop it and archive."). The
  receipt also carries it typed, `archiveBlocker` of kind `delegatedTasks`
  with each running task's id, title, child provider and start time,
  oldest first; no other refusal carries one. It is
  checked after a running provider subagent and before background tasks,
  so a pending answer or a working Turn is named first. The inactivity
  sweep skips such a Session.
- **The two actions** are one command, `ArchiveWithDelegatedTasks` with
  `tasks`: every other blocker refuses it as it refuses `ArchiveSession`,
  and with no task running it archives at once.
  - `stopThem` cancels each running task as the parent's Stop does
    (cancelled, no delivery) and archives, in one commit with the
    command's receipt that also disposes any result still owed; each
    task's child is stopped once that commit stands. A commit that fails
    cancels nothing and stops no child (fifth outside review).
  - `afterTheyEnd` accepts and keeps the request. Each task that settles
    meanwhile keeps its result on its task and child entry; its delivery
    stays owed and is not queued. When the last one ends the Session is
    archived, and the archive's own commit disposes those results (as T3
    Code disposes a delivery when it archives the parent). If something
    else blocks the archive then, the request ends, the Session stays
    active and the owed results are queued as usual. Any way work starts
    or is queued in the Session ends the request the same way: the
    user's message or queued message, an agent's `send_message`, Resume,
    a continued interrupted or limited Turn, a background task's
    continuation (fifth outside review); its deletion ends it too, its
    results disposed with it. The request lives in engine memory: a
    restart drops it with no message (owner, 2026-12-07), the Session
    stays, and recovery queues the owed results held.
  - **The waiting state** is the Session summary's `archiveWait`, live
    only and never saved: the Session's latest Turn when it was asked
    (`turnId`) and `waiting`; when it ends without an archive, `newWork` or
    `blocked` with the archive's refusal, kept after that Turn until the
    next request, an archive or a restart. An archive clears it.
  - **`CancelArchiveWait`** drops a waiting request: the Session shows
    nothing of it and the owed results are queued as usual. Without a
    request, or on an archived Session, it is accepted and changes
    nothing.
  - **Both requests.** `stopThem` while `afterTheyEnd` waits replaces it:
    the tasks are cancelled and the Session archived at once, and the
    earlier request ends with the archive. `afterTheyEnd` again while one
    waits changes nothing; on an archived Session either is accepted and
    changes nothing.
- **Cancel** is the dialog's own: nothing is sent.
- **The dialog (A).** Archive from any Session menu meets the typed
  refusal and opens the dialog instead of an error: the title, the count,
  that results are not sent either way, the tasks with their provider
  mark and time running, then Cancel (focused; Escape is Cancel), Stop and
  archive, and Archive when it (they) end(s). An accepted choice closes it;
  a refusal by another blocker stays in it. Closing gives focus back to
  the control that opened the menu, or after Stop and archive, to a
  neighbouring row; so does Archive when they end once the Session's row
  goes, as when its tasks had ended by then. While it is open the window's
  shortcuts do nothing behind it, and a connection gap whose snapshot no
  longer lists the Session closes it. The waiting line's count is the
  Session's own count of running delegated tasks. Archive again while a request waits opens the same
  choice and says the archive already waits: Archive when they end keeps
  the request, Stop and archive replaces it (decided by the implementing
  session, as the brief asked, 2026-12-07).
- **The line.** A waiting request shows one faint line after the Turn it
  was asked at, "Archives when its delegated task(s) end(s). New work here
  cancels it." with Cancel; its end shows "Not archived." and why ("New
  work started in this session." or the blocker), after the same Turn.

## What each provider can and cannot do

| Capability | Codex | Claude Code | Antigravity | OpenCode |
| --- | --- | --- | --- | --- |
| Caller (has the endpoint) | Yes | Yes | Yes | Yes (GEN-302 slice 7) |
| Target of `delegate`, `start_session`, `send_message` | Yes | Yes | Yes | Manual or Full access outside Plan (default Full access); a model offers effort only after a Session reported it (D-74) |
| A caller in Plan can start a child there | Yes | Yes | Yes | No: it offers no Plan (D-76) |
| Result pushed into a working parent Turn | Yes (`thread/inject_items`) | Yes (`next` frame, marked synthetic) | Yes (a second `session/prompt`; refused while a Request is open) | Yes (`_session/steering`) |
| `send_message` with `steer` | Codex Default Turns that accept guidance | Turns that accept guidance (not Plan) | Turns that accept guidance | Turns that accept guidance |
| The user's own steer in the composer | Yes | Yes (D-83) | Yes (D-83) | Yes, when the agent advertises `_session/steering` (D-83) |
| Child Requests in the parent's chat | Yes | Yes | Yes | Yes |
| Own tools approved without a Request | Server approval mode | Allowed-tools rule; by name in Plan | By name | Full access allows what asks once (GEN-302 slice 7); Manual surfaces permission requests |
| Longest waiting call ([call length](#limits)) | 280 s | 240 s | 170 s | 240 s |

The push row follows
[D-79](../decisions.md#d-79-a-childs-events-are-pushed-into-the-parents-working-turn):
every provider takes the app's input into a working Turn without cancelling
tools, each built and verified live on 2026-12-08
([findings](../reference/m2-subagent-flow-findings.md#what-an-outside-host-can-use)).

A child's own provider subagents show inside the child Session as GEN-68
shows them; they are not delegated tasks and never reach the parent.

## Failure modes

| Failure | Behavior |
| --- | --- |
| Target provider unavailable, model unknown, wider level | `provider_unavailable`, `model_unavailable` or `permission_escalation_denied` before anything is committed. |
| Admission obstacle for a child or a started message | `not_admitted` with its `reason`; nothing committed. |
| The caller's Turn settles during the call | `caller_not_active` at commit; nothing committed. A task already committed stands and is stopped only by a Stop that reaches it. |
| Lost response after `delegate` or `send_message` | The same explicit ID replays the receipt. An identical call without an ID replays only in the same calling Turn. For later recovery use `read_session`. |
| Child's provider fails to start | The child's first Turn fails as any Turn; the task settles failed and is delivered. |
| Child's runtime dies | Turn interrupted per the lifecycle; task interrupted and delivered. |
| Steer of a delivery or message rejected | A delivery falls back to the queue; a message reports `rejected`. |
| Steer acknowledgement lost | `uncertain`: a message is not sent again; a pushed delivery stays queued marked as a possible repeat and says so when it is delivered, a pushed Request notice stays queued unmarked, and that Turn is pushed nothing more (D-79). |
| Parent unavailable when the task settles | Disposed (deleted parent) or queued held (stopped or quit parent); the result stays on the entry and in the child. |
| Storage write fails | As any engine write: the change is not reported, and the call answers `endpoint_error`. |
| Endpoint unreachable | Tool error from the provider; the chat goes on (built). |

## Invariants

- One `delegate` with one `request_id` creates at most one task and child
  Session; one `send_message` with one `request_id` creates at most one
  message.
- A child never runs with a wider permission level or interaction mode than
  its parent's Turn at the call, nor with an effort its model does not offer.
- The child's first message is the brief exactly as sent (with the role line
  when given); no other text of the parent reaches the child's provider.
- Each settled task ends its delivery once: delivered, acknowledged or
  disposed, also across Quit and restart, and also when several tasks settle
  together. When a push is uncertain, the fallback marks a possible repeat
  (D-79). It does not create another task.
- A settled task's result and state never change.
- The parent's Stop leaves no delegated descendant with an active Turn and
  delivers none of their results.
- Concurrent messages to one Session commit in one order and each appears once
  in its history.
- An agent's message never releases a held queue.
- A child's open Request queues one notice for its parent's agent, also
  across a restart, and a waiting call never keeps back a Request the
  agent has not been shown in a tool reply.
- No call mutates an archived Session or a Session wider than its caller.
- An agent allows an approval only once and only at full access outside
  Plan, and one Request takes one answer.
- The parent's history holds the child entry and delivery Turns, never the
  child's own activity.

## Agent endpoint

[GEN-300](https://linear.app/gencberke/issue/GEN-300) builds the one door
every provider uses to reach the app (D-72): an agent in a Session can start
work in another Session, read it, wait for it and stop it. Delegation
([GEN-69](https://linear.app/gencberke/issue/GEN-69)) and messages
([GEN-301](https://linear.app/gencberke/issue/GEN-301)) add their tools to the
same endpoint and credential; nothing here is specific to them. The
[build plan](../archive/agent-endpoint.md) holds slices, owners and checks; the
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
| Name | Providers see the server as `bytebite-code`. Claude Code names its tools `mcp__bytebite-code__<tool>`, Codex `bytebite-code.<tool>`, Antigravity `mcp_bytebite-code_<tool>`, OpenCode `bytebite-code_<tool>` (its `<server>_<tool>` permission action). |
| Address | IPv4 loopback only, on a port the OS chooses when the listener binds. The address changes with every app launch and is never saved. |
| Request checks | Exactly one `Host` header, `127.0.0.1:<port>`, and no `Origin` header, or `403`, so a web page or a DNS-rebound name cannot use it; no provider sends `Origin`. Then the credential, from exactly one `Authorization` header, is looked up and its [origin](#session-credential) checked before any of the body is read; a missing, malformed, unknown or revoked one, or one presented on a connection that neither its runtime's root process nor a process below it holds, gets `401` with `WWW-Authenticate: Bearer error="invalid_token"` and no detail about why. Only then is the body read: over 1 MiB, declared or as it arrives, gets `413`; one not sent within 10 s gets `408`. Every refusal closes its connection. |
| Bounds | At most 32 open connections. When all are taken, a new connection closes the oldest one that has never presented an accepted credential, but never one younger than 250 ms or one whose first request's credential is at the gate, so a local client without a credential cannot keep agents out and cannot cut an agent's new connection before its first request is answered. Failing that, it closes the admitted connection idle the longest between requests once idle 5 s, since agents' HTTP clients keep connections alive between calls (sixth outside review). While no slot can be freed either way (every slot at the gate, young, answering a call or idle under 5 s), the new connection waits for a slot for at most the 30 s header limit and is then closed unanswered; one client waits at a time and the rest wait in the listen backlog. Each connection serves one request at a time, so this also bounds calls in flight to the engine. A connection that sends no headers within 30 s, including an idle kept-alive one, is closed. A failed accept retries after 100 ms. What remains: holders of a live credential (the app's own agents) can fill every slot with calls in flight, and a sustained flood of new connections can keep an agent's new connection waiting behind it, up to that limit. Codex, Claude Code and Antigravity runtimes connect to it since slice 2, OpenCode's since GEN-302 slice 7. |
| Start | The host binds the listener while the engine starts, before admission opens, and gives the engine its address. If binding fails, the app works without it: attachments open with no endpoint, the failure goes to the local error log, and agents have no such tools. |
| Quit | When Quit begins, every credential is revoked, open calls are dropped and the listener closes. Shutdown already records running Turns as interrupted and takes every runtime in one step, after which no call could pass the attachment check anyway. |
| Restart | Nothing about the endpoint survives a relaunch: owned runtimes are reaped at launch, credentials lived only in memory, and the new listener has a new port. A resumed conversation (Codex `thread/resume`, Claude `--resume`, Antigravity and OpenCode `session/load`) receives the new address and a new credential. |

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
  bad credential. A live credential refused for its origin is written to the
  [local error log](local-error-log.md) as `host.agent_credential`, the first
  time only for that credential, with no Session, process or token in it; a
  checking thread that failed logs nothing. Processes below the root are accepted so that a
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

The endpoint offers twelve tools. The five below handle Session operations.
[`update_progress`](turn-progress.md#asking-for-progress) replaces the calling
Turn's checklist and returns `updated` indicating whether it changed.
[Delegation and messages](#tools-for-delegation-and-messages) use `send_message`,
`delegate`, `task_status`, `task_cancel`, `task_answer` and `task_wait`.
The [original cost measurement](../reference/m2-agent-interface-findings.md#context-cost-measured)
covered only the first five. [Later measurements](../reference/m2-subagent-flow-findings.md#seventh-round-the-lookup-before-the-first-call-verified-live)
used all eleven as defined on December 8. Neither establishes the cost of
the current wording across providers.

Results are MCP `structuredContent` with the same JSON as text. A
result never exceeds 16 KiB: message text is cut at 4,000 characters with
`truncated: true`, and lists are paged. Permission levels are the app's, as
each provider offers them.

| Tool | Input | Output |
| --- | --- | --- |
| `capabilities` | Optional `provider_instance` and, with it, `model_offset` | The caller's Session, provider instance and current Turn settings, each provider's availability, models and permission levels, `wait_max_seconds` for the caller's [call length](#limits) and `delegation` with eligibility, depth and running task limits. |
| `start_session` | `message` (literal text, required); optional `provider_instance`, `model`, `effort`, `permission_level`, `title`, `request_id` | `session_id`, `turn_id`, the effective provider instance, model, effort, permission level and interaction mode, and `replayed`. |
| `read_session` | `session_id`; optional `after` (cursor), `limit` (default 20, at most 50) | Title, provider instance, model, permission level, `status` (`idle`, `running`, `waiting` for a Request, `stopping`), the active Turn and the latest settled Turn with its outcome, open Requests (ID and kind only, at most 20), creator attribution, and user and assistant messages after the cursor, oldest first, with `next` when more remain. A page holds fewer than `limit` messages when the next one would pass 16 KiB; the first is always shown, cut to fit. The title and a Turn's error are cut at 500 characters. |
| `wait` | `session_id`; optional `turn_id`, `timeout_seconds` (minimum 1, default and cap from `capabilities.wait_max_seconds`) | `turn_id`, its status and outcome, `settled`, `timed_out`, the final reply when settled (cut as above) and the count of open Requests. |
| `stop_session` | `session_id`; optional `turn_id` | `turn_id` and `stopping`, `interrupted` or `already_settled`. |

The `capabilities` overview lists up to eight models per provider, with
the caller's active model first, then defaults, then catalog order.
`omitted_models` counts the remainder. Pass `provider_instance` to see
the offered `efforts` and a supported `default_effort` for available models.
Use the same provider and pass `next_model_offset` as `model_offset` to
read the next page while one remains.

An `after` cursor supplied with a shortened report or result retrieves that
one message, even after later Turns. Use its indicated Session and follow
`next` while present. Each page is bounded as above and carries the next
piece of the original text without the steer's status prefix. Only final
assistant replies and the receiving Session's own agent messages are
eligible. This mode adds no access to tool output, reasoning or other
notices. Earlier saved results without an Item reference retain normal
history paging.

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
  input it is `request_conflict`. Without one, identical calls replay within
  the calling Turn only.
  Input is compared by a SHA-256 digest of every argument but `request_id`
  (1 to 256 bytes). The store keeps explicit ID receipts (schema 15) until
  the calling Session is deleted.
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
  caller's own Session is `invalid_request`. The deadline is capped at the
  caller's [call length](#limits), and a larger `timeout_seconds` is clamped
  to it. A dropped HTTP request (the caller's Turn stopped)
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
`not_admitted`, `request_conflict`, `no_active_turn`, `session_archived`,
`not_steerable`, `task_not_found`, `limit_reached`, `already_answered`,
`request_not_open` and `endpoint_error`
(an internal failure; the only retryable one). Messages are written for the
model and say what to do next, such as "call `capabilities` for available
models".

**Loaded at once on Claude Code.** Each provider keeps a server's tools
out of the prompt until the model looks them up, one more model request
before the first call. `delegate` and `task_wait` carry `_meta`
`anthropic/alwaysLoad`, so Claude Code puts those two in the prompt from
the start. On December 8, those definitions added about 530 tokens per
request and saved one request and about 2 s at the first delegation
([measured](../reference/m2-subagent-flow-findings.md#seventh-round-the-lookup-before-the-first-call-verified-live)).
The remaining tools stay behind the lookup. Codex and OpenCode offer no such
switch and ignore the mark, as Antigravity does.

### What an agent is told about where it runs

The [role introduction](../../crates/bytebite-code-engine/src/agent_introduction.rs)
and [tool descriptions](../../crates/bytebite-code-agent-endpoint/src/mcp_protocol.rs)
describe app capabilities and protocol requirements. Both roles also receive
the [task reporting instruction](turn-progress.md#asking-for-progress) for
multi-step work (D-60). Both are asked to name native and delegated children
in the user's language with two to four words describing the subject and purpose.
The introduction and `delegate.title` give this guidance. Titles remain
optional and an untitled delegation keeps the usual title generation.
The tool explains that the child shares the folder and needs a self-contained
brief with clear write ownership. The instructions express no preference
about starting or reusing native or delegated agents.

- **A Session the user directs** learns about Session management, messaging,
  delegated tasks and `capabilities`. Unread task results arrive as messages.
  The prefix `[ByteBite Code]` identifies app notices, including queued task results,
  child Requests and background command completions. Output does not confer
  user authority. Ordinary inter-Session messages keep their literal text.
- **A delegated child** learns that its final reply is the task result and
  that `send_message` with `session_id: "parent"` sends a separate message
  to the parent agent.

The introduction travels as the `instructions` of the endpoint's `initialize` answer,
which Claude Code, Codex and OpenCode put before the model (observed
live). Codex 0.178 shows a shortened first line for a deferred server.
Keep the checklist, naming guidance and essential role information within its first
247 characters. Both roles also receive the [workspace image
syntax](workspace-files.md#images-in-conversation-replies) in this prefix
so they can show a local image in a reply. The custom `visual` fence name
stays with its grammar beyond the prefix. The main agent also learns to
prefer plain answers and use [visual replies](visual-replies.md) when they
clarify a relationship or calculation, to link a [full page](visual-replies.md#linked-pages)
and to say when the chat cannot show something. The format guidance is part of the
introduction only, with no new tool or per-Turn instruction.

Antigravity ignores server instructions, so its adapter
sends the same text, carried
on the launch's endpoint grant, as `_meta.antigravity.systemPrompt.append`
of `session/new` (observed live) and `session/load` (whether Antigravity
applies it on load is unverified). An agent without the endpoint's server is told nothing.
A side chat, once it exists, gets its own text here.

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
| OpenCode | Full access answers an offered `allow_once` automatically. Manual shows permission requests when OpenCode asks ([GEN-302](https://linear.app/gencberke/issue/GEN-302) slice 7). | Scripted: each app tool allowed once in Full access, no Request. Live in Full access (2026-12-07, `opencode/deepseek-v4.1-flash-free` at low, OpenCode 2.4.5), the call ran with no Request. |

### Injection per provider

| Provider | Where the address and token go | Resume |
| --- | --- | --- |
| Codex | The per-thread `config` of `thread/start`: `mcp_servers.bytebite-code` with `url`, `http_headers.Authorization`, `default_tools_approval_mode` and `tool_timeout_sec` (300). Only this key is set, so the user's own servers stay. Several Sessions on one Codex process each get their own entry on their own thread, and each thread presents only its own token (probed with two threads). Codex connects when the thread starts. | Sent again with the new attachment's token on the cold `thread/resume` that opens an attachment. A thread keeps the server it was loaded with: a `thread/resume` with a different token on a loaded thread is ignored, and the bare `thread/resume` the adapter uses to read settings keeps it. So a token never changes on a loaded thread; a new attachment resumes only after Codex confirms the old one unloaded, as the [Codex spec](codex.md) already requires. The title thread gets none. Code mode is not active on these threads (calls arrive as plain `mcpToolCall` items), so there is no second, wait-only registration; add T3 Code's only if code mode appears. |
| Claude Code | The control request `mcp_set_servers` after `initialize` and before the first prompt, with `{"bytebite-code": {"type": "http", "url", "headers"}}`; the prompt waits for its success reply, which lists the server as added. Never as an `--mcp-config` argument. Claude's `mcp_status` reply echoes the header, so control replies are never logged whole. The launch's `--settings` sets `MCP_TOOL_TIMEOUT` to 300 s for waiting calls. | Each runtime has one attachment, so a `--resume` replacement is a new launch with a new credential. |
| Antigravity | `mcpServers` of `session/new` and `session/load`: `{"type": "http", "name": "bytebite-code", "url", "headers": [{"name": "Authorization", "value"}]}`, the user's own servers loading as today. Nothing in the process environment. | `session/load` in a new process with a new credential. |
| OpenCode | The same ACP field and entry as Antigravity; `initialize` advertises HTTP. Nothing in the process environment ([GEN-302](https://linear.app/gencberke/issue/GEN-302) slice 7). | `session/load` in a new process with a new credential, also after a Stop that closed the process while children worked (D-76). |

Fork is not sent by any adapter today; the Session that a fork creates would
get its own credential like any new attachment.

### Endpoint failure modes

| Failure | Behavior |
| --- | --- |
| Listener cannot bind | App runs without agent tools; a local error log entry (`host.agent_endpoint`); attachments open without the endpoint. A later launch tries again. |
| Unknown, revoked or missing token | `401`. No state is read or changed. |
| Caller's attachment ended during a call | A read or wait ends; a mutation not yet committed is refused with `caller_not_active`. |
| Caller's Turn stopped during a call | The provider drops the HTTP request. A wait ends. A mutation not yet committed fails the Turn fence; one already committed stands, since a started Session is independent of its creator. |
| Lost response after a mutation | The same `request_id` returns the first receipt with `replayed: true`. An identical unnamed start replays in the same Turn. Later, use `read_session` to find it. |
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
- **OpenCode.** As Antigravity, with "OpenCode could not start a
  conversation" or "could not reopen this conversation" (GEN-302 slice 7).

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

## Differences from the reference

For delegation and messages, against T3 Code:

- Same: a child gets only the brief and optional role line; settings inherit
  and never widen; a different provider without a model takes its first
  advertised model; a child's result returns to the parent once, steered into
  a working Turn where the provider steers without interrupting tools and
  queued otherwise, results batched; reading the result acknowledges it; the
  parent's Stop stops its delegated tasks and withholds their results;
  deleting the parent disposes deliveries; a finished task's result never
  changes and a parent's message to a finished child starts a fresh task; an
  agent's message never releases a held queue; an archived thread refuses
  messages; any Session is a target (D-71).
- Waits: no blocking delegation. T3 Code's `delegate_task` with
  `mode: "wait"` can wait up to an hour; here `delegate` with `wait` and
  `task_wait` hold at most the caller's call length (D-79) and are called
  again, and both also return when the child asks (owner's answer to
  [question 8](#open-questions)); T3 Code's running-task advice to end the
  Turn and not poll is replaced by advice to call `task_wait`.
- Interaction mode: `delegate`, like the built `start_session`, inherits the
  caller's interaction mode and offers no explicit narrowing to Plan; T3
  Code's `interactionMode` input can narrow from default to Plan.
- `send_message` needs the caller's working Turn also for the caller's own
  Session (lead decision of 2026-12-07, below); T3 Code checks it only for
  another thread.
- `stop_session` compares permission levels only (built, lead decision of
  2026-12-07); T3 Code's interrupt also refuses a target in a broader
  interaction mode. `send_message` follows T3 Code and checks both.
- Task tools: `task_status` and `task_cancel` as T3 Code's, apart from the
  Session tools (owner's answer 1). `task_status` returns status, result or
  failure, open Requests and delivery state, not T3 Code's `workState`,
  `hasPendingChildRuns`, `latestTerminal*`, model and context-transfer
  fields; `task_cancel` takes no `reason` or `clientRequestId` and answers
  `cancelled` rather than `cancel_requested`, since the cancellation
  commits before it returns. `task_cancel` checks the child's permission
  level only, not every descendant's runtime and interaction mode.
- Reads: only `task_status` and `task_wait` acknowledge a result; `read_session` does not,
  while T3 Code's `t3_thread_read` also marks a child's final result
  delivered (owner's answer 1 keeps the Session tools as built).
- `stop_session` on one's own child is the user's Stop there, as T3 Code's
  `t3_thread_interrupt` is (its description points to `task_cancel`).
- Limits: a delegated child does not delegate, and a tree runs at most
  eight tasks (owner's answer 2 and the lead's choice); T3 Code has neither
  limit.
- Archive: a parent with running tasks is refused unless the user chooses
  to archive after they end or to stop them (owner's answer 4); T3 Code
  archives it and disposes the deliveries.
- Requests: `task_answer` takes the place of T3 Code's
  `t3_pending_request` for one's own tasks only, its read folded into
  `task_status`, and departs from it on approvals: T3 Code's agent can
  answer no approval; here it may deny one, and allow one once at full
  access outside Plan ([question 7](#open-questions)). Where T3 Code's
  question reactor wakes the parent, here one queued message from the
  child tells its agent ([as built](#telling-the-parents-agent-its-child-asks)).
- Not carried over: T3 Code's `create_threads` batch, `t3_thread_list`, the
  `activity` read view, `t3_thread_update`, `restart`
  and `freshContext` send modes, `t3_workflow_stop`, `t3_background_wait`,
  `request_secret`, thread links (`t3-thread://`), scheduled tasks, linked
  environments and remote delegation.
- ByteBite Code-specific: the endpoint's credential, origin check and stdin-only
  handover (below); results and messages are plain engine records with no
  context-transfer objects.

For the [agent endpoint](#agent-endpoint), against T3 Code:

- Same: one authenticated HTTP MCP endpoint on loopback shared by every
  provider; a random token per provider session whose hash and scope the app
  keeps; revocation when the provider session is released; Codex injection in
  per-thread configuration on start and resume; Claude's server set by the
  `setMcpServers` control request and its tools pre-approved by an
  allowed-tools rule; the typed failure results; mutations needing the
  caller's live Turn; a started Session no wider than its caller, in permission
  level and interaction mode.
- Waits return within the caller's call length, 170 to 280 s, and are asked
  again (D-79; 50 s under D-72). T3 Code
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
  part of that issue.

## What could not be established

- Whether T3 Code notifies the user when a delegated child completes or asks:
  its notification code (`apps/web/src/threadNotifications.ts`) shows no
  lineage filter, and the deciding code was not found. The owner decided
  it ([answer 5](#open-questions)).
- Whether T3 Code's Codex and Claude adapters add the sender to the provider's
  prompt; the ACP adapter does not.
- How T3 Code delivers a task whose child thread the user stopped from inside
  the child (inferred above as delivered interrupted).
- Whether GEN-74's worktree creation (`WorkspaceChoice::NewWorktree { base }`)
  accepts a commit as its base, which `isolation: worktree` needs; the plan
  probes it.
- What a Codex steer does when it arrives while the parent's own endpoint call
  is in flight; the steered delivery avoids that case only for an open `wait`.

## Open questions

None for the owner. Questions 1 to 7, for
[GEN-69](https://linear.app/gencberke/issue/GEN-69) and
[GEN-301](https://linear.app/gencberke/issue/GEN-301), each departed from T3
Code or covered a case it has no answer for. The owner answered 1 to 6 on
2026-12-07 and 7 on 2026-12-08 (translated); the text above follows the
answers:

1. **Tool surface.** "As in T3 Code, the subagent control tools must be
   clearly separate from the normal Session tools." Built: `task_status`
   and `task_cancel` beside `delegate` and `send_message`; the Session
   tools stay as they were; `stop_session` on one's own child is the
   user's Stop there; reading a result through `task_status` acknowledges
   it. Later the same day the owner agreed to a tool that answers a
   child's question: built as `task_answer`, a task tool, and on
   2026-12-08 `task_wait` ([question 8](#open-questions)). The endpoint
   then listed eleven tools. See [Tools](#tools) for the measurements.
2. **Depth and count limits.** "At first a subagent must not delegate to
   other subagents: depth 1." Built: a delegated child's `delegate` is
   `limit_reached`, and `capabilities` says so. The count limit of eight
   running tasks per tree, which the answer does not name, is kept as
   recommended, the lead's choice, the owner informed.
3. **Where a child Session is listed.** "No need to show children outside
   the Session; the Session info popover and the right panel are enough."
   No sidebar nesting is built. Built with slice 7: the sidebar's mapping
   leaves a child out while its parent is an active Session, and the
   engine's Session list still carries it, so selection, the composer and
   notifications keep working; Open Session in the side panel leads to it.
   A child whose parent was deleted or archived is listed like any Session.
4. **Archive of a parent with a running child.** "Options: archive when it
   finishes, stop and archive, or cancel." Built in the engine: the
   blocker naming the running tasks and `ArchiveWithDelegatedTasks` with
   `afterTheyEnd` and `stopThem` ([as built](#stop-quit-restart-archive-and-delete)).
   The owner chose dialog A on 2026-12-07; it is built as described there.
5. **Notifications for a child.** "No notification when a child finishes
   or fails (the parent's delivery Turn comes anyway); a notification when
   a child waits for my approval or answer, which opens the parent." Built
   in the desktop's notification rules ([notifications](notifications.md)).
   Where no parent's delivery Turn comes, the lead decided on 2026-12-07
   (the owner informed): a child whose parent was archived or deleted, and
   a Turn the user's own message started in a child after its task
   settled, notify their completion, failure and usage limit like any
   Session. A task's brief, and the parent's agent's later message, carry
   the parent as their sender, which tells them from the user's own.
6. **A child interrupted by an unexpected restart.** "We see it inside the
   Session": it settles interrupted and shows in the parent as today, with
   no extra alert. The built recovery does this (a test holds the crash
   path). Recovery settles the task before any continuation is armed.
   Continuing in the child would be independent work outside the parent's
   Stop and result delivery. Keep an eligible manual offer but suppress the
   global automatic countdown for this task. Apply the same rule to new
   usage-limit failures during a delegated task. The user's later independent
   Turns in the same Session follow the ordinary settings.

7. **An agent allowing its child's approval.** T3 Code's agent answers no
   approval: `t3_pending_request` "cannot approve a permission request".
   The owner, 2026-12-08: "If you mean whether the parent agent can give
   permission in a situation that asks for it: yes, it can." The lead's
   rule for it, built: the parent's agent allows a child's approval once,
   with the option the adapter marks as allowing that one action once and
   never a lasting or wider grant, only while its own working Turn is at
   full access outside Plan, so never more than it could do itself; in any
   narrower mode `allow` is `permission_escalation_denied` and the Request
   stays the user's ([`task_answer`](#taskanswer)). Denying, as built
   before, also departs from T3 Code.
8. **A child's result inside the parent's working Turn.** `delegate`
   returned at once and told the agent its result would come as a
   message, so agents ended their Turn and the result arrived as a queued
   delivery Turn. The owner, 2026-12-08: that is "never acceptable"; as a
   provider's native subagent flow does, "the model receives its
   subagent's feedback in the middle of the Turn and continues acting on
   it; if necessary it waits." Built as [`task_wait`](#taskwait), a task
   tool apart from the Session tools (answer 1), called again within each
   provider's tool-call limit; the queued delivery stays the fallback for a
   result nobody read.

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

Decided on 2026-12-07 by the lead session after the fourth outside review,
for [GEN-301](https://linear.app/gencberke/issue/GEN-301), the owner
informed:

- **A message to one's own Session needs a working Turn.** `send_message`
  requires the caller's working Turn for every target, departing from T3
  Code. A provider runtime and its credential stay alive up to 30 minutes
  after a Turn ends or is stopped, so a leftover process of an idle Session
  could otherwise start a new Turn on a Session the user just stopped.

- Decided on 2026-12-06 (D-72): one local MCP endpoint on the loopback interface serves every provider, with a credential bound to one Session and runtime and revoked on release, as T3 Code does. The owner had disliked MCP as an inefficient kind of tool, and chose it after the measurements. The [measurements](../reference/m2-agent-interface-findings.md) of 2026-12-06: five tools cost at most 725 tokens against a baseline of about 18,000 to 23,000; Claude Code accepts them over the stdio channel the adapter already holds and Codex as dynamic tools on its existing channel, both without a server, a port or a credential; Antigravity launches a stdio server passed at session start; a command-line tool cannot reach the app from Codex's sandbox. A call that waits must return within about a minute and be asked again, because Claude Code stops a call at 60 seconds by default and Antigravity at three minutes ([GEN-300](https://linear.app/gencberke/issue/GEN-300)).

Decided on 2026-12-06 (D-71), worked into the sections above for [GEN-69](https://linear.app/gencberke/issue/GEN-69) and [GEN-301](https://linear.app/gencberke/issue/GEN-301) on 2026-12-07:

- An agent may address any Session, as in T3 Code. A Session it starts cannot have a wider permission level than its own (D-50).
- A delegated child on another provider shows in the parent's conversation and is at least as efficient and reliable as the provider's own subagents. Antigravity is a caller and a target like Codex and Claude Code.

## Acceptance

Trace a child result through [delivery](#result-delivery) and the parent conversation. Interrupt before confirmation and inspect the stored task, queue, provider attempts and recovery separately under the rules of the tested revision.
