# Provider-native subagent progress

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/orchestration-v2/{SubagentProjection.test,Adapters/CodexAdapterV2,Adapters/ClaudeAdapterV2}.ts` and `apps/web/src/components/chat/ProviderSubagentBar.tsx`.

## Purpose

GEN-68 (O13) lets the user follow provider-owned work inside the originating Session and reopen its saved progress. The provider controls execution. GEN-69 separately defines children the app launches.

## Entities

Each child has an owning Session, originating Turn, provider conversation, stable child reference and first-seen order. Retain the reported description, status, latest progress and result when available. Each child activity has its own identity under the child. Runtime generation fences live writes. An invocation may address several children or interact with one child repeatedly.

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| Unseen | Recognized spawn or provider evidence linking child and parent | Add one child under the originating Turn. Allow a first observation already terminal. |
| Observed | Work starts, progress or nested tool update | Update that child in place. Keep siblings in first-seen order. |
| Running | Provider reports completed, failed or stopped | Persist reported outcome. Await the parent's own terminal signal independently. |
| Running | Parent finishes while provider reports continuing background work | Keep the child addressable. Route later evidence to its original Turn under D-64. |
| Running | Stop, runtime death or loss of observation | Stop follows normal parent control. Show stopping while awaiting confirmation. If tracking ends without an outcome, record last observation and unknown outcome. |
| Unknown | Authoritative snapshot or correlated terminal event | Reconcile the child without reopening the parent Turn. |

## Commands and events

Opening or expanding a child reads its saved activities. The adapter reports child identity, parent identity, event identity/order when available, status, descriptive fields and changed activities. Parent Stop addresses the current Turn. Acknowledging a request continues to use its original provider request identity.

## Provider evidence and existing foundation

Installed Codex 0.172.0 contains the app-server item `collabAgentToolCall` with `senderThreadId`, `receiverThreadIds` and `agentsStates`. Use each receiver thread as child identity once positively linked. A completed spawn, wait or send tool item describes the call. Use the receiver's reported state to settle the child. The shared process also carries unrelated Sessions. Preserve the foreign-thread gate in `sphyrna-codex/src/lib.rs` for root ingestion.

Claude Code 2.1.330 stream-JSON identifies an Agent/Task invocation by its tool-use ID. Nested messages can carry `parent_tool_use_id`. System task frames may bind a distinct task ID to a tool-use ID, then supply progress and a final notification. Route the corresponding tool result by invocation ID. A background launch acknowledgement establishes continued work. Only a terminal notification or definitively synchronous result settles it. Generic task notifications can describe shell work. Require evidence of an agent invocation before classifying them. The installed executable describes optional forwarding of child text. Show only content actually received in the configured stream.

`sphyrna-claude/src/stream.rs` already partitions partial messages by parent tool-use ID. Its background task and prompt result handlers already distinguish some task notifications from root results. The engine currently has Turn Items, background tasks, history and live events. Add a persisted child projection and nested activity mapping for the real timeline. Confirm the installed frame variants on both providers before advertising detailed progress.

## Invariants

- Two receivers in one Codex call produce two children. A later wait on the same receiver updates the same child.
- Interleaved Claude siblings with identical block indexes retain separate text and tool output. Nested text never appends to the parent reply.
- Duplicate final frames or stream and completed forms of the same item yield one result. Late older progress cannot regress a terminal state.
- Opening saved history after restart reproduces child order and outcomes. A child's success, error or cancellation cannot settle the parent's Turn or answer a sibling's request.

## Failure modes

Ignore unattributed events for parent projection. A progress frame lacking identity cannot create a new child by title. Keep previously known fields when an update omits them. Fence stale process generations. After process death, restore saved states and reconcile live work only from current provider evidence. Missing output stays unavailable.

## Differences from the reference

T3 also infers some Claude workflow progress from local transcripts. Sphyrna's current adapter boundary is the CLI stream. Native progress requires no provider switch or app-owned child runtime.

## Open questions

Antigravity is in scope beside Codex and Claude Code (D-71); what `agy acp` reports about its subagents is not yet examined ([GEN-68](https://linear.app/gencberke/issue/GEN-68)).

Should progress include transcript-derived Claude details when stream events omit them? Recommend stream-reported details for M2. They preserve attribution without a second reader following private transcript files.

Research of 2026-12-06: [provider subagents and child work](../reference/m2-provider-subagents-findings.md). What each provider really emits still needs a Turn that uses a subagent.
