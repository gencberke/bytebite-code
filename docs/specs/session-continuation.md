# Session continuation

Status: agreed

Historical evidence (2026-11-13; strict-reviewed under the owner's overnight authorization; deterministic T1–T8, headless invariants and live LT1/LT2/L2 passed; evidence in [continuation delivery record](../archive/session-continuation-brief.md)).
Source: D-24, D-26, D-28, D-29; inventory O1, O3, O6, O9, O10 (recovery only),
O18, P1, P7 and S4; restart behavior follows D-39, D-50, D-51 and T3 Code
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
`apps/server/src/orchestration-v2/RestartContinuation.ts`.
[Session lifecycle](session-lifecycle.md), which this builds on. The installed
`codex-cli 0.167.0` stable schema (generated 2026-11-12) has `thread/resume`,
`thread/read`, `thread/fork`, `turn/steer` and `thread/revert`. Observed runtime behavior and limits are recorded in
[codex-continuation-findings.md](../reference/codex-continuation-findings.md). The adapter passes explicit resume parameters and
verifies the effective policy on resume; resume itself can start MCP servers.

## Purpose

Let a Session take further messages, and let it continue after ByteBite Code restarts,
by using the provider's own conversation. Written for Codex; the
[Claude Code](claude-code.md) adapter resumes its stored conversation reference
with `--resume` under the same rules. It also covers the two
Codex daily-use decisions that touch the same adapter loop: provider compatibility
(D-54) and unsupported activity (D-29).

Continuing after a restart uses the provider's saved
conversation. [Queued messages](queued-messages-draft.md) covers the lifecycle
of waiting work.

## Entities

| Entity | Identity and what changes here |
| --- | --- |
| Provider conversation reference | The provider's handle for a Session's conversation, stored with the Session together with the provider instance it belongs to. A reference, never an identity. Written once, when the provider confirms the conversation exists. |
| Session | **Continuable** when it has a reference; otherwise readable only. Legacy Sessions without a reference, and a Session whose first Turn ended before the provider confirmed a conversation, have none and never gain one. |
| Turn | A Session has Turns in order. Each records its own origin, model selection and runtime mode. At most one is active. |
| Provider runtime | A live provider process and connection. A Session can keep its attachment across Turns under the [runtime lifetime rules](provider-runtime-lifetime.md#runtime-and-attachment). A Codex process supports concurrent attachments for its provider instance. |
| Owned-runtime record | A durable note of a runtime this store's application run has started, enough for a later run to find and end it. Written before provider work can begin and removed when cleanup is confirmed. |

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| New Session, first message | Provider confirms the conversation | Store the reference with the Session before the Turn can be reported complete. The conversation is created as durable on the provider side, not ephemeral. |
| Continuable Session, no active Turn | Send a message | Refused while older queued entries remain ([queued messages](queued-messages-draft.md)). Otherwise accept once, add a Turn with the user's message, send it on the ready, compatible attachment or resume the stored conversation on a fresh attachment. A closing attachment finishes cleanup before the new one opens. Use the same workspace and verify the settings captured for the Turn. The follow-up can proceed while a different Session in that workspace is working or cleaning up. |
| Any Session, Turn active | Submit a message | The composer queues it or offers steering where available. A direct Send command is refused. Stop remains available. |
| Background task completes | The provider starts or needs a follow-up | A provider-origin Turn starts according to the [background continuation rules](provider-runtime-lifetime.md#continuation). Its opening Item names the task. |
| New Session, first Turn active | The provider has not confirmed the conversation yet | The composer stays open under the active-Turn rules. The Session counts as not continuable only if the Turn ends without a reference. |
| Session without a reference | Send a message | Refused. The composer is read-only and says this Session cannot be continued; "New session" is offered. No provider is contacted. |
| Follow-up starting | Provider or its sign-in is unavailable, or the workspace no longer exists | The workspace case, and a Session's provider instance that is no longer registered ([provider registry](provider-registry.md)), are refused before a Turn is created. The others fail the new Turn with an actionable message; the user's message stays in history. |
| Follow-up starting | The provider no longer has the conversation | The Turn fails and says the provider conversation is no longer available. No replacement conversation is started. The Session keeps its reference; a later attempt behaves the same way. |
| Follow-up starting | The provider reports a different model, workspace or policy than requested | The Turn fails with the existing enforcement-conflict message. Work does not start in another mode. |
| Follow-up active | Updates, approvals, Stop, terminal | As in [Codex](codex.md), for this Turn. Requests of earlier Turns stay settled. |
| Turn settles | Any outcome | Publish the terminal and available final usage, and expire the Turn’s pending Requests. A usable attachment stays available. An interrupted or failed Turn leaves the Session continuable if it has a confirmed conversation reference. |
| Owned-runtime records exist | Launch | Before any work can start, end every recorded runtime and what it launched, then remove the records. Recovery of Turns and Requests is unchanged. Reading history does not wait on this. |
| Provider version changes | Setup or a send | Probe the new version and refresh the current catalog. An older release shows a dismissible warning and permits work. A known-broken release refuses before accepting a message with the draft preserved. |
| A Turn waits for an old runtime to close | Its original profile target changes before launch | Fail the accepted Turn with the reason and keep its message in history. |
| Active Turn | The provider reports activity the adapter does not model and that waits on nothing | Shown as a notice Item; the Turn continues. |
| Active Turn | An unsupported MCP elicitation | Send a decline and show a notice while the Turn continues. See the [Codex approval rules](codex.md#mcp-connector-approvals) and [Claude Code](claude-code.md#events-and-controls). |
| Active Turn | A different unsupported blocking request | Report a capability error and clean up the runtime. |
| Active Turn | Command output grows past the bound | Keep the most recent 8 MiB (the existing frame bound, D-29), show a marker with how much was dropped, continue. The individual JSON frame guard remains separate. |

After Quit or loss and relaunch, saved history is readable before provider
checks finish. A follow-up can use the ordinary composer or, when eligible, the
restart continuation controls.

## Restart continuation

An unexpected restart can offer continuation for the last user-origin Turn when it was
working, has a saved provider Item showing that work began, and has a confirmed
conversation reference. The original provider instance and its home must still
be available. A Turn already stopping, a Quit, a lost callback, or any held
queue entry prevents an offer. Startup finishes reaping the previous app's
owned runtimes before exposing the offer.

**Continue now** starts a new follow-up in the original Session. It asks the
provider to check whether an interrupted state-changing action already took
effect or is still running before repeating it, and to report uncertainty when
it cannot verify the outcome. The follow-up resumes the original conversation
with the usual admission checks. No old message, command or callback is
replayed. A refused admission keeps the offer available for a manual retry and
ends any countdown.

When recovery settles a running delegated task, its child keeps an otherwise
eligible manual offer. Never start an automatic countdown for that offer.
The result of a new Turn would no longer belong to the parent task.

Automatic continuation is off by default. With it enabled, eligible offers
start an engine-owned ten-second countdown. The saved setting is
`general.autoContinue`. **Cancel** clears the countdown for that offer and
leaves **Continue now** available. Disabling the setting disarms automatic
continuation, including while admission is checking the provider. A fresh
message supersedes a scheduled continuation. The engine rechecks the offer,
the original Turn, the provider binding and the queue after admission checks,
before committing the new Turn. Offers and deadlines belong to the recovery run
that created them. The desktop displays the offer beside its interrupted Turn
when that Session is selected. The app still opens to New session, so an opted-in
countdown can start before that Session is selected. The display reads the
engine's deadline, and its actions send the selected Session and interrupted
Turn IDs. A late control read cannot restore a cleared or superseded offer.

The engine limits a contiguous chain to three automatic continuation Turns in
five minutes. It saves that provenance with the new Turn, so restarting does
not reset the limit. A manual follow-up ends the chain.


## Try a failed message again

The latest Turn's failure notice offers **Try again** when the user wrote its
message. It sends the same text, Skills and
[copies of its files](message-attachments.md#ownership) as a new follow-up with
the current next-message settings and leaves the composer's draft alone. The
failed Turn stays in history. If a file cannot be copied, nothing is sent and
the reason shows. A lost receipt repeats the same command id while the Session
stays open in its pane. The action is absent for a usage limit (which has its
own notice), a Session with queued messages, or while Send itself is blocked.

## Next-message model selection

A saved Session can set its next model and reasoning effort on its original
provider instance. The command carries the revision of that instance's current
successful catalog. A different provider instance, missing or stale catalog,
or unsupported model or effort rejects the change. Omitting effort selects the
last effort used with that model on the instance, else the model's catalog
default ([model memory](settings-storage.md#defined-keys)). The accepted setting is durable and ships in Session
updates. A saved Session without the setting uses the latest Turn's selection
for direct sends.

The saved Session's model picker shows the next-message choice. Picking a
different model restores the last effort used with it, else its catalog
default. The picker and composer show
the accepted setting when the engine publishes it. A rejected change shows the
reason and keeps the last accepted setting. Model and work mode changes are
separate commands. If one combined action saves a model and fails to confirm a
mode change, the action reports that the model was saved.

A direct send captures the selection during admission. If it changes while the
provider version is being checked, the send is refused and the draft can be
resubmitted. The active Turn and [accepted queue entries](queued-messages-draft.md#captured-model-and-reasoning-effort)
keep their own selections.

T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` separates the next-model
command from a run's captured selection. ByteBite Code's Codex adapter sends the
requested choices on every Turn and on thread resume when needed. A live
Claude attachment applies changed model, effort and permission settings and
waits for their acknowledgements before sending the prompt. If a change is
refused or times out, an unpinned attachment is replaced and the same Turn
resumes with those settings as launch arguments. A pinned attachment stays
alive and the Turn fails before sending the prompt. A reported mismatch still
fails the Turn. A failed Turn holds any remaining queue, and the saved choice
remains available to change. See the
[runtime lifetime rules](provider-runtime-lifetime.md#settings-on-a-live-runtime)
for changes that always require a new process.

## Steer an active Turn

Steer sends guidance to the exact active Turn on its current provider instance.
A draft or a queued message can supply the guidance. The provider advertises
readiness only once its live Turn and effective settings are confirmed. The
command includes the Session, expected app Turn and provider instance. A
changed target or a request during Stop is refused. Each accepted command ID
has one durable admission receipt and at most one native write.

While a Turn works, Stop stays in the composer's send position even with a
draft (D-55). Enter queues the draft, and Mod+Enter steers while the working
Turn accepts guidance, on every provider (D-83). Settings → Sessions → "Messages sent while the agent
works" (`general.followUpBehavior`, `"queue"` or `"steer"`) swaps the two keys,
as T3 Code's `followUpBehavior` does: with Steer, Enter steers and Mod+Enter
queues. A missing or unrecognized value queues, which keeps the behavior from
before the setting (T3 Code defaults to Steer). A draft that cannot steer
(unsupported attachments, a Turn that accepts no guidance, Stop) still only queues. A missing
next-message model catalog blocks fresh Queue, but either shortcut assigned to Steer
can still reach a ready Turn. The queue shows Steer on an ordinary accepted
message during the same window. A Turn in Plan, a compaction and an OpenCode
agent that advertises no steering use the ordinary queue controls. Steering
targets the Turn shown when the action is taken. A refused admission keeps the
composer draft and shows the refusal. The guidance appears as the user's
message inside the steered Turn's work and folds with it; its delivery state,
and for the latest steer the provider's reason, show under it. The composer
shows no steer receipt (owner, 2026-11-27).

As soon as the user requests Stop, fresh drafts can only queue and the tray
no longer offers Steer. The empty composer explains that the queued message
waits for Resume after Stop. Each Session tracks its own Turn until the host takes
over, refuses the request or fails to acknowledge it within five seconds.
An unresolved Steer submission keeps its original shortcut blocked during
that wait. A retry on the same working Turn uses the original command id,
so a lost receipt cannot turn that shortcut into a second queued message.
Repeating a Queue whose receipt is missing uses the captured command even
while the next model catalog is loading. An alternate Queue leaves Enter
available for Steer. A plain Send whose receipt is missing keeps Enter for
its retry when the accepted Turn starts working.

Admission records the guidance as submitting. An acknowledgement for the exact
native Turn marks it applied, which means the provider accepted the input. A
native refusal or cancellation before writing marks it rejected. A lost,
malformed or wrong-Turn acknowledgement marks the delivery uncertain. The
outcome and original text remain in Session history. History shows the guidance as
the user's own message at its place in the Turn's work, marked sending, not
delivered or delivery uncertain until applied; it folds with that work when the
Turn settles. Stop, native terminal
events and application recovery settle any outstanding request. Stop revokes
the steer permit together with the Turn's answer permits before Stop is
recorded: guidance not yet sent is rejected, and guidance the provider is
already sending ends uncertain. ByteBite never resends the message or retries
an uncertain delivery.

When Claude completes its prompt first and then starts the user's waiting
steer (GEN-354), commit the completed Turn and the new active Turn together.
The first reply stays visible as a final answer. The guidance, photos and Skills
open the next Turn once, in the order Claude read them. This uses the same
runtime and control channel. A Stop from the preceding view still reaches
that work until it settles. Keep each result's usage separate and mark the
[missing checkpoint boundary](turn-changes.md) honestly. Agent messages
and app-composed deliveries keep their original Turn and receipt.

For a queued message, admission reserves that entry in place while delivery is
pending. A rejection releases it in its original position. Applied or uncertain
delivery removes it from the runnable queue. All other entries retain their
order and existing pause rules. This preserves ordinary queue continuation
without replaying possibly applied guidance.

## Commands and events

- Send a message to a Session: command id, Session id, text.
- Continue interrupted Turn or cancel restart continuation: command id, Session
  id, interrupted Turn id.
- The connection snapshot, Session control and sequenced restart-continuation
  updates carry the current offer and optional deadline.
- Session summaries say whether the Session is continuable and, if not, why.
- Provider availability carries the detected version and its compatibility status.

The provider boundary gains: start with or without an existing conversation
reference, a report of the confirmed reference, a report of the runtime's
ownership token, and a way to end a runtime from its token alone.

## Invariants

1. A follow-up sends one provider Turn on the live attachment or resumes the stored conversation before sending it on a fresh attachment. It never starts a new conversation, and never sends earlier Items as input.
2. The reference is only ever used with the provider instance that produced it.
3. A message is accepted once: a repeated command id returns its receipt and starts nothing, also across restart.
4. Nothing is replayed. Resuming does not re-run earlier work, re-open or re-answer earlier Requests, or duplicate earlier Items in ByteBite Code's history.
5. At most one runtime works on a conversation. A runtime left by a lost application run is ended by the application before another can start for any Session of this store; runtimes that belong to another store or another application are never touched.
6. A session-scoped approval is labelled "Allow for this turn". The Codex adapter closes the attachment after it submits a native session grant so the next Turn starts without the earlier grant.
7. Version compatibility follows D-54. Only a known-broken version blocks on version alone. See [provider checks](provider-checks.md#version-compatibility).
8. Non-blocking unsupported activity and oversized output never fail a Turn; a blocking unsupported request always does.
9. All durability, ordering, isolation and ownership invariants of [session lifecycle](session-lifecycle.md) and [durable-history.md](durable-history.md) hold for every Turn.

## Failure modes

- **Loss between provider confirmation and the stored reference:** the Session is recovered without a reference and is not continuable. The provider's orphaned conversation is left alone.
- **Loss during a follow-up:** the Turn is interrupted on recovery; the leftover runtime is ended at launch; the Session stays continuable. What the provider recorded for the cut-off turn is the provider's own state. The installed 0.167.0 resumed the interrupted Turn and completed a subsequent Turn in the direct protocol probe; application-owned cleanup is separately required by LT2.
- **Reaping fails:** work is refused with the reason and history stays readable; the record is kept for the next attempt.
- **Provider history and ByteBite Code history differ:** a Turn that failed before reaching the provider exists only in ByteBite Code. That is stated in the failed Turn's message, not hidden.

## Acceptance

Deterministic cases use the actual app, the production Codex adapter and the
scripted Codex peer, extended to keep conversations across runtimes.

| Id | Scenario | Required evidence |
| --- | --- | --- |
| T1 | Follow-up | A second compatible message uses the same process and conversation. After idle closure, the next message resumes the stored reference on a new process. All Turns keep their order and stable ids. |
| T2 | Restart, then continue | Quit, relaunch and select history with the provider both removed and restored: history readable. After the separately verified D-39 passive startup check, selection and renderer reads create zero additional provider traffic, including version probes. Then send: one resume, no replay of earlier approvals or work. |
| T3 | Not continuable | A migrated first-schema Session and a Session whose first Turn ended before confirmation: read-only composer with the explanation; a send command is refused with no provider traffic. |
| T4 | Resume failures | Conversation missing, enforcement mismatch on resume, provider missing: a failed Turn with the specific message, the user's message kept, no replacement conversation in the peer's journal, and a later attempt possible. Missing workspace is refused before a Turn exists. |
| T5 | Loss and reaping | Kill the host during a follow-up whose runtime has detached work. On relaunch the application itself ends that work before any send: its processes are gone, an unrelated sentinel and a runtime recorded by a different store are alive. Then a follow-up succeeds on one runtime. Fixture teardown is not counted as the evidence. |
| T6 | Approvals across Turns | An approval in the second Turn resolves there only; the first Turn's settled and expired Requests are unchanged; a stale answer to them is refused. The session-scoped choice shows its verified lifetime. |
| T7 | Older version and update | Dismiss the warning, send and finish on an older release, observe that a failed handshake still blocks, relaunch with a newer release and continue the saved Session. |
| T8 | Unsupported activity and large output | Peer emits an unmodelled non-blocking Item and output past the bound: notice, truncation marker, completed Turn. The existing blocking-capability case still fails. |

Headless tests add only what the UI cannot force: a duplicate send across
restart, a send racing terminal settlement, and loss exactly between
confirmation and the stored reference.

Real provider, explicit and bounded:

| Id | Scenario | Required evidence |
| --- | --- | --- |
| LT1 | Real follow-up after restart | A file-writing first Turn, Quit and relaunch, a second file-writing Turn. The trace shows a resume of the same conversation and both files are correct on disk. |
| LT2 | Real loss | Start real detached work. Freeze the observed owned runtime and worker before host loss so provider cleanup cannot race the measurement, then kill the host. The worker remains alive before relaunch. Require the new application's successful kernel SIGKILL observation for that worker in the recorded runtime coalition, then its disappearance and removal of owned-runtime records before a successful follow-up. Fixture teardown is not the cleanup evidence. |

## Differences from the reference

T3 Code can inject history into a new provider conversation. ByteBite Code continues only the confirmed conversation. Runtime lifetime differences are recorded in the [runtime specification](provider-runtime-lifetime.md#differences-from-the-reference).

## Open questions

None for the owner. Answers of 2026-11-13, already applied above:

1. A session-scoped approval keeps its provider option and its Turn-scoped label.
2. A follow-up that fails after acceptance keeps the user's message and records a failed Turn. A known-broken release or missing workspace is refused before acceptance, leaving the draft in the composer. D-54 replaced D-33's version acknowledgement.
3. Sessions created between the foundation and this package have no reference and stay read-only.

The Step 1 investigation settled the required points without a conflicting owner decision. Missing workspace is checked locally: the observed provider accepted a nonexistent cwd on resume. The available 0.166.0 initialization succeeded, but full continuation on that version was unverified in that investigation. Application acceptance passed; the delivery record is in [continuation delivery record](../archive/session-continuation-brief.md).
