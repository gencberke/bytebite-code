# Compact a Session's provider context

Status: draft; revised from the findings on 2026-12-07, open questions wait for the owner ([GEN-73](https://linear.app/gencberke/issue/GEN-73))

Sources: inventory row O17, [D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior),
[D-51](../decisions.md#d-51-queued-work-pauses-on-stop-and-recovery),
[D-64](../decisions.md#d-64-a-provider-runtime-outlives-its-turn) and
[D-71](../decisions.md#d-71-m2-scope-and-choices-settled-at-its-start) items 5 and 7.
Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:
`apps/server/src/orchestration-v2/IdleCompaction.ts` (eligibility, the 200,000
token floor, the two-minute lead), `IdleCompactionService.ts` (in-memory timers,
one compaction per completed Turn), `Orchestrator.ts` (no steering into a
compaction; a queued message sent now skips it), `ProjectionStore.ts`
(`isSilentRunForShell`), `Adapters/ClaudeAdapterV2.ts` (`claudePromptCacheTtlMs`,
`claudeProviderTurnTokenUsage`), `Adapters/CodexAdapterV2.ts` (`compactThread`,
`emitCompactionItem`, restoring developer context), `Adapters/AntigravityAdapterV2.ts:274`
(compaction off), `packages/contracts/src/settings.ts` (`IDLE_COMPACTION_MODES`,
`resolveIdleCompaction`), `packages/shared/src/claudeCompaction.ts`,
`packages/client-runtime/src/state/contextWindow.ts` (`shouldCompactBeforeSend`,
`shouldOfferResumeCompaction`), `packages/client-runtime/src/userMessage.ts`
(compaction labels), `apps/web/src/components/ChatView.logic.ts` (compact before
send), `apps/web/src/components/chat/ComposerPrimaryActions.tsx` (Compact/Keep
toggle). Probes: [compaction and fork findings](../reference/m2-compaction-and-fork-findings.md)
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
| Compaction Item | The one Item of a compaction Turn: trigger, state (`running`, `completed`, `failed`, `stopped`), the context tokens before and after when the provider reports them, and the provider's failure reason. Saved with the Turn. |
| Compaction Turn | An ordinary Turn with its trigger. A `manual` Turn has the user's message (`/compact`, with Claude's optional instructions after it) shown as typed. An automatic Turn has no user message in the timeline; the compaction Item opens it. |
| Context usage | Already reported per Turn: tokens used and the window (`TurnContextUsage`, `crates/sphyrna-contracts/src/turn_progress.rs:113`). Added for Claude Code: the prompt-cache lifetime of the Turn's last model request (one hour or five minutes) and that request's start time, which give the cache expiry. |
| Setting | `general.idleCompaction`: `onReturn` (When you return, the default), `beforeCacheExpires` (Before the cache expires) or `off` (Never). Saved with the other settings. |
| Keep full history | Per Session, for the application run: the user chose Keep on the composer's compaction toggle, so the next Send does not compact. View state, as in T3 Code. |
| Compaction timer | For `beforeCacheExpires` only: one per Session, in memory, keyed by the completed Turn it was set for. Not saved: a restart drops waiting timers, as in T3 Code. |

## Per provider

| Provider | How it starts | What proves it finished | Tokens shown | Cache expiry | Evidence |
| --- | --- | --- | --- | --- | --- |
| Codex | `thread/compact/start {threadId}`, which answers `{}`; the adapter adopts the native Turn that follows as the compaction Turn. | A `contextCompaction` Item starts and completes, then `turn/completed`. A failed compaction can end the Turn without completing the Item (T3 Code handles it); the Item is then failed. | Before: the last `thread/tokenUsage/updated`. After: the next one, when it arrives before the Turn ends. | None reported. | Verified live: about 5 s, the conversation continued and remembered. The adapter already turns a completed `contextCompaction` into the notice "Context compacted" and starts none itself (`crates/sphyrna-codex/src/lib.rs:1936`). |
| Claude Code | The user message `/compact` (optional instructions after it), sent like any message. | `system/status {status: "compacting"}`, then `system/status` with `compact_result: "success"` and `system/compact_boundary` with `compact_metadata {trigger: "manual", pre_tokens, post_tokens, duration_ms}`; the `result` frame reports zero turns. | `pre_tokens` and `post_tokens`. | From `usage.cache_creation`: tokens written with a one-hour lifetime mean one hour, otherwise five-minute ones mean five minutes, counted from the request's start (T3 Code). Reported, not verified on the adapter's stream (Probe C2). | Verified live: 29,516 to 9,196 tokens in 8 s. The adapter reads `system/status` today only for the permission mode (`crates/sphyrna-claude/src/lib.rs:1506`). |
| Antigravity | The prompt `/compact`. | Nothing explicit: the prompt ends with `end_turn` and no message text. The app takes that as completed. A reply with message text means the agent answered `/compact` as ordinary input (older agy did, per T3 Code's comment); the compaction is then failed with "Antigravity did not compact the conversation.". | None at the end: agy reports no usage of its own for `/compact`; the next Turn's `usage_update` shows the smaller context. | None reported. | Verified live on agy 1.5.24: 12,641 tokens before; the next Turn sent 11,762 with no cached read and still recalled the word. T3 Code switches compaction off for Antigravity because of older agy. |
| OpenCode | Reported: `compact` is in its command list. | Unknown. | Unknown. | None reported. | Left to the OpenCode adapter. |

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
  task's child (T3 Code compacts only listed threads).
- Its latest Turn completed (not failed, stopped or interrupted) and was not
  itself a compaction Turn, so one idle spell compacts at most once.
- No Request waits, no background task or provider subagent is running, and
  no [fork return](session-fork.md) is staged on it.
- Its provider conversation is the one the latest Turn used, on the same
  provider instance, and the instance is registered and usable.
- The latest reported context is at least 200,000 tokens.
- The provider offers compaction: always on Codex (the operation table of the
  [slash menu](slash-menu.md#codex-operation-table)), on Claude Code and
  Antigravity when their command list for the folder includes `compact`.

**When you return** also needs: the user's message is not itself `/compact`,
the queue is not held, the Session has at least one user message that is not
`/compact`, the user did not choose Keep for this Session, and the Session is
stale. On Claude Code stale means idle at least the last request's cache
lifetime, or 70 minutes when the lifetime is unknown (T3 Code's fallback). For
Codex and Antigravity see open question 1.

**Before the cache expires** also needs a known cache expiry in the future
(Claude Code only); a request served wholly from cache reports no lifetime and
is skipped, as in T3 Code.

## States and transitions

### Starting a compaction

| Current state | Trigger | Result |
| --- | --- | --- |
| Session idle | The user sends `/compact` (Codex: exactly `/compact` without attachments or Skills; Claude Code: `/compact` with optional instructions; Antigravity: exactly `/compact`) | A `manual` compaction Turn starts with the user's message. |
| A Turn working | The user sends `/compact` | It never steers. It waits in the queue for the Turn to end, as the slash menu says. |
| Session eligible and stale, setting `onReturn` | The user sends a message (label "Compact and send") | One saved transition accepts an `onReturn` compaction Turn and the user's message as the first queued entry behind it. The compaction starts; the message waits and starts as its own Turn when the compaction completes. |
| Same | The user chose Keep on the composer toggle | The message is sent as usual; nothing is compacted. Keep lasts for the Session until the application quits or the Session is no longer stale. |
| A Turn completes, setting `beforeCacheExpires`, Claude Code | — | Set the Session's timer for two minutes before the cache expires, replacing any earlier one. If that moment has passed but the expiry has not, evaluate now. |
| Timer due | — | Recheck eligibility under the same admission lock a Send takes. If it still holds, start a `beforeCacheExpires` compaction Turn, deduplicated by Session and completed Turn. If not, drop the timer. A released runtime resumes the conversation for it, as for any Turn (D-64). |
| Timer waiting | A new Turn starts, the setting changes, the Session is archived or deleted, or the cache expires | Drop the timer. A newly completed Turn sets its own. |
| Timer due | A provider update, a profile change or another admission obstacle refuses the Turn | Skip this idle spell silently. |

### While compacting

| Current state | Trigger | Result |
| --- | --- | --- |
| Compacting | The user sends a message | Queued behind the compaction, never steered: steering is refused with "Wait for context compaction to finish before steering." where a provider would otherwise steer. |
| Compacting | The user chooses Send now on a queued message | The compaction is stopped ("Skipped compaction to send a queued message") and the message starts as its own Turn (T3 Code). |
| Compacting | Stop | The provider's interrupt is sent. The Item becomes `stopped` when the provider confirms, the Turn settles as stopped, and waiting messages are held (D-51). |
| Compacting | The provider confirms completion | The Item becomes `completed` with the tokens it reported; the Turn completes; queued messages start in FIFO order. |
| Compacting | The provider reports failure | The Item becomes `failed` with the reason; the Turn fails; waiting messages are held with "Compaction failed" (D-51). Nothing retries during the same idle spell. |
| Compacting | The Turn ends at a usage limit | As a failure, with the limit as the reason, and queued messages held with "Usage limit reached". A compaction Turn sets no Session limit: Resume would ask the provider to "continue" a compaction. |
| Compacting | Quit or a crash | As for any active Turn: interrupted on restart, the Item `stopped`. A compaction Turn is never offered for restart continuation. |
| Compacting | Delete or archive | Refused as for any active Turn. |

### What the rest of the app shows

An automatic compaction Turn that does not fail is silent outside its
conversation, as in T3 Code: it marks nothing unread, sends no notification,
changes neither the Session's preview nor its last activity, does not reorder
Activity, does not show the Session as working in the sidebar and does not
hold Keep awake's Agent mode. A failed one shows like any failed Turn. A
`manual` compaction is an ordinary Turn everywhere.

## Commands and events

- `/compact` arrives through `SendMessage` and `QueueMessage` as text; the
  engine recognises it per provider as the table says. No new command.
- The setting is written with the existing settings command.
- Keep full history is window state, not an engine command: `SendMessage`
  carries `compactFirst: false` when Keep is chosen, and the engine decides
  otherwise. Its receipt says whether a compaction Turn was placed before the
  message.
- The Session summary carries `compactBeforeSend`: the context tokens when the
  next Send would compact first, absent otherwise. It is recomputed when the
  clock passes the stale moment.
- `TurnChanged` carries the trigger; `ItemChanged` carries the compaction
  Item's state and tokens.
- The agent endpoint's `read_session` reports a compaction Turn as `running`
  while it runs and lists no message for it; `wait` treats it as any Turn.

## Invariants

1. No saved message, attachment, Item or history page is replaced or removed by
   a compaction.
2. A compaction Turn never schedules or places another compaction; one idle
   spell yields at most one automatic compaction.
3. A Send racing a due timer either starts before the compaction (which is then
   dropped) or queues behind it, exactly once.
4. Nothing steers into a compaction; a compaction never steers.
5. With the setting `off`, nothing compacts unless the user sends `/compact`.
6. Below 200,000 tokens of reported context, nothing compacts automatically.
7. A timer never outlives the application run, and a restart never starts a
   compaction by itself.
8. An automatic compaction that does not fail changes nothing the sidebar,
   Activity, notifications or Keep awake show.

## Failure modes

- **Provider refuses or fails:** the Item is failed with the provider's reason
  behind Details; the queue holds; the user can Resume, sending with full
  history, or send `/compact` again.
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
| CP2 | Queue, steer and Stop | Engine on a real store: a message during compaction queues; steering is refused; Send now stops the compaction and starts the message; Stop holds the queue; failure holds it with its reason; a limit sets no Session limit. |
| CP3 | When you return | Engine: a stale Session over the floor places a compaction Turn and queues the message in one transaction; Keep, a held queue, a staged fork return, a pending Request, a running task and a `/compact` message each prevent it; below the floor nothing happens. |
| CP4 | Before the cache expires | Engine with a controlled clock: a completed Turn sets a timer two minutes before expiry; a new Turn, the setting and archive drop it; a due timer racing a Send starts once; restart drops it; one compaction per completed Turn. |
| CP5 | Silence | Engine and app source tests: an automatic compaction changes no unread mark, preview, last activity or working state; a failed one does. |
| CP6 | Native flow | Scripted Claude in the assembled app: the composer offers Compact and send on a stale Session, the compaction notice runs and completes, the message follows; Keep sends without compacting. Light and dark. |
| CPL1 | Live Codex | GPT-6 Luna at medium (D-63): `/compact` from the slash menu in the app, then a follow-up that recalls an earlier word. |
| CPL2 | Live Claude Code | Haiku 5.5 at medium: the same, with tokens shown. |
| CPL3 | Live Antigravity | Gemini 4 Hydrogen at medium (D-73): the same. |

Engine cases go in a new `sphyrna-engine::compaction` target; scripted adapter
cases beside each adapter's existing suites; CP6 as a native case in the Claude
suite. The 200,000-token floor and stale times are exercised with reported
usage, not real long conversations.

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

| Surface | Covered by | Needs |
| --- | --- | --- |
| Completed compaction in the conversation | The one-line faint notice (`PlainNotice`, `session-timeline/plans-and-notices:notices`), which already shows Codex's "Context compacted". | **New design** for the full set, since only the completed line exists. States: running (T3 Code: "Compacting context…"), completed with tokens ("Context compacted · 29,516 → 9,196 tokens") and without (Antigravity), automatic before cache expiry ("Context compacted before the cache expired"), on return ("Context compacted before sending"), stopped, and failed with Details (the toned notice recipe). Whether Stop sits on the running line or only in the composer. |
| Compact and send on the composer | Nothing. T3 Code shows a Compact/Keep toggle with the token count beside Send, and Send's label and tooltip change. | **New design** in the card composer. States: stale Session with Compact chosen ("Compact 245k", Send reads "Compact and send", tooltip "Summarize 245k tokens of history, then send"), Keep chosen ("Keep 245k"), not stale (no toggle), narrow composer, and a queued message waiting behind the running compaction. |
| Setting "Compact idle sessions" | The select row recipe of Settings → General (as Default permissions in `settings/application-settings`). | Its group and copy only; T3 Code's description: "When to compact an idle session over 200,000 tokens: when you return, just before its prompt cache expires, or never." Options: When you return, Before the cache expires (Claude Code), Never. |
| `/compact` in the slash menu | Built: the provider's own entries; Codex's row from the operation table (`slash-menu.md`). | Nothing new; Codex's refusal ("/compact is not available in ByteBite Code yet…") is removed. |
| Held queue after a failed compaction | Existing held-queue tray with its reason. | Nothing new. |
| Steering refusal | Existing steer-not-delivered line. | Nothing new. |

## Build outline

1. **Manual compaction on every provider (CP1, CP2).** The compaction Item
   and Turn, Codex's `thread/compact/start` behind `/compact` (removing the
   slash menu's refusal), Claude's frames, Antigravity's inferred end, queue,
   steer, Stop, limit and restart rules. The completed state renders with the
   existing notice. Can start without the owner; Probe C3 refines Stop.
2. **Compaction notice design**, then its running, stopped, failed and
   automatic states in the timeline.
3. **When you return on Claude Code (CP3, CP5).** Eligibility, the summary's
   `compactBeforeSend`, the placed compaction and queued message, silence in
   the shell, the setting with its default. Needs the composer toggle's design
   before it ships, since T3 Code never compacts without showing it.
4. **When you return on Codex and Antigravity.** After open question 1.
5. **Before the cache expires (CP4).** Claude's cache lifetime in the adapter
   (after Probe C2), timers in memory.
6. **Native and live cases** CP6, CPL1–CPL3 and the owning-doc updates
   ([settings storage](settings-storage.md#defined-keys) for the key, the
   provider specs' capability rows, [testing-native](../testing-native.md)).

Slice 1 can start without the owner. Slice 3's engine part can be built
behind the setting while its design is drawn, but must not ship before the
toggle.

## Decisions made here

Routine choices:

- Compaction is a Turn on every provider, so queue, Stop, restart and limits
  need no new path. On Codex the native Turn already exists; on Claude Code and
  Antigravity the prompt already is one.
- Antigravity's completion is inferred from `end_turn` without text, and a
  reply with text is a failed compaction, because agy reports nothing else.
- A compaction Turn at a usage limit sets no Session limit.
- Compaction Turns are not offered for restart continuation.
- A provider's own compaction inside a working Turn stays a notice in that
  Turn, as Codex's already is.

Following T3 Code or existing rules (for the owner's information):

- Three modes, When you return by default, Before the cache expires and
  Never; Before the cache expires only on Claude Code (D-50).
- The 200,000-token floor, the two-minute lead before cache expiry, the
  one-hour and five-minute lifetimes from `cache_creation`, and the 70-minute
  fallback for an unknown lifetime.
- The eligibility list, including no compaction of delegated children, of a
  Session with a staged fork return, or while a task or Request is pending.
- Timers live in memory; a restart drops them.
- A message never steers into a compaction; Send now on a queued message skips
  the compaction.
- Automatic compactions stay out of the sidebar, Activity, notifications and
  previews unless they fail.
- A failed or stopped compaction holds the queue by the ordinary rule (D-51).

## Differences from the reference

- T3 Code's "When you return" and "Before the cache expires" run only on Claude
  Code. D-71 asks for all three providers; open question 1 holds the departure.
- T3 Code lets each Claude provider instance override the global mode; open
  question 2.
- T3 Code also sets Claude's auto-compact window per instance and asks about
  compaction when resuming an old Claude session; neither is part of O17.
- T3 Code shows compaction as a divider in its timeline; appearance follows the
  approved design.

## Open questions

1. **Which idle trigger Codex and Antigravity get.** T3 Code compacts
   automatically only on Claude Code, because only Claude reports when its
   cache expires. Neither Codex nor Antigravity reports a cache lifetime.
   Recommendation: give both "When you return" with the same 200,000-token
   floor and T3 Code's 70-minute fallback as the stale time; "Before the cache
   expires" stays Claude-only, and under that setting Codex and Antigravity
   behave as When you return. This tries compaction on all three as D-71 asks
   without guessing a cache expiry, and the composer toggle lets the user keep
   the full history.
2. **One setting or one per provider instance.** T3 Code has a global mode
   and a per-instance override for Claude. Recommendation: one setting in
   Settings → General for now; provider profiles carry no behaviour settings
   today, and a per-instance override can follow if one provider's trade-off
   differs in use.
