# Session delegation build notes

Historical snapshot moved on 2026-12-25 from `docs/specs/session-delegation.md`
at `ba4096d6`. The build sequence and gaps describe earlier revisions.
Follow the [current contract](../specs/session-delegation.md) and check the
linked issues before acting. This record grants no authority.

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` (the checkout was at the pin on 2026-12-07), `docs/orchestration-v2/orchestrator-mcp-server.md`,
`apps/server/src/mcp/{OrchestratorMcpService,delegatedTaskModes,McpHttpServer}.ts`,
`apps/server/src/mcp/toolkits/{orchestrator,thread}/tools.ts`,
`packages/contracts/src/{orchestratorMcp,orchestrationV2}.ts`,
`apps/server/src/orchestration-v2/{Orchestrator,ThreadManagementService,ThreadDeletion,DelegatedTaskQuestionReactor,DelegatedCompletionDelivery.test,ThreadStop.test,ThreadLaunchService}.ts`,
`packages/provider-acp/src/server/adapter.ts`, `apps/server/src/telemetry/ProviderDimensions.ts`.
For the [agent endpoint](../specs/session-delegation.md#agent-endpoint): `apps/server/src/mcp/{McpSessionRegistry,McpHttpServer,OrchestratorMcpService}.ts`,
`apps/server/src/orchestration-v2/{ProviderSessionManager,Adapters/CodexAdapterV2,Adapters/ClaudeAdapterV2}.ts`,
`packages/provider-acp/src/server/{adapter,clientPolicy}.ts`; probes in the
[agent interface findings](../reference/m2-agent-interface-findings.md).
Child presentation: [provider subagents](../specs/provider-subagents.md) and its
[findings](../reference/m2-provider-subagents-findings.md). Build plan:
[session delegation plan](../archive/session-delegation.md).

## Delivery sequence

Built:

- The [agent endpoint](../specs/session-delegation.md#agent-endpoint): one loopback MCP listener, a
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
  [as-built notes](../specs/session-delegation.md#sendmessage) and the [current tools](../specs/session-delegation.md#tools).
- Store schema 16 (GEN-69 slice 1): the table `delegated_tasks` (task ID,
  parent and child Session, each indexed, parent task, state, delivery
  state, the ID of the queued entry a delivery rides in, and the rest of the
  record as JSON), with no foreign key to either Session so that a deletion
  of either leaves it; and the contract fields of the
  [store section](../specs/session-delegation.md#state-the-store-holds), generated into TypeScript. The
  UI uses `delegatedBy.parentSessionId` to identify the parent for notifications.
- `delegate` (GEN-69 slices 3 and 4): the task, child Session, first
  Turn, child entry and receipt in one transaction; see the
  [as-built notes](../specs/session-delegation.md#delegate). Listed on the endpoint and in the adapters'
  tool names since slice 4.
- Settlement and result delivery (GEN-69 slice 4): a task settles from its
  child's last Turn and its child entry follows it. See [result delivery](../specs/session-delegation.md#result-delivery)
  for acknowledgement, push, queue and restart behavior.
- The parent's Stop reaching its delegated tasks and their descendants
  (GEN-69 slice 5); see the [as-built notes](../specs/session-delegation.md#delegated-task-lifecycle).
- A later task on the same child (GEN-69): the owning parent's message to
  its child whose task has settled starts a new task there, the child's
  conversation kept; see the [as-built notes](../specs/session-delegation.md#sendmessage).
- The owner's answers of 2026-12-07 (GEN-69 slices 6 and 9, in part): the
  task tools `task_status` and `task_cancel`, with acknowledgement by
  `task_status` ([as built](../specs/session-delegation.md#taskstatus-and-taskcancel)); depth 1 and
  eight running tasks per tree ([limits](../specs/session-delegation.md#limits)); the archive blocker for
  running tasks and its two actions ([as built](../specs/session-delegation.md#stop-quit-restart-archive-and-delete));
  no notification for a child's end and one, opening the parent, for its
  Request ([notifications](../specs/notifications.md)), except where no parent hears
  of the result: a child whose parent was archived or deleted, and a Turn
  the user's own message started in a child; a child cut by an unexpected
  restart settling interrupted, as after Quit. The archive dialog A, the
  owner's choice, with the waiting archive's line and its Cancel
  ([as built](../specs/session-delegation.md#stop-quit-restart-archive-and-delete)).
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
  it. [Provider and Turn restrictions](../specs/session-delegation.md#what-each-provider-can-and-cannot-do)
  determine when a steer is available. A steer has a
  durable receipt: submitting, applied, rejected or uncertain
  ([steer](../specs/session-continuation.md#steer-an-active-turn)).
- `task_answer` (GEN-69, agreed by the owner on 2026-12-07): the parent's
  agent answers its task's open Requests, which `task_status` lists with
  what they ask, and allows an approval once only at full access outside
  Plan (owner's answer of 2026-12-08); see [as built](../specs/session-delegation.md#taskanswer).
- The child in the parent's chat (GEN-69 slice 7): the entry's live
  progress, the child's open Requests counted on the parent, a delivery
  Turn recording its tasks, and the UI that shows them on the child-work
  composite, with Open Session; a delegated child is off the sidebar while
  its parent is active (D-77). See the [as-built notes](../specs/session-delegation.md#how-a-child-appears-in-the-parent-chat).
- The parent's agent told when its child asks (GEN-69, the owner's answer
  of 2026-12-08): one notice per Request, the child as its sender, pushed
  into the parent's working Turn with the Request itself (D-79) or else
  queued; see [as built](../specs/session-delegation.md#telling-the-parents-agent-its-child-asks).
- `task_wait` (GEN-69, the owner's answer of 2026-12-08 to
  [question 8](../specs/session-delegation.md#open-questions)): the parent's agent waits inside its
  working Turn for its children's results and questions and goes on with
  them in that Turn, on every provider; see [as built](../specs/session-delegation.md#taskwait).

Missing: a task held open for a child's armed automatic continuation
([answer 6](../specs/session-delegation.md#open-questions)); and the presentation of a child Session's parent in its own view (slice 10).
