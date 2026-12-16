# Provider subagents and child work in the conversation: findings

Research for [GEN-68](https://linear.app/gencberke/issue/GEN-68), which also
sets the presentation for delegated children
([GEN-69](https://linear.app/gencberke/issue/GEN-69)), 2026-12-06. Observations,
not acceptance. Installed versions: codex-cli 0.172.0, Claude Code 2.1.330, agy
1.5.24, opencode 2.4.2. T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.

Each statement is marked **verified** (the lead session read the primary source
or ran the probe itself) or **reported** (from a read-only subagent, not
repeated). **Verified live** means a real Turn with a subagent on Codex (GPT-6
Luna at medium), Claude Code (Haiku 5.5 at medium) or Antigravity (Gemini 4
Hydrogen at medium, D-73). OpenCode was not run.

## What each provider can report

| Provider | Surface | Identity | Status |
| --- | --- | --- | --- |
| Codex | Thread items `collabAgentToolCall` (`tool` is one of `spawnAgent`, `sendInput`, `resumeAgent`, `wait`, `closeAgent`, `sendMessage`, `followupTask`, `interruptAgent`, `listAgents`; with `senderThreadId`, `receiverThreadIds`, `prompt`, `model`, `agentsStates`) and `subAgentActivity` (`kind`, `agentThreadId`, `agentPath`, `model`). | A child is a thread of its own, and its events carry its thread id. | verified live |
| Claude Code | The `Agent` tool call, child frames with `parent_tool_use_id`, and system frames `task_started`, `task_progress`, `task_updated`, `task_notification`. | `task_id`, with the `tool_use_id` of the launching call. | verified live |
| Antigravity | An ordinary tool call named `invoke_subagent`. `initialize` advertises nothing about subagents. | Only a prefix: the child's tool calls have a `toolCallId` of the form `<child id>:<call id>`. | verified live |
| OpenCode | `initialize` advertises `_meta["opencode/child-session-updates"]`. | Reported: `_meta["opencode/child-session"] {id, parentID, depth, title}`. | capability verified |

## Observed in live Turns

Each run asked the agent to start one subagent, wait for it and repeat what it
returned. A second run gave the child a shell command that needs approval.

**Codex**

- Both item families arrived in one Turn on GPT-6 Luna: `subAgentActivity` with
  `kind: "started"` and later `"completed"`, carrying `agentThreadId` and an
  `agentPath` such as `/root/ping`, and `collabAgentToolCall` with
  `tool: "wait"` and empty `receiverThreadIds`. No `spawnAgent` Item appeared.
- The child's events arrive on the same connection under the child's thread
  id: `thread/status/changed`, `turn/started`, its command and message Items,
  and `turn/completed`. No `thread/started` came for the child. The child's
  Turn has its own id and a `rootTurnId` equal to the parent's Turn id.
- The child completed before the parent Turn in both runs, because the parent
  waited for it.
- **A child's approval** is the server request
  `item/commandExecution/requestApproval` carrying the child's `threadId` and
  `turnId`, while the child's status shows the flag `waitingOnApproval`.
  Accepting it let the child continue.

**Claude Code**

- The parent calls the `Agent` tool; `system/task_started` follows with
  `task_id`, `tool_use_id`, `description`, `subagent_type`, `is_backgrounded`,
  `spawn_depth` and `task_type: "local_agent"`.
- The same kind of prompt ran the child in the background in two runs and in
  the foreground in three. The app has to handle both.
- **Foreground:** child frames carry `parent_tool_use_id`: the child's prompt
  as a `user` text frame, its tool calls and its tool results. The child's own
  text arrives only with `--forward-subagent-text`. Then
  `task_updated {patch: {status: "completed"}}`,
  `task_notification {status, summary, usage, output_file}`, the `Agent` tool
  result in the parent, and the parent's answer.
- **Background:** the `Agent` call returns at once, `background_tasks_changed`
  lists the task and `task_progress` reports `usage` and `last_tool_name`. The
  parent Turn's `result` arrived while the child was still running. The child's
  remaining frames, `task_updated`, `task_notification` and
  `background_tasks_changed` came after it, followed by a new `system/init` and
  a Turn nobody sent, with its own `result`, in which the parent reports the
  child's answer.
- **A child's approval** is a `can_use_tool` control request on the same
  channel, with `agent_id` equal to the child's `task_id` and the
  `tool_use_id` of the child's call. Allowing it let the child continue.

**Antigravity** (agy 1.5.24, with `clientCapabilities.subagents: {}`
advertised)

- No `subagent_update` arrived. The subagent is a tool call named
  `invoke_subagent` with `rawInput {Prompt, Role, TypeName}`, and it completes
  within a second, before the child has done anything.
- The child's tool calls arrive on the parent's session id. Their `toolCallId`
  is `<child id>:<call id>`, the only identity the child has on the wire.
- **A child's approval** is an ordinary `session/request_permission` on the
  parent's session with the same prefixed `toolCallId`.
- No child text arrived; the parent's answer quoted the child's reply. Nothing
  marks the child as finished except the parent going on.
- Not run without the capability advertised.

Reported, not verified:

- Codex's `thread/read` can load a saved child, and which item family a model
  emits depends on its `multiAgentVersion`.
- T3 Code reads an Antigravity child's work from agy's local session store.

The Agent Client Protocol has a subagent section (verified at
`agentclientprotocol.com/protocol/v1/subagents`): a client that advertises
`clientCapabilities.subagents: {}` receives `subagent_update` on the parent
session, with the child's own `sessionId`, a title and a state of `running`,
`idle` or `requires_action`; the child's messages, tool calls and permission
requests then carry the child's id. agy 1.5.24 does not advertise it.

## What the adapters do today

- **Codex** (verified): both subagent item types fall through to a notice that
  reads "Codex activity: <type>" (`crates/bytebite-code-codex/src/lib.rs:1677`).
  Reported: notifications from another thread id are ignored and its blocking
  requests are refused.
- **Claude Code** (reported): child tool calls become ordinary tool Items in
  the parent Turn with nothing linking them to the `Agent` call. Background
  agents already appear as background tasks (`is_backgrounded`,
  `crates/bytebite-code-claude/src/background_task.rs:123`, verified).
  `task_progress` is not handled.
- **Antigravity** (reported): the subagent tool call is a generic tool Item,
  and unknown update kinds are ignored.
- The background-task model (`bytebite-code-contracts/src/background_task.rs`) has an
  `Agent` kind but no parent or child identity, no per-child activity and no
  nesting.

## T3 Code's model

Reported from `CodexAdapterV2.ts`, `ClaudeAdapterV2.ts` and
`docs/orchestration-v2/core-graph-and-data-model.md`:

- Each Codex receiver thread and each Claude task becomes a child with its own
  entry in the parent Turn, placed where the launching call was.
- Only the root's completion ends the parent Turn. A child can finish before or
  after it, and a late progress frame cannot reopen a finished child.
- After the parent Turn settled, child events are still routed by the child's
  own id.
- Two things come from files, not from the stream: members of a Claude
  workflow, read from transcript files, and live output of Claude background
  tasks, read from a private output file.

## T3 Code's presentation

Component names verified to exist under `apps/web/src/components/chat/`; the
description of what they draw is reported.

- **A row in the parent conversation** for every child, provider-native or
  app-owned: the provider's avatar with a status dot, a title, one muted line
  (progress while running, the result when settled), a status label and a live
  timer. Clicking opens the child's own conversation. Adjacent children
  collapse into "N subagents". There is no inline transcript.
- **The child's own conversation.** A provider-native child has no composer; a
  bar says it "Runs on its own" (`ProviderSubagentBar.tsx`) with a way back to
  the parent. A delegated child is an ordinary conversation with a composer.
  Antigravity's children open a read-only dialog (`NativeChildWorkDialog.tsx`).
- **A child's approval shows above the parent's composer** as "Approval needed
  from <child>" (`ChildThreadApprovals.tsx`), with the actions inline; the
  answer goes to the child.

## What the app has today

Reported: the timeline has a background-task row with an agent kind, a running
ring, an elapsed label and Stop (`session-timeline/background-task-row.tsx`).
The sidebar row has a child-Sessions toggle and a nested level, and the mapping
sets `childCount: 0` (verified, `screens/session-list-mapping.ts:35`).
[Surfaces](../design/surfaces.md) says child Sessions expand under their
parent. No fixture specifies a child-work entry in the timeline. The glossary
already separates a provider-native subagent from a delegated task.

## Still to probe

- Several children at once, and a child that starts a child, on each provider.
- Codex on a model of another multi-agent version, and a child that outlives
  the parent Turn.
- Claude Code: a child's question, and what decides foreground or background.
- Antigravity: whether the child id prefix also marks the child's text when it
  streams any, and what a failed or stopped child looks like.
- OpenCode: a real Turn with its child-session capability switched on.
