# Provider subagents and child work in the conversation: findings

Research for [GEN-68](https://linear.app/gencberke/issue/GEN-68), which also
sets the presentation for delegated children
([GEN-69](https://linear.app/gencberke/issue/GEN-69)), 2026-12-06. Observations,
not acceptance. Installed versions: codex-cli 0.172.0, Claude Code 2.1.330, agy
1.5.24, opencode 2.4.2. T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.

Each statement is marked **verified** (the lead session read the primary source
or ran the probe itself) or **reported** (from a read-only subagent, not
repeated). No provider Turn with a subagent was run, so what each provider
really emits is unconfirmed throughout.

## What each provider can report

| Provider | Surface | Identity | Status |
| --- | --- | --- | --- |
| Codex | Thread items `collabAgentToolCall` (`tool` is one of `spawnAgent`, `sendInput`, `resumeAgent`, `wait`, `closeAgent`, `sendMessage`, `followupTask`, `interruptAgent`, `listAgents`; with `senderThreadId`, `receiverThreadIds`, `prompt`, `model`, `agentsStates`) and `subAgentActivity` (`kind`, `agentThreadId`, `agentPath`, `model`). | A child is a thread of its own: `Thread` has `parentThreadId`, `agentNickname` and `forkedFromId`. | verified in the generated schema |
| Claude Code | The `Agent` tool call, child frames with `parent_tool_use_id`, and system frames `task_started`, `task_progress`, `task_updated`, `task_notification`. `--forward-subagent-text` is off by default. | `task_id` and `tool_use_id`. | flag verified in `--help`; the rest reported |
| Antigravity | `initialize` advertises nothing about subagents. | None over ACP. | verified |
| OpenCode | `initialize` advertises `_meta["opencode/child-session-updates"]`. | Reported: `_meta["opencode/child-session"] {id, parentID, depth, title}`. | capability verified |

Reported, not verified:

- Codex notifications carry their own `threadId`, so child activity is
  attributed by thread, and `thread/read` can load a saved child. Which of the
  two item families a model emits depends on its `multiAgentVersion`.
- Claude Code by default forwards a direct subagent's tool calls but not its
  text. `task_notification` carries the status, a summary and the result, and
  can arrive after the parent Turn's `result`.
- Antigravity reports a subagent as an ordinary tool call titled
  `start_subagent` or `invoke_subagent`, with no child identity. T3 Code reads
  the child's work from agy's local session store instead.

The Agent Client Protocol has a subagent section (verified at
`agentclientprotocol.com/protocol/v1/subagents`): a client that advertises
`clientCapabilities.subagents: {}` receives `subagent_update` on the parent
session, with the child's own `sessionId`, a title and a state of `running`,
`idle` or `requires_action`; the child's messages, tool calls and permission
requests then carry the child's id. agy 1.5.24 does not advertise it.

## What the adapters do today

- **Codex** (verified): both subagent item types fall through to a notice that
  reads "Codex activity: <type>" (`crates/sphyrna-codex/src/lib.rs:1677`).
  Reported: notifications from another thread id are ignored and its blocking
  requests are refused.
- **Claude Code** (reported): child tool calls become ordinary tool Items in
  the parent Turn with nothing linking them to the `Agent` call. Background
  agents already appear as background tasks (`is_backgrounded`,
  `crates/sphyrna-claude/src/background_task.rs:123`, verified).
  `task_progress` is not handled.
- **Antigravity** (reported): the subagent tool call is a generic tool Item,
  and unknown update kinds are ignored.
- The background-task model (`sphyrna-contracts/src/background_task.rs`) has an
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

Each needs a real Turn that uses a subagent.

- Codex, on a model of each multi-agent version: which item family arrives,
  whether child items come on the same connection, whether the child's
  completion precedes the parent's, and which thread id a child's approval
  carries.
- Claude Code, foreground and background, with and without
  `--forward-subagent-text`: which child frames arrive by default, what
  `task_progress` carries, and whether a child's question or approval arrives
  as a control request. Blocked on 2026-12-06 by an expired CLI sign-in.
- Antigravity, with and without the subagent capability advertised: whether
  `subagent_update` or any child identity appears. Needs a model the owner
  allows.
- OpenCode: the same with its child-session capability switched on.
