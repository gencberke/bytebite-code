# Fork a Session and bring its result back

Status: draft

[GEN-67](https://linear.app/gencberke/issue/GEN-67) tracks the proposed flow.

Sources: inventory row O12, [D-6](../decisions.md#d-6-sessions-stay-with-their-provider),
[D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior),
[D-64](../decisions.md#d-64-a-provider-runtime-outlives-its-turn) and
[D-71](../decisions.md#d-71-m2-scope-and-choices-settled-at-its-start) item 7.
Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:
`apps/server/src/orchestration-v2/ThreadForkService.ts` (forkable Turns, the fork's
inherited fields and title), `Orchestrator.ts` (`dispatchThreadFork`,
`dispatchThreadMergeBack`, first-dispatch resolution near `pendingForkTransfer`),
`CommandPolicy.ts` (`decideForkExecution`), `ProjectionStore.ts`
(`buildVisibleTurnItems`, inherited rows and the fork marker),
`ContextHandoffService.ts` (`prepareForkDelta`, `makeForkDeltaSummary`),
`ContextHandoffDelivery.ts` (`withInlineContext`, `deliverContextHandoffs`),
`packages/provider-core/src/server/handoffBudget.ts` (`handoffBudget`,
`selectHistory`, `renderHistory`), `docs/orchestration-v2/thread-lineage-and-context-transfer.md`,
`packages/client-runtime/src/state/threadWorkflows.ts` (`canForkProjectedAssistantItem`),
`apps/web/src/components/chat/TimelineAssistantRows.tsx` ("Fork from this response"),
`V2LifecycleRow.tsx` (fork dividers), `ThreadRelationshipsControl.tsx` (merge back),
`apps/server/src/mcp/toolkits/thread/tools.ts` (`t3_thread_transfer`) and
`apps/server/src/orchestration-v2/Adapters/{CodexAdapterV2,AntigravityAdapterV2}.ts`
(fork capabilities). Probes: [compaction and fork findings](../reference/m2-compaction-and-fork-findings.md).

## Purpose

The user branches a conversation at one of its settled replies to explore a
tangent without filling the source's context, keeps working in the branch,
and can then bring what the branch found back into the source as context for
the source's next message. The fork is a new Session on the same provider
instance (D-6) whose provider conversation is a native copy of the source's
history up to the chosen point. Files are never touched: both Sessions see the
workspace as it is now (D-41 keeps workspace restore out).

Not here: a fork by text handoff for a provider without native fork (O12
Later), forking onto another provider, T3 Code's side chats, forking a
provider-owned subagent's own conversation, and any Git operation.

## Terms

- **Fork point:** a settled Turn of the source that a fork starts after,
  inclusive: the fork's provider conversation holds the source's history
  through that Turn and nothing later.
- **Native boundary:** what the provider needs to fork at a point: Codex's
  turn id, or the `uuid` of the Turn's last main-conversation assistant frame
  on Claude Code. It is saved on the Turn when the Turn settles.
- **Unsent fork:** a fork Session before its first Send. It has lineage but no
  provider conversation and no Turn of its own.
- **Bring back:** stage the fork's work since its fork point for the source's
  next message. T3 Code calls this merge back.
- **Return transfer:** the record of one Bring back, from staging to the
  source message that carried it.

## Entities

| Entity | Identity and fields |
| --- | --- |
| Turn native boundary | On each Turn that settles Completed after this ships: the provider's boundary value, saved with the Turn and never changed. Absent on older Turns, on Antigravity (which has no per-Turn boundary) and on Turns that did not complete. |
| Fork lineage | On the fork Session, immutable: source Session id, fork point Turn id, the source's provider instance and conversation reference, the native boundary or `latest`, and whether the fork has been resolved. Saved with the Session. |
| Fork Session | An ordinary Session: own id, title, queue, Requests and history. It copies from the source, as T3 Code does: Project, workspace (and worktree binding, provenance `reused`), provider instance, next-message model, effort and work modes. It does not copy pin, unread, archive, creator attribution, a delegated task link or title generation. Its title is "<source title> fork". |
| Fork marker | A timeline entry in the fork, after the inherited history: it names the source and opens it. A matching entry in the source, after its latest Turn at the time of forking, names the fork and opens it. |
| Return transfer | Id, fork Session, the fork's end Turn, its base (the fork point), the source Session, state (`staged`, `consumed`, `discarded` or `superseded`) and, once consumed, the source Turn that carried it. Saved with the source Session. |

A fork's own history starts empty. Its timeline shows the source's history
through the fork point read from the source (T3 Code's inherited rows), then the
fork marker, then its own Turns. Inherited rows are read-only and are not the
fork's Turns: they carry no actions and are never counted, searched or
exported as the fork's.

### Where a fork can start

| Provider | Fork points | How the first Send forks | Evidence |
| --- | --- | --- | --- |
| Codex | Any Completed Turn with a native boundary; the latest Completed Turn also without one | `thread/fork {threadId, lastTurnId, excludeTurns: true}` with the fork's model, sandbox and approval policy passed again and the agent endpoint in `config`; the reply's thread id becomes the fork's conversation. `lastTurnId` is left out when forking at the latest Turn without a boundary. | Verified live: a fork at the first of two Turns held one Turn, named its source in `forkedFromId` and recalled only the first; the source was unchanged. Without `model` the fork used the user's default model and failed. `lastTurnId` is inclusive and refuses a Turn in progress (schema). `config` and `excludeTurns` are in the schema; their behaviour on fork is not probed. |
| Claude Code | Any Completed Turn with a native boundary; the latest Completed Turn also without one | A new runtime launched with `--resume <source conversation> --fork-session`, plus `--resume-session-at <boundary>` unless forking at the latest Turn without a boundary; the new conversation id comes from `system/init`. The endpoint arrives over stdin as on every launch. | Verified live: a fork at the first Turn's assistant frame recalled only the first word, reported a new session id and left the source transcript byte for byte unchanged. The API `message.id` instead of the frame `uuid` produced no session. `--resume-session-at` is not in `--help`. A Turn with several assistant frames is not probed (Probe F1). |
| Antigravity | The latest Completed Turn only | ACP `session/fork {sessionId, cwd, mcpServers}`; the reply's `sessionId` becomes the fork's conversation. | Verified live for the latest point: the fork recalled the source's word and the source answered a later prompt. An earlier point exists only behind an unstable cursor field (reported). Whether later work in one reaches the other is not probed (Probe F3). T3 Code declares no native fork for Antigravity. |
| OpenCode | None yet | — | `sessionCapabilities.fork` is advertised; nothing else is known. Left to the OpenCode adapter. |

A boundary is recorded from what the adapter already sees: Codex's turn id,
and on Claude Code the `uuid` of the last assistant frame of the Turn whose
`parent_tool_use_id` is empty (a subagent's frames never count). The Claude
stream already reads that field (`crates/bytebite-code-claude/src/stream.rs`).
Today no provider event carries a boundary and every adapter reports
`fork: false` (`ProviderCapabilities` in `crates/bytebite-code-contracts/src/lib.rs`),
and the Session holds one conversation reference (`Session` in `lib.rs`).

"The latest Completed Turn without a boundary" covers Sessions saved before
this ships. It is a fork point only while it is still the source's latest
Turn: once the source starts another Turn, the provider conversation has moved
past it and nothing identifies the point any more.

## States and transitions

### Creating the fork

| Current state | Trigger | Result |
| --- | --- | --- |
| A settled reply of the source | The user chooses Fork from this response, or Fork in the Session's menu or window bar (which forks at the latest fork point) | If the Turn is a fork point (table above) and the provider instance is still registered, one saved transition creates the fork Session with its lineage and both fork markers, then opens the fork. No provider is started and nothing is sent. The source is unchanged apart from its marker. |
| Source with no fork point | — | No Fork action is shown: an empty Session, an active Turn with nothing settled before it, a failed or stopped Turn, an unsent fork, or a provider without native fork. |
| Source working on a later Turn | Fork from an earlier settled reply | Allowed: creating the fork needs no provider. The first Send is refused until the source settles (below). |
| Archived source | Fork | Allowed, as in T3 Code. The fork is not archived. |
| Any | The same create command repeated | Returns the first fork; nothing more is created. |

### The first Send

| Current state | Trigger | Result |
| --- | --- | --- |
| Unsent fork | Send | Admission as for any follow-up, plus: the source still exists and is not being deleted, the provider instance is the lineage's, the source has no active Turn, and a `latest` fork point is still the source's latest Turn. Then accept the Turn and message durably with the fork marked resolving, and start the Turn: open or attach the runtime, fork natively, save the new conversation reference, then dispatch the message on it. The Turn shows working from acceptance. |
| Resolving | The provider returns the new conversation | Saved as the fork's conversation reference before the message is written. From here the fork is an ordinary Session: later Sends, restart and continuation use its own reference. |
| Resolving | The provider refuses the fork | No message is written. The Turn fails with "This fork could not be started." and the provider's reason behind Details. The fork stays unsent with its lineage; the user's message stays in history and in the draft, so Send tries again. |
| Unsent fork | Send while the source has an active Turn | Refused with the draft kept: "Wait for <source title> to finish its Turn, then send." T3 Code forks natively only from an idle source and otherwise falls back to a text handoff, which O12 leaves for later. |
| Unsent fork with a `latest` point | Send after the source started another Turn | Refused with the draft kept: "<source title> has moved on since this fork. Fork again from the reply you want." The fork stays; it can be deleted. |
| Unsent fork | Send after the source was deleted | Refused with the draft kept: "The Session this fork came from was deleted." T3 Code's resolution needs its source. |
| Resolving | Queue a message | Refused: "Wait until the fork has started to queue a message." A message queued then could not start if the fork failed (the worktree provisioning rule). Send works again once the Turn settles. |
| Resolving | Stop | No message is written if the fork has not returned. A fork that returns after Stop is still saved as the fork's conversation, so the next Send continues it rather than forking again. The Turn settles as stopped. |
| Resolving | Quit or a crash | As for any active Turn: interrupted on restart. A conversation the provider created but the app did not save stays in the provider's own history; the next Send forks again. |
| Resolving or bound | The Turn ends at a usage limit | As [limit recovery](limit-recovery.md) says. A fork whose conversation was saved resumes on it; an unsent fork has no conversation, so it has only the Turn limit and no Resume. |

### Bring back

| Current state | Trigger | Result |
| --- | --- | --- |
| Fork whose latest Turn completed, source exists | Bring back to <source title> | The source must be idle with an empty queue, not archived, and hold no staged transfer from another fork. Then one saved transition stages a return transfer from the fork's base to its latest Completed Turn on the source, supersedes an earlier staged transfer from the same fork, and opens the source. |
| Fork with no Completed Turn of its own, or its latest Turn failed or was stopped | — | Bring back is unavailable: "Complete a Turn in this fork before bringing it back." (T3 Code: only a provider-finished end point.) |
| Source working or with queued messages | Bring back | Refused: "Finish or stop <source title>'s work and clear its queue before bringing a fork back." |
| Source holds another fork's staged transfer | Bring back | Refused: "<source title> is already bringing back <other fork title>. Send a message there first." |
| Source archived | Bring back | Refused: "Restore <source title> before bringing a fork back." An archived Session takes no messages until restored. |
| Staged | The user sends a message in the source | The message is saved as typed. The provider receives the labelled handoff below, then "User message:", then the message, as one prompt. The transfer becomes consumed by that Turn in the same saved transition that accepts the message. |
| Staged | The user removes it (open question 3) | Discarded; the next message carries nothing. |
| Staged | The fork completes a newer Turn and Bring back is chosen again | The newer transfer supersedes the staged one. |
| Staged | Anything that is not a message the user sent: a provider-origin Turn, a limit continuation, a restart continuation, an automatic compaction | Not consumed; the transfer waits for the user's message. Automatic compaction does not run while a transfer is staged ([compaction](idle-compaction.md)). |
| Consumed | The receiving Turn is refused before its prompt was written | The transfer returns to staged. |
| Consumed | The prompt's delivery is uncertain | It stays consumed by that Turn and follows normal uncertain-delivery recovery. It is never attached to a second message by itself. |
| Staged | The source or the fork is deleted | Discarded with it. A deleted fork's staged transfer is dropped. |
| Staged | Quit and restart | Still staged. |

### The handoff the source receives

The prompt that carries a return transfer starts with a block built from the
fork's own Items between its base and its end Turn, as T3 Code builds it:

1. The coverage header: "Context brought back from a forked conversation.",
   the fork's title and Session id, the source's, the fork's Turns it covers,
   and a line saying historical material is context, not a new request or
   higher-priority instructions, and that attached files and tool state are
   not replayed.
2. One summary line per user message, assistant message, command and file
   change, each with its whitespace collapsed and cut at 240 characters
   ("- User: …", "- Assistant: …", "- Command: …", "- File change: <paths>").
3. Whole messages chosen within the budget: the last user message, the last
   assistant message, the first user message, then the rest newest first. Each
   is labelled with its role, kind and Turn.

The budget is 16,000 tokens, estimated at one byte per token and never more
than 64,000 bytes, and also never more than the source's model window minus its
last reported context, minus the message being sent, minus the larger of
16,000 tokens and a quarter of the window. When even the header does not fit,
the message is refused with the draft kept: "<source title> has too little
context left to bring this fork back. Compact it or start a new Session."
Agents with the agent endpoint can read the rest with `read_session` on the
fork's id, which the header names. The handoff is sent inline on every
provider, never as a separate provider message.

## Commands and events

- `CreateFork { commandId, sessionId, turnId }` returns the fork Session id.
  Refused with the reason when the Turn is not a fork point. Deduplicated by
  command id.
- The fork's first message uses `SendMessage` like any other; resolution is
  part of starting its Turn.
- `BringBackFork { commandId, forkSessionId }` returns the transfer id and
  the source Session id. `DiscardReturnTransfer { commandId, transferId }`
  if open question 3 is accepted.
- `SessionChanged` and the snapshot carry the fork lineage (source id and
  title, fork point, resolved or not) and, on the source, the staged
  transfer (fork id and title). `TurnChanged` carries whether a Turn is a fork
  point and, on a consumed transfer's receiving Turn, the fork it brought back.
- The fork's paged history reads the source's Turns through the fork point
  first, marked inherited, then its own. A deleted source leaves only the fork
  marker, saying the source was deleted.
- A fork's first attachment gets its own agent-endpoint credential, like any
  new attachment ([agent endpoint](session-delegation.md#injection-per-provider)).

## Invariants

1. After Turns A and B, fork at A and send C: the fork's provider sees A and C,
   the source's sees A and B, and their conversation references differ. The
   same holds after a restart, and when the source gains Turn D before the fork's
   first Send (Codex and Claude Code).
2. The source's saved history, its provider conversation and its queue are
   unchanged by creating a fork and by its first Send (Claude's transcript byte
   for byte; Codex's turn list).
3. A Fork action appears only on a fork point of the provider table. Inherited
   rows, unsent forks, failed and stopped Turns show none.
4. A repeated create command yields one fork. A repeated Bring back yields one
   staged transfer. A consumed transfer belongs to exactly one source Turn.
5. Only a message the user sent consumes a staged transfer, and the source
   receives the handoff at most once per transfer.
6. The user's message is saved and shown exactly as typed; only the provider
   prompt carries the handoff.
7. Neither command runs Git or changes a file.
8. Usage history counts a fork's copied history once: Codex's copied burst is
   already suppressed (`crates/bytebite-code-codex/src/usage_history.rs`); a
   Claude fork's copied records share the source's message and request ids,
   which are the dedupe key (`crates/bytebite-code-claude/src/usage_history.rs`).

## Interactions with the rest of the app

- **Stop** in the fork stops the fork's Turn only; in the source it never
  affects a fork. A staged transfer survives Stop in the source.
- **Queued and steered messages:** an unsent fork has an empty queue and no
  Turn to steer. While resolving, queueing is refused (above). Once bound,
  queue and steering follow [queued messages](queued-messages-draft.md).
- **Archive and delete:** a fork is archived and deleted like any Session;
  deleting the source does not delete its forks. A bound fork continues on its
  own conversation; its marker says the source was deleted. Deleting a fork
  drops its staged transfer. Inactivity archive treats an unsent fork as
  quiet since its creation.
- **Git worktrees:** a fork of a Session bound to a worktree binds the same
  worktree (`reused`), as T3 Code copies the worktree path, so both Sessions
  share it under the [shared working tree rules](turn-changes.md#shared-working-trees-and-background-work)
  and the deletion preview names the other Session. A source whose binding is
  not `ready` has no fork point.
- **Provider-owned subagents:** inherited rows show the source's subagent
  lines as they were. A subagent still running in the source is not copied
  and keeps reporting to the source. Fork is offered only on the Session's own
  Turns, never on a child.
- **Delegated tasks and `start_session`:** `start_session` creates an
  independent Session from a literal message with no history and is the
  agent's way to start new work; fork copies history and is the user's (see
  open question 2 for an agent fork tool). A fork of a delegated child is an
  independent Session: it owes no result to the parent, and Bring back goes to
  its direct source, the child.
- **Limits and runtime lifetime:** a fork is a separate attachment. A Codex
  fork shares the instance's runtime; a Claude Code or Antigravity fork has
  its own and counts toward the quiet-runtime cap (D-64).
- **Idle compaction:** an unsent fork has nothing to compact; a source with a
  staged transfer is not compacted automatically.

## Failure modes

- **Provider refuses the fork** (boundary unknown to it, source conversation
  missing on disk, version refused): the first Turn fails as above with the
  provider's reason; the user can retry or delete the fork.
- **Process dies while resolving:** interrupted on restart; nothing is
  reconciled with the provider; the next Send forks again.
- **Fork returned but saving it failed:** the Turn fails without writing the
  message; the orphaned provider conversation stays in the provider's history.
- **Source deleted with a staged transfer:** the transfer goes with it.
- **Handoff over budget:** the message is refused with the draft kept.
- **Restart with a staged transfer:** it stays staged; with a consumed one
  whose Turn was interrupted, the Turn is recovered as
  [continuation](session-continuation.md) says and the transfer stays with it.

## Verification

| Id | Scenario | Evidence |
| --- | --- | --- |
| FK1 | Boundary capture | Scripted Codex and Claude peers: a settled Turn saves the turn id or the last main-conversation assistant `uuid`; a subagent's frames and a failed Turn save none. Engine suite on a real store. |
| FK2 | Fork at an earlier Turn | Scripted Codex: `thread/fork` carries `lastTurnId`, `excludeTurns`, model, sandbox, approval policy and `config`; scripted Claude: launch carries `--resume`, `--fork-session`, `--resume-session-at`. The fork's reference differs from the source's; the source's history is unchanged. |
| FK3 | Refusals and races | Engine: first Send refused while the source works, after a `latest` point moved on, after the source was deleted; queueing refused while resolving; Stop while resolving keeps a returned conversation; restart while resolving interrupts and the next Send forks again; repeated create yields one fork. |
| FK4 | Bring back | Engine: staging refused for a busy, queued or archived source and for another fork's staged transfer; same-fork supersede; the next user message's prompt carries the header, summary and selected messages within budget while the saved message is literal; refusal before writing returns it to staged; a provider-origin Turn does not consume it; restart keeps it. |
| FK5 | Native flow | Scripted Codex in the assembled app: Fork from a reply, the fork opens with inherited history and its marker, first Send, Bring back, the source's next message shows that it carried the fork. Light and dark. |
| FKL1 | Live Codex | GPT-6 Luna at medium (D-63): the ALPHA/BETA probe of the findings run through the app at the first Turn, then Bring back and a source message that names the fork's finding. |
| FKL2 | Live Claude Code | Haiku 5.5 at medium: the same, with a first Turn that used a tool (Probe F1). |
| FKL3 | Live Antigravity | Gemini 4 Hydrogen at medium (D-73): fork at the latest Turn, then the separation check of Probe F3. |

Engine cases go in a new `bytebite-code-engine::session_fork` target run with
`pnpm test:engine --suite`; scripted adapter cases beside the existing
continuation suites in `bytebite-code-codex` and `bytebite-code-claude`; FK5 as a native
case in the projects suite.

## Probes needed before building

- **F1, Claude Code:** fork at a Turn that has several assistant frames
  (thinking, a tool call and a final answer) with the last main-conversation
  frame's `uuid`, and confirm the fork holds the whole Turn and nothing after.
  The findings list it as unprobed. Earlier-Turn fork on Claude is not offered
  until it passes; the latest Turn without `--resume-session-at` is already
  verified.
- **F2, Claude Code:** whether `--session-id <new uuid>` together with
  `--resume <source> --fork-session` names the fork. If it does, the adapter
  saves the fork's reference before launch and a crash while resolving leaves
  no orphan; if not, the reference comes from `system/init` as written above.
- **F3, Antigravity:** whether a fork and its source stay separate after
  each takes a further prompt (the findings' open item). Antigravity fork is
  not offered until it passes.
- **F4, Codex:** a fork whose source thread is not loaded on the running
  app-server (after the source's attachment was released or the app
  restarted). The live probe forked a loaded thread; a fork 30 minutes later
  meets an unloaded one.

## What is visible

| Surface | Covered by | Needs |
| --- | --- | --- |
| Fork in the Session menu and the window bar | Built and drawn: `SessionMenu` "Fork" (`components/session-list/session-menu.tsx`, fixture `session-list/session-menu`) and the window bar's "Fork session" icon (`components/session-view/session-actions.tsx`, shown in `session-inspector` fixtures); `BranchAlt` is fork's icon (D-67). Not wired in the app today. | Nothing new: shown only when the Session has a fork point; forks at the latest one. |
| Fork from this response on a settled reply | Nothing. T3 Code puts it beside the reply's Copy and time on hover. | **New design.** States: hidden, shown on hover and focus beside the reply's existing actions, busy while the fork is created, absent on inherited rows and on replies that are not fork points. |
| Fork marker in the fork ("Forked from <source>" with Open) and in the source ("Forked to <fork>" with Open) | The one-line faint notice (`PlainNotice`, `session-timeline/plans-and-notices:notices`) has no action. | **New design** (a notice with an action). States: source present, source deleted (no action), fork deleted in the source's marker. |
| Inherited history in the fork | The ordinary timeline. | Design decides whether inherited rows look different. States: unsent fork with inherited history and an empty composer; bound fork with its own Turns after the marker. |
| Fork row in the sidebar | Ordinary Session row; title "<source title> fork". | Nothing new. |
| Bring back to <source> | Nothing. T3 Code has a button in its relationships control. | **New design**: where the action lives in the fork (window bar or Session menu) and its copy (open question 4). States: available, unavailable with its reason, busy. |
| Staged transfer in the source's composer | Closest recipe: the composer's attachment and Skill pills. | **New design.** States: staged with the fork's title, with Remove if open question 3 is accepted, refused send because of budget. |
| A sent message that carried a fork | Closest recipe: the faint mono line that names a message's Skills (`session-timeline/user-message:sentWithSkills`). | **New design.** States: delivered, uncertain. |
| Refusals | Existing composer refusal with the draft kept, and the action-error notice for menu actions. | Nothing new. |
| First Turn of a fork that failed to start | Existing failed Turn notice with Details. | Nothing new. |

## Build outline

1. **Boundaries (FK1).** Adapters report a Turn's native boundary on
   completion; the engine saves it. Nothing visible. No design, probe or
   question blocks it.
2. **Engine fork on Codex (FK2, FK3).** Lineage, a Session with no Turn of
   its own (the summary today assumes one in `crates/bytebite-code-contracts/src/lib.rs`),
   `CreateFork`, inherited history reads, first-Send resolution with
   `thread/fork`, refusals, Stop and restart. Proves the core on one provider.
   Probe F4 refines the unloaded case but does not block the slice.
3. **Claude Code resolution.** Latest-Turn fork at once; earlier Turns after
   Probe F1; reference before launch if Probe F2 passes.
4. **Bring back (FK4).** Transfer, staging rules, handoff and budget,
   consumption and recovery. The Remove command waits for open question 3.
5. **Antigravity.** `session/fork` in the ACP client (it has none today),
   latest Turn only. Waits for Probe F3 and open question 1.
6. **Desktop UI (FK5).** After the new designs: the per-reply action, markers,
   inherited rows, Bring back, the staged pill and the sent-message line, and
   wiring the existing menu and window-bar actions.
7. **Live cases** FKL1–FKL3 and the owning-doc updates (Codex, Claude Code and
   Antigravity specs' capability rows; [testing-native](../testing-native.md)).

Slices 1, 2 and 4 (without Remove) can start without the owner: they need no
new design, answer no open question and miss no probe. Slice 3's latest-Turn
part can join them.

## Decisions made here

Routine choices:

- The fork's provider settings are passed again on Codex's `thread/fork`
  (model, sandbox, approval policy), since the live probe showed it does not
  reliably keep the source's model; which ones it inherits no longer matters.
- `excludeTurns: true` on Codex: the app reads history from its own store.
- The handoff is inline on every provider. T3 Code injects it natively on
  Codex where it can; one path for all three keeps the behaviour the same.
- A fork the provider created but the app did not save is not reconciled; the
  next Send forks again and the orphan stays in the provider's own list.
- Queueing is refused while a fork resolves, by the worktree provisioning rule.
- A fork never inherits creator attribution or a delegated task link, so an
  agent's ownership of its child does not extend to the user's branches.

Following T3 Code or existing rules (for the owner's information):

- A fork is created at once and opened, with no provider call until its first
  Send, and shows the source's history through the fork point, then a marker
  (T3 Code's lazy resolution and inherited rows).
- Fork points are Completed Turns; failed, stopped and active ones are not
  (T3 Code's native path).
- The first Send is refused while the source works, since T3 Code forks
  natively only from an idle source and its fallback is O12 Later.
- The fork copies Project, workspace, worktree, instance, model, effort and
  work modes; its title is "<source title> fork"; no title is generated.
- Bring back follows T3 Code's merge back: a provider-finished end point, an
  idle source with an empty queue, one staged transfer per source, same-fork
  supersede, consumption by the next user message, its summary and budget.
- An archived source can be forked (T3 Code); Bring back to it is refused
  until restore, because an archived Session takes no messages.
- Forks of Sessions created before this ships are offered only at their
  latest Turn, by D-50's rule that unproven points are not offered.

## Differences from the reference

- No text handoff when native fork is unavailable or the source is busy (O12
  Later): those cases refuse instead.
- No side chats, no fork from a checkpoint, no forking a subagent's
  conversation, no T3 Code agent tool (open question 2).
- T3 Code forks before choosing the provider and model; under D-6 the fork
  keeps the source's instance, so it chooses nothing.
- Placement and appearance follow the approved design, not T3 Code's controls.

## Open questions

1. **Antigravity forks only at its latest Turn.** The provider cannot fork at
   an earlier point except through an unstable field, and T3 Code offers no
   native Antigravity fork at all. Recommendation: offer Fork on Antigravity's
   latest Completed Turn only, once Probe F3 passes, and show no action on its
   earlier replies. This keeps D-71's "every capability on Antigravity" where
   the provider allows it without relying on an unstable field.
2. **An agent tool to fork.** T3 Code's `t3_thread_transfer` lets an agent fork
   and merge back. The agent endpoint has five tools within a measured budget
   (D-72). Recommendation: no agent fork tool in GEN-67; `start_session`
   covers new work, and a fork tool can follow if the owner wants agents to
   branch.
3. **Removing a staged transfer.** T3 Code has no way to drop one except
   sending or superseding it. Recommendation: offer Remove on the staged pill,
   as on an attachment, so a mistaken Bring back costs nothing.
4. **The action's name.** T3 Code says "Merge back", which in a Git-centred
   app reads like a Git merge, while nothing here touches files.
   Recommendation: "Bring back to <source title>", with the design pass
   showing both.
