# Compact a Session's provider context

Status: draft

[GEN-73](https://linear.app/gencberke/issue/GEN-73) and the [build outline](#build-outline) distinguish manual and on-return compaction from the proposed pre-expiry mode.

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
stale ("When you return"), and compacting shortly before Claude's prompt cache
expires ("Before the cache expires"). The saved conversation is never replaced:
only the provider's context shrinks.

Not here: the provider's own compaction inside a working Turn (shown as today,
a notice inside that Turn), reading or changing a provider's auto-compaction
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
| Context usage | Already reported per Turn: tokens used and the window (`TurnContextUsage` in `crates/bytebite-code-contracts/src/turn_progress.rs`). Planned for slice 5 (Claude Code, not built yet): the prompt-cache lifetime of the Turn's last model request (one hour or five minutes) and that request's start time, which give the cache expiry. |
| Setting | `general.idleCompaction`: `onReturn` (When you return, the default), `beforeCacheExpires` (Before the cache expires) or `off` (Never). Saved with the other settings ([settings storage](settings-storage.md#defined-keys)). Until slice 5, `beforeCacheExpires` behaves as `onReturn` on every provider, and the setting neither offers it nor shows it: a saved one reads as When you return. The stored key keeps all three values. |
| Compaction timer | For `beforeCacheExpires` only: one per Session, in memory, keyed by the completed Turn it was set for. Not saved: a restart drops waiting timers, as in T3 Code. |

## Per provider

| Provider | How it starts | What proves it finished | Tokens shown | Cache expiry | Evidence |
| --- | --- | --- | --- | --- | --- |
| Codex | `thread/compact/start {threadId}`, which answers `{}`; the shared host adopts the native Turn whose `turn/started` follows as the compaction Turn (`crates/bytebite-code-codex/src/turn_connection.rs`, `start_compaction`). | A `contextCompaction` Item completes, then `turn/completed`. A failed compaction can end the Turn without completing the Item (T3 Code handles it); the Item is then failed. | None shown: Codex reports no context after a compaction, and the compaction Turn's `thread/tokenUsage/updated` is the compaction request's own usage (CPL1), so the completed line has no counts, as Antigravity's. | None reported. | Verified live: about 5 s, the conversation continued and remembered. Built: only exactly `/compact`, without attachments or Skills, compacts; the slash menu's row comes from the operation table. A `contextCompaction` inside an ordinary Turn is still the notice "Context compacted". |
| Claude Code | The user message `/compact` (optional instructions after it), sent like any message. | `system/status` with `compact_result: "success"` and `system/compact_boundary` with `compact_metadata {trigger, pre_tokens, post_tokens}`; `compact_result: "failed"` with `compact_error` fails it (`crates/bytebite-code-claude/src/compaction.rs`). A Turn that ends without either is failed. | `pre_tokens` and `post_tokens`. | From `usage.cache_creation`: tokens written with a one-hour lifetime mean one hour, otherwise five-minute ones mean five minutes, counted from the request's start (T3 Code). Reported, not verified on the adapter's stream (Probe C2); not read yet. | Verified live: 29,516 to 9,196 tokens in 8 s. Built against the scripted peer. |
| Antigravity | The prompt `/compact` (exactly). | Nothing explicit: the prompt ends with `end_turn` and no message text. The app takes that as completed. A reply with message text means the agent answered `/compact` as ordinary input (older agy did, per T3 Code's comment); the compaction is then failed with "Antigravity did not compact the conversation." and the stop reason behind Details. Any other stop reason fails it with "Antigravity stopped: …". | Before: the latest Turn's reported context. After: none, since agy reports no usage of its own for `/compact`; the next Turn's `usage_update` shows the smaller context. | None reported. | Verified live on agy 1.5.24: 12,641 tokens before; the next Turn sent 11,762 with no cached read and still recalled the word. T3 Code switches compaction off for Antigravity because of older agy. |
| OpenCode | `compact` is in its command list (read from the 2.4.5 bundle, [OpenCode](opencode.md)). | Unknown: nothing on ACP says a compaction ran or finished. | Unknown. | None reported. | Not built: the adapter recognizes `/compact` only for the user-only compaction gate (`is_user_compaction_command`), while keeping `is_compaction` false so it runs as an ordinary Turn and OpenCode Sessions never compact automatically. A probe of what `opencode acp` reports for `/compact` comes first. |

Each provider also compacts by itself when its context fills: Codex at a
limit it does not report (reported), Claude Code by its auto-compaction. Claude
Code 2.1.330 also has its own idle compaction (`idleCompaction`,
`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS`, "Compacted while idle"; strings
verified, on by default per its documentation, reported). A provider's own
compaction inside a working Turn shows as a notice in that Turn, as Codex's
does today. Whether Claude's idle compaction runs in the print mode the adapter
uses is unknown (Probe C1). It cannot conflict with the app's rules: once
either compacts, the context is below 200,000 tokens and the app's rules do
nothing. Because the app releases a quiet Claude runtime after 30 minutes
(D-64), a timer inside Claude for a one-hour cache would rarely find its
process still running.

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
- The provider offers compaction: Codex, Claude Code and Antigravity; on
  Claude Code and Antigravity, a command list read for the folder must
  include `compact` (no list read yet counts as offered). A successful
  empty list excludes it even after a failed refresh. OpenCode is excluded.

**When you return** also needs: the user's message is not itself `/compact`,
the queue is empty and not held, and the Session is stale. Stale means its
latest Turn settled at least 70 minutes ago (T3 Code's fallback), on every
provider: Claude's cache lifetime is not read yet (Probe C2), and Codex and
Antigravity report none (open question 1, built on the lead's choice). All of
it is decided from in-memory state at the user's Send, under the engine lock.
An agent's `send_message` follows the ordinary message delivery rules, even
when its target is eligible for on-return compaction.

**Before the cache expires** also needs a known cache expiry in the future
(Claude Code only); a request served wholly from cache reports no lifetime and
is skipped, as in T3 Code.

## States and transitions

### Starting a compaction

| Current state | Trigger | Result |
| --- | --- | --- |
| Session idle | The user sends `/compact` (Codex: exactly `/compact` without attachments or Skills; Claude Code: `/compact` with optional instructions; Antigravity: exactly `/compact`) | A `manual` compaction Turn starts with the user's message. |
| A Turn working | The user sends `/compact` | It never steers. It waits in the queue for the Turn to end, as the slash menu says. |
| Session eligible and stale, setting `onReturn` or `beforeCacheExpires` | The user sends a message | One saved transition accepts an `onReturn` compaction Turn and the user's message as the first queued entry behind it. The compaction starts; the message waits in the queue tray and starts as its own Turn when the compaction completes. Send is unchanged (D-78). |
| A Turn completes, setting `beforeCacheExpires`, Claude Code | — | Set the Session's timer for two minutes before the cache expires, replacing any earlier one. If that moment has passed but the expiry has not, evaluate now. |
| Timer due | — | Recheck eligibility under the same admission lock a Send takes. If it still holds, start a `beforeCacheExpires` compaction Turn, deduplicated by Session and completed Turn. If not, drop the timer. A released runtime resumes the conversation for it, as for any Turn (D-64). |
| Timer waiting | A new Turn starts, the setting changes, the Session is archived or deleted, or the cache expires | Drop the timer. A newly completed Turn sets its own. |
| Timer due | A provider update, a profile change or another admission obstacle refuses the Turn | Skip this idle spell silently. |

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
  `TurnRequest.compaction` tells it to compact. No new command.
- The setting is written with the existing settings command and read by the
  engine at each Send.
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
3. A Send racing a due timer either starts before the compaction (which is then
   dropped) or queues behind it, exactly once.
4. Nothing steers into a compaction; a compaction never steers. Only the
   user's Stop ends a running compaction early; a queued message never does.
5. With the setting `off`, nothing compacts unless the user sends `/compact`.
6. Below 200,000 tokens of reported context, nothing compacts automatically.
7. A timer never outlives the application run, and a restart never starts a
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
- **Cache expiry missing or past (Claude):** no timer.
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
| CP4 | Before the cache expires | Engine with a controlled clock: a completed Turn sets a timer two minutes before expiry; a new Turn, the setting and archive drop it; a due timer racing a Send starts once; restart drops it; one compaction per completed Turn. |
| CP5 | Silence | Engine and app source tests: an automatic compaction changes no unread mark, preview, last activity or working state; a failed one does. |
| CP6 | Native flow | Scripted Claude in the assembled app (`pnpm test:native --built --ui-parity --case compaction`, `tests/native/idle-compaction.mjs`): the setting's row and both choices; `/compact` from the slash menu, its notice running and completed; a message to a stale Session waits in the queue tray (no Steer offered, the sidebar row not working) while the compaction notice runs and completes, then follows. Light and dark pairs. Passed 2026-12-08 with the earlier Send now pass; not rerun since its removal. |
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
  and on which frame. The current `TokenCounts` keeps only the total
  (`turn_progress.rs:51`). Blocks "Before the cache expires" and Claude's exact
  stale time; the 70-minute fallback works without it.
- **C3, every provider:** Stop during a compaction: Claude's interrupt control
  request, Codex's `turn/interrupt` and ACP `session/cancel`; what each reports
  and whether the conversation stays usable afterwards.

## What is visible

| Surface | Built as |
| --- | --- |
| Compaction in the conversation | Variant A, the owner's choice (`session-timeline/compaction-notice:noticeA`, `noticeNarrow`): one faint line in every state but failed. Running: "Compacting context…", with a still clock unless the Turn line already says it works (a manual Turn). Completed: "Context compacted", "Context compacted before sending" (on return) or "Context compacted before the cache expired", followed by "· 29,516 → 9,196 tokens" when the provider reported the context after (Claude Code); otherwise no counts. Stopped: "Context compaction stopped". Failed: the toned notice "Context compaction failed" with the reason and Details. An automatic Turn is its notice alone, without a Turn line; a manual Turn shows the user's `/compact`, its Turn line and the notice. Stop stays in the composer, as for every running Turn. A line seen running is a status region, so its settling is announced; a settled line read back from history is not. |
| Setting "Compact idle sessions" | Settings → Sessions, Behavior group, after "Resume after usage limits" (`settings/compaction-setting:*`): the select row with T3 Code's description, "When to compact an idle session over 200,000 tokens: when you return, or never. OpenCode sessions are not compacted.", and the options When you return and Never. Before the cache expires, with T3 Code's words and the note that only Claude Code reports when its cache expires, joins them once slice 5 is built. |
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
4. **When you return on Codex and Antigravity.** Built on the lead's choice
   for open question 1.
5. **Before the cache expires (CP4).** Not built: Claude's cache lifetime in
   the adapter (after Probe C2) and timers in memory. Not buildable before
   C2: the scripted peer sends no `cache_creation` split and the findings
   only report it, unverified on the adapter's stream (checked 2026-12-08).
   Until then the option is not offered, and a value saved earlier behaves
   and shows as When you return.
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
- A provider's own compaction inside a working Turn stays a notice in that
  Turn, as Codex's already is.
- `/compact` as a Session's first message is sent as text: only an existing
  conversation compacts.
- `/compact` sent as a Steer is queued instead, since it never steers.
- No command list read yet counts as offering compaction; a list that lacks
  `compact` does not.

Following T3 Code or existing rules (for the owner's information):

- Three modes, When you return by default, Before the cache expires and
  Never; Before the cache expires only on Claude Code (D-50), offered once
  built.
- The 200,000-token floor, the two-minute lead before cache expiry, the
  one-hour and five-minute lifetimes from `cache_creation`, and the 70-minute
  fallback for an unknown lifetime.
- The eligibility list, including no compaction of delegated children, of a
  Session with a staged fork return, or while a task or Request is pending.
- Timers live in memory; a restart drops them.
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
  Code. D-71 asks for all three providers; built on the lead's choice for open
  question 1.
- T3 Code lets each Claude provider instance override the global mode; one
  global setting here (open question 2).
- T3 Code does not hold its keep-awake for a silent compaction; Keep awake's
  Agent mode holds during any compaction Turn here (the lead).
- T3 Code also sets Claude's auto-compact window per instance and asks about
  compaction when resuming an old Claude session; neither is part of O17.
- T3 Code shows compaction as a divider in its timeline; appearance follows the
  approved design.

## Open questions

1. **Which idle trigger Codex and Antigravity get.** Built on the lead's
   choice: both get When you return with the 200,000-token floor and T3 Code's
   70-minute fallback as the stale time; under Before the cache expires they
   behave as When you return. T3 Code compacts automatically only on Claude
   Code, because only Claude reports when its cache expires. The owner may
   still choose Claude only.
2. **One setting or one per provider instance.** Built on the lead's choice:
   one setting in Settings → Sessions, no per-instance override. Provider
   profiles carry no behaviour settings today; an override can follow if one
   provider's trade-off differs in use.
