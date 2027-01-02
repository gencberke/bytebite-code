# Compact a Session's provider context

Status: agreed

[GEN-73](https://linear.app/gencberke/issue/GEN-73) and the [build outline](#build-outline) describe manual compaction and both automatic triggers, all built.

Sources: inventory row O17, [D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior),
[D-51](../decisions.md#d-51-queued-work-pauses-on-stop-and-recovery),
[D-64](../decisions.md#d-64-a-provider-runtime-outlives-its-turn) and
[D-71](../decisions.md#d-71-m2-scope-and-choices-settled-at-its-start) items 5 and 7.
Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:
`apps/server/src/orchestration-v2/IdleCompaction.ts` (eligibility, the 200,000
token floor, the two-minute lead), `IdleCompactionService.ts` (in-memory timers,
one compaction per completed Turn), `Orchestrator.ts` (no steering into a
compaction; a queued message sent now skips it, which this spec departs from),
`ProjectionStore.ts`
(`isSilentRunForShell`), `Adapters/ClaudeAdapterV2.ts` (`claudePromptCacheTtlMs`,
`claudeProviderTurnTokenUsage`), `Adapters/CodexAdapterV2.ts` (`compactThread`,
`emitCompactionItem`, restoring developer context), `Adapters/AntigravityAdapterV2.ts:274`
(compaction off), `packages/contracts/src/settings.ts` (`IDLE_COMPACTION_MODES`,
`resolveIdleCompaction`), `packages/shared/src/claudeCompaction.ts`,
`packages/client-runtime/src/state/contextWindow.ts` (`shouldCompactBeforeSend`),
`packages/client-runtime/src/userMessage.ts` (compaction labels) and
`apps/web/src/components/ChatView.logic.ts` (compact before send). Probes: [compaction and fork findings](../reference/m2-compaction-and-fork-findings.md)
and [provider commands findings](../reference/m2-provider-commands-findings.md).

## Purpose

A long conversation left idle costs a full uncached read of its whole context
when the user comes back. Compaction asks the provider to replace its context
with a summary of itself, so the next message reads far less. This domain
covers compaction as one visible operation on every provider, whether the user
asks for it with `/compact` or the app starts it, and the two automatic
triggers: compacting before the user's next message when the Session has gone
stale ("When you return"), and compacting an idle Session shortly before its
prompt cache expires ("While you're away", stored as `beforeCacheExpires`). The saved conversation is never replaced:
only the provider's context shrinks.

A provider's own compaction inside a working Turn is only
[shown](#a-providers-own-compaction-inside-a-turn). Not here: reading or changing a provider's auto-compaction
threshold, and summarising history in the app.

## Terms

- **Compaction:** the provider's operation that replaces its context for a
  conversation with a summary; the app's saved history is unchanged.
- **Compaction Turn:** a Turn whose only work is one compaction. Its trigger is
  `manual` (the user's `/compact`), `onReturn` or `beforeCacheExpires`.
- **Stale Session:** one whose latest context is at least 200,000 tokens and
  that has been idle at least as long as its prompt cache lives (below).
- **Idle spell:** the time from a Turn's completion to the next Turn.

## Entities

| Entity | Identity and fields |
| --- | --- |
| Compaction Item | The compaction's notice in its Turn (`Item.compaction`, `crates/bytebite-code-contracts/src/compaction.rs`): trigger, state (`running`, `completed`, `failed`, `stopped`), the context tokens before and after when they are known, the provider's failure reason and output. Saved with the Turn; unfinished until its Turn ends. |
| Compaction Turn | An ordinary Turn with its trigger (`Turn.compaction`). A `manual` Turn has the user's message (`/compact`, with Claude's optional instructions after it) shown as typed, then the compaction Item. An automatic Turn is started by the app (origin `provider`) and has no user message; the compaction Item opens it. |
| Context usage | Already reported per Turn: tokens used and the window (`TurnContextUsage` in `crates/bytebite-code-contracts/src/turn_progress.rs`). Claude Code also reports its prompt cache's lifetime (`promptCacheMinutes`: 60 or 5). |
| Setting | `general.idleCompaction`: `beforeCacheExpires` (While you're away, the default), `onReturn` (When you return) or `off` (Never). Saved with the other settings ([settings storage](settings-storage.md#defined-keys)). |
| Compaction wake | For `beforeCacheExpires` only: one per Session, in memory, set for its latest completed Turn (`SessionLive.compaction_wake`). It reads the wall clock, so it survives sleep. Not saved: a restart drops it, as in T3 Code. |

## Per provider

| Provider | How it starts | What proves it finished | Tokens shown | Cache expiry | Evidence |
| --- | --- | --- | --- | --- | --- |
| Codex | `thread/compact/start {threadId}`, which answers `{}`; the shared host adopts the native Turn whose `turn/started` follows as the compaction Turn (`crates/bytebite-code-codex/src/turn_connection.rs`, `start_compaction`). | A `contextCompaction` Item completes, then `turn/completed`. A failed compaction can end the Turn without completing the Item (T3 Code handles it); the Item is then failed. | None shown: Codex reports no context after a compaction, and the compaction Turn's `thread/tokenUsage/updated` is the compaction request's own usage (CPL1), so the completed line has no counts, as Antigravity's. | None reported. | Verified live: about 5 s, the conversation continued and remembered. Built: only exactly `/compact`, without attachments or Skills, compacts; the slash menu's row comes from the operation table. A `contextCompaction` inside an ordinary Turn is [the provider's own](#a-providers-own-compaction-inside-a-turn). |
| Claude Code | The user message `/compact` (optional instructions after it), sent like any message. | `system/status` with `compact_result: "success"` and `system/compact_boundary` with `compact_metadata {trigger, pre_tokens, post_tokens}`; `compact_result: "failed"` with `compact_error` fails it (`crates/bytebite-code-claude/src/compaction.rs`). A Turn that ends without either is failed. | `pre_tokens` and `post_tokens`. | From `usage.cache_creation`: tokens written with a one-hour lifetime mean one hour, otherwise five-minute ones mean five minutes, read by the adapter (`turn_progress.rs`). See [Prompt cache lifetimes](#prompt-cache-lifetimes). | Verified live: 29,516 to 9,196 tokens in 8 s. Built against the scripted peer. |
| Antigravity | The prompt `/compact` (exactly). | Nothing explicit: the prompt ends with `end_turn` and no message text. The app takes that as completed. A reply with message text means the agent answered `/compact` as ordinary input (older agy did, per T3 Code's comment); the compaction is then failed with "Antigravity did not compact the conversation." and the stop reason behind Details. Any other stop reason fails it with "Antigravity stopped: …". | Before: the latest Turn's reported context. After: none, since agy reports no usage of its own for `/compact`; the next Turn's `usage_update` shows the smaller context. | None reported. | Verified live on agy 1.5.24: 12,641 tokens before; the next Turn sent 11,762 with no cached read and still recalled the word. T3 Code switches compaction off for Antigravity because of older agy. |
| OpenCode | The prompt `/compact` (exactly). Only the user may send it with instructions, which run as an ordinary Turn (`is_user_compaction_command`). | The `opencode/compaction` marker on `session_info_update`: `completed`, or `failed` with its error (`crates/bytebite-code-opencode/src/turn.rs`). A prompt that ends without either fails with "OpenCode did not compact the conversation." | None shown: the marker carries no counts. | None reported. | Read from the source of 2.4.2, 2.4.5 and 2.6.7 and the installed 2.6.7 binary. Built against the scripted peer; not run live. |

Each provider also compacts by itself when its context fills: Codex at a
limit it does not report (reported), Claude Code by its auto-compaction. Claude
Code 2.1.330 also has its own idle compaction (`idleCompaction`,
`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS`, "Compacted while idle"; strings
verified, on by default per its documentation, reported). Whether Claude's idle compaction runs in the print mode the adapter
uses is unknown (Probe C1). It cannot conflict with the app's rules: once
either compacts, the context is below 200,000 tokens and the app's rules do
nothing. Because the app releases a quiet Claude runtime after 30 minutes
(D-64), a timer inside Claude for a one-hour cache would rarely find its
process still running.

## Prompt cache lifetimes

| Provider | Lifetime used | Evidence |
| --- | --- | --- |
| Claude Code | What it reports: 60 or 5 minutes. A request served wholly from cache keeps the lifetime the Turn last named. | On the owner's Mac (2026-12-25) all 2,516 cache-writing replies in recent print-mode (`sdk-cli`) transcripts reported the one-hour lifetime. The live stream frame itself is unverified (Probe C2); without a lifetime the 30 minutes below apply. All three requests found after 31 to 59 idle minutes read the previous context from cache, one after more than an hour did not. |
| Codex | 30 minutes | None reported. In local Codex logs, 151 requests after 2 to 30 idle minutes all read the previous context from cache; after more than three hours almost none did. |
| OpenCode | 30 minutes | None reported, and it depends on the model's provider. Assumed, not measured. |
| Antigravity | 30 minutes | None reported. Google documents a best-effort lifetime. In the app's history the cached share of a Turn's input stayed high after up to an hour, over few samples, so 30 minutes is an assumption shared with Codex. |

The compaction starts ten minutes before the lifetime ends, counted from the
Turn's settlement: after 50 idle minutes on Claude Code's one-hour cache and
after 20 on the others (the owner, 2026-12-25). T3 Code leads by two minutes but counts from
the last request's start, which the app does not record; the longer lead covers
that request and resuming the conversation. A five-minute cache gets no wake:
the user may still be reading.

## When a compaction is eligible

The automatic triggers start a compaction only when all of these hold, as in
T3 Code:

- The Session is not archived, being deleted, an unsent fork, or a delegated
  task's child (T3 Code compacts only listed threads). Built: archived Sessions
  and delegated children (`delegated_by`) are excluded; the unsent fork joins
  with [Session fork](session-fork.md), which is not built.
- Its latest Turn completed (not failed, stopped or interrupted) and was not
  itself a compaction Turn, so one idle spell compacts at most once.
- No Request waits (its own or a delegated child's), no background task,
  provider subagent or delegated task is running, and no
  [fork return](session-fork.md) is staged on it (joins with fork).
- It has a provider conversation, on the provider instance its latest Turn
  used.
- The latest reported context is at least 200,000 tokens.
- The provider offers compaction, as all four do; on Claude Code, Antigravity
  and OpenCode, a command list read for the folder must
  include `compact` (no list read yet counts as offered). A successful
  empty list excludes it even after a failed refresh.

**When you return** also needs: the user's message is not itself `/compact`,
the queue is empty and not held, and the Session is stale. Stale means its
latest Turn settled at least 70 minutes ago (T3 Code's fallback), on every
provider. It applies in both automatic modes, so a Session whose compaction
while away was missed (the app was closed or the computer slept) still compacts. All of
it is decided from in-memory state at the user's Send, under the engine lock.
An agent's `send_message` follows the ordinary message delivery rules, even
when its target is eligible for on-return compaction.

**While you're away** also needs an empty queue that is not held, a prompt
cache that still lives by [its lifetime](#prompt-cache-lifetimes), and the same
model still selected, since another model reads the context cold. It also waits
for no unsent fork that needs the latest Turn: a fork without a native boundary
(every Antigravity one) can only start while its source has not moved on.
Without such a fork, an Antigravity reply from before the compaction can no
longer be forked, as after any new Turn.

## States and transitions

### Starting a compaction

| Current state | Trigger | Result |
| --- | --- | --- |
| Session idle | The user sends `/compact` (Codex: exactly `/compact` without attachments or Skills; Claude Code: `/compact` with optional instructions; Antigravity: exactly `/compact`) | A `manual` compaction Turn starts with the user's message. |
| A Turn working | The user sends `/compact` | It never steers. It waits in the queue for the Turn to end, as the slash menu says. |
| Session eligible and stale, setting `onReturn` or `beforeCacheExpires` | The user sends a message | One saved transition accepts an `onReturn` compaction Turn and the user's message as the first queued entry behind it. The compaction starts; the message waits in the queue tray and starts as its own Turn when the compaction completes. Send is unchanged (D-78). |
| A Turn completes over the floor, setting `beforeCacheExpires` | — | Set the Session's wake for ten minutes before the cache expires, replacing any earlier one. |
| Wake due | — | Recheck eligibility under the same admission lock a Send takes. If it still holds, start a `beforeCacheExpires` compaction Turn. If not, skip this idle spell silently. A released runtime resumes the conversation for it, as for any Turn (D-64). |
| Wake waiting | A new Turn starts, the setting changes, the Session is archived or deleted, or the cache expired while the computer slept | Drop the wake. A newly completed Turn sets its own; choosing While you're away sets those whose cache still lives. |
| Wake due | A provider update, a profile change or another admission obstacle refuses the Turn | Skip this idle spell silently. |

### While compacting

| Current state | Trigger | Result |
| --- | --- | --- |
| Compacting | The user sends a message | Queued behind the compaction, never steered: steering is refused with "Wait for context compaction to finish before steering." where a provider would otherwise steer. The message waits in the queue tray, which offers no Steer on it, and starts as its own Turn when the compaction settles. `/compact` sent while any Turn works is queued too. |
| Compacting | A queued message is steered (`SteerQueuedMessage` aimed at the compaction Turn) | Refused with the same reason; the compaction runs on. Nothing the queue offers stops a compaction (the owner's decision of 2026-12-08: a running compaction finishes). |
| Compacting | Stop | The provider's interrupt is sent. The Item becomes `stopped` when the provider confirms, the Turn settles as stopped, and waiting messages are held (D-51). |
| Compacting | The provider confirms completion | The Item becomes `completed` with the tokens it reported; the Turn completes; queued messages start in FIFO order. A Turn that completes without the provider's confirmation is failed with "The provider did not confirm the compaction." |
| Compacting | The provider reports failure | The Item becomes `failed` with the reason; the Turn fails; waiting messages are held with "Compaction failed" (D-51). Nothing retries during the same idle spell. |
| Compacting | The Turn ends at a usage limit | As a failure, with the limit as the reason, and queued messages held with "Usage limit reached". A compaction Turn sets no Session limit: Resume would ask the provider to "continue" a compaction. |
| Compacting | Quit or a crash | As for any active Turn: interrupted on restart, the Item `stopped` (`history_recovery.rs`). A compaction Turn is never offered for restart continuation. |
| Compacting | Delete or archive | Refused as for any active Turn. |

### What the rest of the app shows

An automatic compaction Turn that does not fail is silent outside its
conversation, as in T3 Code: it marks nothing unread, sends no notification,
changes neither the Session's preview nor its last activity, does not reorder
Activity and does not show the Session as working in the sidebar (the
summary's `latestTurnCompaction` says which Turn it is). A failed one shows
like any failed Turn. A `manual` compaction is an ordinary Turn everywhere.
Keep awake's Agent mode holds during any compaction Turn as during any Turn,
a departure from T3 Code chosen by the lead: the Mac should not sleep while
the provider still works.

## Commands and events

- `/compact` arrives through `SendMessage` and `QueueMessage` as text; the
  adapter recognises it (`Provider::is_compaction`) as the table says, and
  `TurnRequest.compaction` tells it to compact.
- `CompactIdleSession` starts the compaction a wake asks for. Only the wake's own
  ticket is accepted; a client that sends it is refused.
- The setting is written with the existing settings command and read by the
  engine at each Send and as wakes are set.
- `SteerTurn` and `SteerQueuedMessage` aimed at a compaction Turn are refused.
- The adapter reports `ProviderEvent::Compacted` with the tokens it knows; the
  Turn's terminal outcome settles the Item.
- `TurnChanged` carries the trigger; `ItemChanged` carries the compaction
  Item's state and tokens; the Session summary carries `latestTurnCompaction`.
- The agent endpoint's `read_session` reports a compaction Turn as `running`
  while it runs and lists no message for it; `wait` treats it as any Turn.

## Invariants

1. No saved message, attachment, Item or history page is replaced or removed by
   a compaction.
2. A compaction Turn never schedules or places another compaction; one idle
   spell yields at most one automatic compaction.
3. A Send racing a due wake goes first, also while it is still being admitted,
   and the compaction is dropped. Once the compaction Turn has started, a
   message queues behind it.
4. Nothing steers into a compaction; a compaction never steers. Only the
   user's Stop ends a running compaction early; a queued message never does.
5. With the setting `off`, nothing compacts unless the user sends `/compact`.
6. Below 200,000 tokens of reported context, nothing compacts automatically.
7. A wake never outlives the application run, and a restart never starts a
   compaction by itself.
8. An automatic compaction that does not fail changes nothing the sidebar,
   Activity or notifications show.

## Failure modes

- **Provider refuses or fails:** the Item is failed with the provider's reason
  and output behind Details; the queue holds with "Compaction failed"; the
  user can Resume, sending with full history, or send `/compact` again.
- **Completion never confirmed on Antigravity:** a prompt that ends other than
  `end_turn` fails the compaction with the stop reason.
- **Context usage missing:** no automatic trigger applies.
- **Cache lifetime missing:** 30 minutes are assumed. **Cache expired:** nothing
  compacts while away; the next message follows When you return.
- **Runtime replaced while compacting** (crash, update): the Turn fails as any
  Turn does; the provider's context may or may not be compacted, and the next
  Turn's usage shows which.
- **Developer context lost by compaction (Codex):** T3 Code re-injects its
  developer context after a Codex compaction. The adapter sends none today, so
  nothing is lost; a future one must do the same.

## Verification

| Id | Scenario | Evidence |
| --- | --- | --- |
| CP1 | Manual compaction per provider | Scripted Codex (`thread/compact/start`, the native Turn, `contextCompaction` start and completion, a failure without completion), scripted Claude (the `system/status` and `compact_boundary` frames, pre and post tokens) and scripted Antigravity (`end_turn` with no text; a reply with text): the Item's states and tokens. |
| CP2 | Queue, steer and Stop | Engine on a real store: a message during compaction queues; steering is refused, a queued message's Steer too, and the compaction runs on; the waiting messages start in order once it completes; Stop holds the queue; failure holds it with its reason; a limit sets no Session limit. |
| CP3 | When you return | Engine: a user's message to a stale Session over the floor places a compaction Turn and queues the message in one transaction. `send_message` in `auto` mode starts its own Turn on the same idle target. A repeated request returns the message's original receipt and starts no provider work. A held queue, a staged fork return (with fork), a pending Request, a running task, a delegated child, the setting Never and a `/compact` message each prevent on-return compaction. A fresh Session or one below the floor skips it. |
| CP4 | While you're away | Engine, with the settle time moved back: nothing before the moment; a `beforeCacheExpires` Turn after it, silent, once per idle spell, and the next message starts at once. A reported hour, a five-minute lifetime, an expired cache, the floor, each setting value, a held queue, a racing message and a command without the wake's ticket. |
| CP5 | Silence | Engine and app source tests: an automatic compaction changes no unread mark, preview, last activity or working state; a failed one does. |
| CP6 | Native flow | Scripted Claude in the assembled app (`pnpm test:native --built --ui-parity --case compaction`, `tests/native/idle-compaction.mjs`): the setting's row and all three choices; `/compact` from the slash menu, its notice running and completed; a message to a stale Session waits in the queue tray (no Steer offered, the sidebar row not working) while the compaction notice runs and completes, then follows. Light and dark pairs. Passed 2026-12-08 with Send now and 2026-12-23 on Windows after its removal. |
| CPL1 | Live Codex | GPT-6 Luna at medium (D-63): `/compact` from the slash menu in the app, then a follow-up that recalls an earlier word. Passed 2026-12-08 (`pnpm test:codex:live --built --case CPL1`): one `thread/compact/start`, the notice completed, the follow-up answered `marigold`. The notice read "19,004 → 22,619 tokens" while the next Turn's context was 19,060: the compaction Turn's `thread/tokenUsage/updated` is not the context after it. Fixed the same night on the lead's choice: the line shows no counts on Codex. |
| CPL2 | Live Claude Code | Haiku 5.5 at medium: the same, with tokens shown. |
| CPL3 | Live Antigravity | Gemini 4 Hydrogen at medium (D-73): the same. |

Engine cases are in `crates/bytebite-code-engine/src/compaction_tests.rs` (in the
crate, since a stale Session is made by moving its latest Turn's settle time
back in live state). The agent's send and receipt replay are exercised in
`crates/bytebite-code-engine/src/agent_messages_tests.rs`. Scripted adapter cases are
beside each adapter's existing suites (`work_modes.rs` for Codex, `process.rs`
for Claude and Antigravity);
the app's mapping in `apps/desktop/tests/compaction.test.tsx`,
`queue-tray.test.tsx` and `tests/app/session-notifications.test.mjs`. CP6 is
the native case `compaction` of the UI parity runner. The 200,000-token floor
and stale times are exercised with reported usage, not real long
conversations: the scripted Claude peer's `compact` scenario reports 241,240
tokens of context for every ordinary reply, and the case makes a Session stale
as the engine suite does, by moving its latest Turn's saved settle time back 71
minutes while the app is quit, then relaunching. CPL1 is
`pnpm test:codex:live --case CPL1`.

## Probes needed before building

- **C1, Claude Code:** whether its own idle compaction runs in the print mode
  the adapter uses, and what it emits (the findings' open item). Needed only to
  show it: if it emits `compact_boundary` with no Turn active, the adapter
  shows it as a provider compaction notice. The app's rules do not depend on it.
- **C2, Claude Code:** that `usage.cache_creation` with its one-hour and
  five-minute counts reaches the adapter on the stream-JSON frames it reads,
  and on which frame. The adapter reads it from the assistant frame's usage, the
  message Claude Code also saves in its transcripts. If the stream lacks it,
  Claude Sessions compact after 20 idle minutes instead of 50.
- **C3, every provider:** Stop during a compaction: Claude's interrupt control
  request, Codex's `turn/interrupt` and ACP `session/cancel`; what each reports
  and whether the conversation stays usable afterwards.

## A provider's own compaction inside a Turn

The Turn stays an ordinary one. Its notice carries `inlineCompaction`, the
state alone, and never `compaction`, which belongs to a compaction Turn. An
adapter reports `ProviderEvent::InlineCompaction` with one reference from start
to end. The engine keeps one Item for it: repeated and late reports change
nothing, an end without a start adds a completed notice, and one still running
as its Turn ends, a steer starts the next Turn or the app restarts is stopped.
A failed one does not fail the Turn.

| Provider | What it reports |
| --- | --- |
| Codex | The `contextCompaction` Item's start and completion. A subagent's own stays a completed notice in that subagent's work. |
| Claude Code | `system/status` `compacting`, then `compact_result` or `compact_boundary`. A prepared summary can report the boundary alone. Before the Turn's `init`, progress extends the 15-second start limit to 90 silent seconds and five minutes in all; a verified Turn has no such limit. |
| OpenCode | The `opencode/compaction` marker: `started`, then `completed` or `failed`. This includes the user's `/compact` with instructions. |
| Antigravity | Nothing known, so nothing is shown. |

Evidence: the scripted peers, Codex's 0.180.0 schema, the installed Claude Code
2.1.358 and OpenCode 2.6.7 binaries and T3 Code's adapters. Not observed live
inside a Turn through the app. Histories saved before the state existed keep
Codex's notice, recognized by its words "Context compacted".

## What is visible

| Surface | Built as |
| --- | --- |
| Compaction in the conversation | One quiet divider with inward chevrons in every state but failed, the one a provider's own compaction inside a Turn already had (`session-timeline/compaction-notice:noticeA`, `noticeNarrow`). It replaces variant A's faint line and still clock at the owner's request of 2026-12-25; the new look awaits the owner's acceptance. Running: "Compacting context", or "Compacting context before sending" on return, with the elapsed time unless the Turn line already shows it (a manual Turn). Completed: "Context compacted", "Context compacted while you were away" or "Context compacted before sending", followed by "· 29,516 → 9,196 tokens" when the provider reported the context after (Claude Code). Stopped: "Context compaction stopped". Failed: the toned notice "Context compaction failed" with the reason and Details. A provider's own inside a Turn (`noticeInline`) uses the same words for its state, without a time or tokens, in its place in the Turn's work, and folds with it. An automatic Turn is its notice alone, without a Turn line; a manual Turn shows the user's `/compact`, its Turn line and the notice. Stop stays in the composer, as for every running Turn. A divider seen running is a status region, so its settling is announced; its elapsed time is not, and a settled one read back from history is not a status region. |
| Setting "Compact idle sessions" | Settings → Sessions, Conversation group, after "Messages sent while the agent works" (`settings/compaction-setting:*`): the choice row "Compacts sessions over 200,000 tokens before their prompt cache expires, when you return, or never." with While you're away, When you return and Never. |
| A message waiting behind a compaction | The existing queue tray: the message waits there with Edit and Delete and no Steer, on every provider, and starts when the compaction settles. The row adds no note: the tray and the running notice already show that it waits. No Compact/Keep choice and no change to Send (D-78). |
| `/compact` in the slash menu | The provider's own entries; Codex's row from the operation table (`slash-menu.md`), with the refusal removed. |
| Held queue after a failed compaction | The existing held-queue tray with its reason, "Compaction failed". |

## Build outline

1. **Manual compaction on every provider (CP1, CP2).** Built: the compaction
   Item and Turn, Codex's `thread/compact/start` behind `/compact` (removing
   the slash menu's refusal), Claude's frames, Antigravity's inferred end,
   queue, steer, Stop, limit and restart rules. Send now on a queued message
   was built and removed on the owner's decision of 2026-12-08.
2. **Compaction notice design**, then its states in the timeline. Built:
   variant A in every state.
3. **When you return on Claude Code (CP3, CP5).** Built: eligibility at Send,
   the placed compaction and queued message, silence in the shell, the setting
   with its default.
4. **When you return on Codex and Antigravity.** Built.
5. **While you're away (CP4).** Built 2026-12-25 on every provider that
   compacts: Claude's cache lifetime in the adapter, wakes in memory, and the
   mode as the default.
6. **Native and live cases** CP6, CPL1–CPL3 and
   [testing-native](../testing-native.md). CP6 and CPL1 built (2026-12-08);
   CPL2 and CPL3 not run (the owner's rule for that night: no live Claude or
   Antigravity).

## Decisions made here

Routine choices:

- Compaction is a Turn on every provider, so queue, Stop, restart and limits
  need no new path. On Codex the native Turn already exists; on Claude Code and
  Antigravity the prompt already is one.
- The compaction Item is a notice Item carrying its compaction, not a new Item
  kind: the history's notice collection, overview and recovery read it as
  they read any notice.
- Antigravity's completion is inferred from `end_turn` without text, and a
  reply with text is a failed compaction, because agy reports nothing else.
- A compaction Turn that completes without the provider confirming the
  compaction is failed, so the notice never claims a compaction that did not
  happen.
- The context before is the latest Turn's reported context; the context after
  is only the provider's own figure. Built on the lead's choice (2026-12-08,
  after CPL1): a compaction line never shows a number the provider did not
  report as the context after compaction, so where only the compaction Turn's
  own usage is known (Codex) the completed line shows no counts, and the next
  Turn's figure is not borrowed. Claude Code keeps its reported pre and post
  tokens.
- A compaction Turn at a usage limit sets no Session limit.
- Compaction Turns are not offered for restart continuation.
- A provider's own compaction inside a working Turn is a notice in that Turn
  and controls nothing: the Turn, its queue and steering go on around it.
- `/compact` as a Session's first message is sent as text: only an existing
  conversation compacts.
- `/compact` sent as a Steer is queued instead, since it never steers.
- No command list read yet counts as offering compaction; a list that lacks
  `compact` does not.

Following T3 Code or existing rules (for the owner's information):

- Three modes. While you're away is the default and covers every
  provider, a departure from T3 Code ([D-97](../decisions.md#d-97-idle-sessions-compact-while-the-user-is-away)).
- The 200,000-token floor, the
  one-hour and five-minute lifetimes from `cache_creation`, and the 70-minute
  fallback for an unknown lifetime.
- The eligibility list, including no compaction of delegated children, of a
  Session with a staged fork return, or while a task or Request is pending.
- Wakes live in memory; a restart drops them.
- A message never steers into a compaction.
- Automatic compactions stay out of the sidebar, Activity, notifications and
  previews unless they fail.
- A failed or stopped compaction holds the queue by the ordinary rule (D-51).

## Differences from the reference

- No Send now on a queued message during a compaction (the owner, 2026-12-08:
  a running compaction finishes; interrupting it for a message makes no sense). T3 Code
  lets a queued message sent now stop the compaction; here it waits until the
  compaction settles, and only Stop ends a compaction early.

- No Compact/Keep choice on the composer and no "Compact and send" (D-78, the
  owner): T3 Code shows one on a stale Claude Session. The queued message and
  the notice "Context compacted before sending" say why the message waits.
- T3 Code's "When you return" and "Before the cache expires" run only on Claude
  Code; here both run on all four providers (D-97).
- T3 Code lets each Claude provider instance override the global mode; one
  global setting here (open question 1).
- T3 Code does not hold its keep-awake for a silent compaction; Keep awake's
  Agent mode holds during any compaction Turn here (the lead).
- T3 Code also sets Claude's auto-compact window per instance and asks about
  compaction when resuming an old Claude session; neither is part of O17.

## Open questions

1. **One setting or one per provider instance.** Built on the lead's choice:
   one setting in Settings → Sessions, no per-instance override. Provider
   profiles carry no behaviour settings today; an override can follow if one
   provider's trade-off differs in use.
