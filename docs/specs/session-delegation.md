# Local Session communication and delegated tasks

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `docs/orchestration-v2/orchestrator-mcp-server.md`, `apps/server/src/orchestration-v2/{DelegatedCompletionDelivery.test,DelegatedTaskQuestionReactor,ThreadLaunchService}.ts`.

## Purpose

GEN-70 (R1, X1) gives a running agent a way to start an independent Session, address it later and exchange messages. GEN-69 (O14) adds a task with an owning parent, an explicitly selected child provider/model and a result owed to that parent.

## Entities

| Entity | Identity and ownership |
| --- | --- |
| Caller | The app binds a local invocation to Session, provider instance, runtime generation and current Turn. A provider-supplied Session ID cannot establish the sender's identity. |
| Independent Session | User-owned top-level Session with an address stable across rename, navigation and restart. Record creator attribution. Its lifetime, Stop and outcome are independent of its creator. |
| Message | Stable request ID scoped to sender, destination Session ID, literal body, dispatch mode, committed destination sequence and disposition. The sender can inspect its receipt. A reply is another addressed message. |
| Delegated task | Task ID, owning parent Session and originating Turn, child Session ID and initial Turn, brief, selected provider settings, workspace, status, outstanding request IDs and immutable final outcome. |
| Result delivery | A single logical transfer per task. Track publication, receiving parent Turn/message, acknowledgement or disposal separately from child execution. |

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| Independent creation requested | Local agent supplies initial message and launch settings | Validate caller and target, allocate top-level Session, persist address and start its own Turn. Parent history stays in the parent. |
| Message submitted | Destination exists and caller has access | Atomically order at destination and record receipt. Auto starts an idle Session, steers an eligible running Turn or queues a follow-up. Explicit queue preserves FIFO. An explicit steer unsupported by provider/state fails visibly. |
| Message accepted | Target stops, disappears or rejects dispatch | Show held, undeliverable, rejected or uncertain as appropriate. Accepted records survive restart. Only provider acknowledgement establishes delivery to a running Turn. |
| Task requested | Parent agent delegates | Atomically record task, lineage, child and initial brief. Default to parent settings and shared checkout. Validate requested instance/model before dispatch. Different provider with omitted model uses its first advertised model. A child may inherit or narrow the parent's permission level. |
| Queued/running | Child asks a question | Surface question with child/request identity. Blocking question changes task to waiting and releases a waiting caller. Nonblocking question leaves it running. A live answer resumes the child. An approval remains a user action in the child. |
| Running | Child's Turn ends | Await outstanding descendant tasks and associated follow-ups. Once settled, persist success and final reply or the actual failure/interruption. Later independent messages to the child cannot rewrite this result. |
| Published | Parent is waiting, working or idle | Return result through active wait when possible. Otherwise steer only where delivery is supported without interrupting tools, or enqueue a labeled parent follow-up. Wait timeout returns status and leaves child running. |
| Active task | Cancel | Record cancel intent, stop active child work and delegated descendants, hold queues, dispose automatic delivery. Report cancellation only when confirmed. Previously settled tasks retain their result. |
| Pending or delivered | App restarts | Restore task/receipt before enabling sends. Reconcile child and parent Turns independently. Resume outstanding delivery from durable state. |

## Commands and events

The transport-independent operations are create independent Session, send message, read status, delegate, read task, wait, cancel and answer an outstanding child question. Creation returns Session and initial Turn IDs. Send returns message ID and disposition. Delegate takes a request ID, literal brief, optional provider instance/model and workspace choice and returns task and child IDs. Child receives only the brief and selected settings. Task reads and cancellation require the owning parent or user. A wait pins one task. Its response distinguishes deadline, blocking question, pending approval and terminal result.

Report Session creation, recipient sequence, send disposition, task changes, open/closed requests and result delivery with stable IDs. The user can navigate between the parent task entry and child Session, inspect settings/workspace and pending requests, and see whether a result reached its parent. An independent recipient displays the sender without acquiring a parent task.

## Invariants

- Concurrent sends to one recipient acquire a single committed order. Repeating an identical sender request yields its first receipt. Reusing its ID with changed input fails. No content crosses to a third Session.
- Stopping an independent creator never cancels its peers. Only delegated descendants participate in task cancellation.
- A live child approval cannot be granted by the parent agent. A question answer must match the current request. An answered question suppresses any pending notice.
- A result observed by wait and replayed after restart produces one logical delivery. One Turn at a time per Session still applies on a shared checkout.
- An expired runtime credential, wrong parent or disallowed destination cannot mutate or disclose a task. Redact credentials from transcripts, logs and persistence.

## Failure modes

Persist request and destination mutation together before acknowledging. Replay unfinished commands by ID after a lost response. On provider death recover the affected Turn through the existing lifecycle, marking interrupted when continuation cannot establish completion. If the provider might have consumed an input, expose uncertain delivery and reconcile first. No automatic second dispatch on ambiguous acknowledgement. Preserve a child result for inspection when its parent is unavailable. A transport outage returns a retryable tool error without ending ordinary chat. An unavailable provider/model, wider permission level, stale grant or missing destination returns an explicit rejection.

## Existing foundation and differences from the reference

Session creation, permission requests, queues, instance selection, durable history and background-origin Turns already exist in the engine. Add caller binding, a local agent interface in both adapters, receipts, lineage, delivery recovery and real Session navigation. Both installed providers have MCP configuration surfaces (Claude CLI `--mcp-config`, Codex per-thread configuration). Sphyrna's shared Codex process requires per-Session isolation, including on resume/fork. Claude uses its native CLI in place of T3's SDK. A native subagent capability is unnecessary. Verify one cross-provider round trip and verify that a second Session cannot borrow its credential. Remote targets and outside-agent access are deferred.

## Open questions

- Decided on 2026-12-06 (D-72): one local MCP endpoint on the loopback interface serves every provider, with a credential bound to one Session and runtime and revoked on release, as T3 Code does. The owner had disliked MCP as an inefficient kind of tool, and chose it after the measurements. The [measurements](../reference/m2-agent-interface-findings.md) of 2026-12-06: five tools cost at most 725 tokens against a baseline of about 18,000 to 23,000; Claude Code accepts them over the stdio channel the adapter already holds and Codex as dynamic tools on its existing channel, both without a server, a port or a credential; Antigravity launches a stdio server passed at session start; a command-line tool cannot reach the app from Codex's sandbox. A call that waits must return within about a minute and be asked again, because Claude Code stops a call at 60 seconds by default and Antigravity at three minutes ([GEN-300](https://linear.app/gencberke/issue/GEN-300)).

Decided on 2026-12-06 (D-71), to be worked into the sections above when [GEN-69](https://linear.app/gencberke/issue/GEN-69) and [GEN-301](https://linear.app/gencberke/issue/GEN-301) start:

- An agent may address any Session, as in T3 Code. A Session it starts cannot have a wider permission level than its own (D-50).
- A delegated child on another provider shows in the parent's conversation and is at least as efficient and reliable as the provider's own subagents. Antigravity is a caller and a target like Codex and Claude Code.
