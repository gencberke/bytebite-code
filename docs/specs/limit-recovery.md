# Resume after a provider usage limit

Status: agreed

[GEN-72](https://linear.app/gencberke/issue/GEN-72) records the visible design choice.

Sources: [GEN-72](https://linear.app/gencberke/issue/GEN-72), inventory row O16,
[D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior) and
[D-71](../decisions.md#d-71-m2-scope-and-choices-settled-at-its-start) item 7.
Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
studied from source: `apps/server/src/orchestration-v2/UsageLimitRecoveryWorker.ts`,
`Orchestrator.ts` (arming, the continuation claim, Stop), `ProjectionStore.ts`
(recovery candidates and wake time), `Adapters/CodexAdapterV2.ts`,
`Adapters/ClaudeAdapterV2.ts`, `apps/server/src/provider/codexUsageLimits.ts`,
`CodexManagedErrors.ts`, `acp/AntigravityTurnOutcome.ts`,
`packages/contracts/src/settings.ts`,
`packages/client-runtime/src/state/threadExecution.ts`, and in `apps/web/src`
`components/chat/UsageLimitRecoveryBanner.tsx`, `useComposerResume.ts`,
`TimelineWorkEntryRow.tsx`, `components/Sidebar.logic.ts`,
`sidebar/SidebarThreadRow.tsx` and `settings/SettingsPanels.tsx`.

## Purpose

When a provider ends a Turn because the account's usage allowance is used up,
the Session says so, shows the reset time the provider reported, and offers
Resume. Resume at reset, chosen for one Session or for all by a global
setting, continues the Session once after that reset. Reading plan windows
belongs to [usage limits](usage-limits.md); this domain never estimates a
reset or derives quota data the provider did not supply. Snooze and reset
credits are not part of it.

## Terms

- **Limit failure:** a Turn failure the adapter classifies as an exhausted
  usage allowance, with an optional reset instant.
- **Limited Session:** a Session whose latest Turn ended with a limit failure.
- **Arm:** a saved choice to start one continuation at the reset (Resume at
  reset).
- **Limit continuation:** the new Turn that asks the provider to continue
  where the limited Turn stopped.

## Entities

| Entity | Identity and fields |
| --- | --- |
| Turn limit | On a Turn that failed with a limit failure only: `resetsAtMs`, the provider's reset instant in epoch milliseconds, when it reported a usable one. Saved with the Turn. It never changes after settlement. |
| Session limit | On the Session summary while its latest Turn has a limit failure: `turnId`, `resetsAtMs` as on the Turn, `autoResumeAtMs` while armed (equal to the reset), and `obstacle`, the reason the last automatic attempt was refused. Saved with the Session and published with every change. |
| Recovery identity | The Session, the limited Turn and its reset instant. An arm and a claim belong to one identity. |
| Limit continuation provenance | On the continuation Turn: the limited Turn's id and whether the start was automatic. Saved with the Turn. |
| Setting | `general.autoResumeLimited`, a boolean saved with the other settings, default off. On, it arms each new eligible limit failure. |

The engine also holds one wake timer per armed Session for the current
application run. It is not saved; a new run creates it again from the saved arm.

## Provider detection

Each adapter classifies its own terminal failure. Only a terminal failure can
be a limit failure: an error the provider says it will retry is not.

**Codex.**

- A Turn is a limit failure when its terminal error, or its last error
  notification that will not retry, has the error kind `usageLimitExceeded`
  or `rateLimitExceeded`, or `responseTooManyFailedAttempts` with HTTP status
  429. The message is the error's additional details when present, else its
  message.
- The Codex error carries no reset instant. The adapter takes it from the
  latest account rate-limit snapshot its runtime received, using the `codex`
  bucket as [usage limits](usage-limits.md#sources) does. Among windows at
  100% used, when every such window reports a reset, the reset is the latest
  of them. Otherwise there is none. See open question 1.

**Claude Code.**

- During a Turn, a `rate_limit_event` with status `rejected` marks its window
  (`rateLimitType`, else `unknown`) as rejected with its `resetsAt`, unless
  overage is allowed (`overageStatus` `allowed` or `allowed_warning`,
  `isUsingOverage` or `overageInUse`). A later `allowed` or `allowed_warning`
  event, or one with overage allowed, clears that window. An assistant
  message with error `rate_limit` counts as rejected too; its
  `api_error_params.rate_limit_info` gives the window and reset when present.
- The result is a limit failure when the Turn saw a rejected window or a
  rate-limited assistant message, the sign-in did not fail, the result is not
  a success with an API status other than 429, and its terminal reason is
  absent, `api_error` or `blocking_limit`. A success result with API status
  429 is a limit failure without a rejected window too, as in T3 Code.
- The reset is the latest reset of the rejected windows when each of them has
  one, else none. A 429 whose text ends "(reset after 1h 2m 3s)" (an API-key
  or gateway account) resets that long after the result arrived.
- Overload (529), context overflow and every other API error are not limit
  failures.

**Antigravity.**

- A prompt result with stop reason `refusal` is a limit failure: the agent
  reports an exhausted quota (`QUOTA_EXHAUSTED`) only this way. The Turn fails
  with "You have reached your Antigravity quota for this period." instead of
  completing with a notice, as T3 Code does.
- The protocol carries no reset, so an Antigravity limit offers Resume only.
  A quota error the agent ends as `end_turn` is not detected. T3 Code reads
  both from the agent's native session log; see open question 2.

**OpenCode.**

- No usage limit is detected on OpenCode: how a quota error arrives is not
  observed, so the Turn fails with the provider's message and Resume is not
  offered ([OpenCode](opencode.md), decision 9).

For every provider, a reset value that does not parse, is not positive or
lies beyond the representable range counts as none.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Turn working or stopping | The adapter reports a limit failure | In one saved transition the Turn settles Failed with the provider's message and its limit, pending Requests expire as for any failed Turn, waiting queue entries are held with the reason "Usage limit reached", and the Session limit names the Turn and reset. Before the provider confirmed a conversation, only the Turn keeps its limit: the Session cannot continue, so it has no Session limit. |
| Limited, not armed | The setting is on, the reset is later than the Turn's settlement time and at most 24 hours past now, the user did not stop the Turn, the work does not belong to a running delegated task, and the Session is not archived | Arm automatically for that reset. |
| Limited, not armed | The user chooses Resume at reset, under the same time and Session conditions, including after a delegated task settles | Arm, whatever the setting. |
| Limited with no reset, a reset at or before settlement, or one more than 24 hours past | Any | No arm. Resume is offered alone. |
| Armed | The wall clock reaches the reset | Claim the continuation automatically. |
| Limited or armed | The user chooses Resume | Claim the continuation manually, with or without a reset. An arm is consumed. |
| Claiming | Eligibility holds | One saved transition creates the continuation Turn with the opening described below, on the same provider instance and conversation, with the Session's next-message model, effort and work mode, and clears the Session limit. A manual Resume also releases the held queue; its entries follow FIFO after the continuation completes normally. An automatic start leaves them held. |
| Claiming manually | Eligibility fails | Refused with the reason. The limit and any arm stay. |
| Claiming automatically | Eligibility fails | The arm is cleared and its reason shown as the obstacle; Resume stays. While the provider updates, the claim waits instead and runs once the update ends. Quitting, a deletion in progress, an update that finished during the check, and a wall clock that stepped back before the reset keep the arm; it claims after them. |
| Armed | The user chooses Cancel | The arm is cleared. Resume and Resume at reset stay. |
| Armed | The setting is turned off | The arm stays, as in T3 Code. See open question 3. |
| Limited or armed | A newer Turn starts (a direct send, or queue Resume starting the head) | The Session limit and arm clear. The old Turn keeps its limit in history. |
| Armed | Archive, manual or by inactivity | Refused with "This session will resume when its usage limit resets. Cancel the resume, then archive."; the inactivity sweep skips it ([archive](session-archive.md)). An archived Session never wakes, so archiving would drop the resume. |
| Limited, not armed | The Session is archived | Nothing can be armed or claimed while archived (Resume and Resume at reset are refused until restore). Restoring it rechecks eligibility. An arm saved on a Session archived before this rule (GEN-309) also waits for the restore, then claims once if due. |
| Limited or armed | The Session is deleted | The limit, arm and timer go with it. |
| Continuation working | It fails with a limit failure again | A new identity. A later reset can arm again when the automatic continuation produced work. A retry that hits another limit before any work stays disarmed, explains why, and keeps manual Resume and Resume at reset available. |
| Saved arm | The application starts | After startup has ended the previous run's owned runtimes, the timer is created again and eligibility rechecked. A due arm claims once. |
| Turn stopping | Its limit failure arrives after the user's Stop | The Turn is limited but not armed automatically. The user may still choose Resume at reset. |

When both a limit and a paused nonempty queue offer actions, the notice
says Resume turn (Resume turn now when armed) and the tray says Resume queue.
The latter starts at the queue head. A saved delivery awaiting confirmation
can itself be that first entry. The two commands retain the rules above.

Work here is the same evidence that confirms a queued delivery after its
prompt, including agent output, tool work, a new provider-native root child
launch or a Request. Reports about existing children and terminal cleanup
alone do not qualify. Setup, connection and failure alone do not qualify.
Distinct productive continuations have no fixed count limit.

Eligibility for a claim: the limited Turn is still the latest Turn and the
Session limit names it; no Turn is active; the Session is not archived or
being deleted; no Request waits; the Session has its provider conversation
reference; its provider instance is still registered; and the ordinary
follow-up admission passes (workspace present, version gate, branch switch,
provider update). An automatic claim also needs the arm for the same reset,
the reset reached and the current run's timer.

## Commands and events

- `ResumeLimitedTurn { commandId, sessionId, turnId }`: the user's Resume.
  The receipt names the continuation Turn.
- `SetLimitAutoResume { commandId, sessionId, turnId, enabled }`: Resume at
  reset when `enabled`, Cancel otherwise. Arming is refused with the reason
  when the conditions above do not hold.
- The setting is written with the existing settings command.
- Every command is deduplicated by command id, also across restart.
- `TurnChanged` carries the Turn limit and continuation provenance;
  `SessionChanged` and the snapshot carry the Session limit. No other event is
  added.
- The normal continuation sends "Continue where you left off." and shows
  that message. It never resends user input.
- When the limited Turn was [delivering a delegated result or child
  Request](session-delegation.md#result-delivery) and no work confirmed
  delivery, retry that outstanding input. Keep its child line in history
  instead of the generic message (owner, 2026-12-12). The automatic
  continuation notice still applies. Other waiting entries keep their order.

## Display

- The limited Turn shows a notice where its failure notice would be: one faint
  line with a clock in the warning tone, "Usage limit reached." and the
  reset, with its actions inline (owner choice on 2026-12-06 of three compared
  placements). The reset is given the reset in local time without a zone,
  as the app shows other times: the time alone today, else the short date and
  time, with the year when not this year. It reads "Resets at" before the reset,
  "Reset at" after it, and "Reset time unknown." when there is none. The
  provider's own message is not shown. An earlier limited Turn, and the
  limit of an archived Session until it is restored, keep the notice without
  actions. The notice follows the clock.
- When a failed Claude subagent wakes the parent and the only outcome is a
  limit, show the failed background siblings from that launch Turn as one
  collapsed group above the notice. Their details stay in Subagents. A
  subsequent notification with only initialization and an empty success
  reports the child's end without starting a Turn or clearing the limit
  and its arm. Real provider work still opens a Turn.
- Actions: Resume; Resume at reset while the reset lies ahead and arming is
  possible. While armed the
  notice reads "Resumes at" the reset time and offers Resume now and Cancel.
  All are small quiet buttons on the line.
  An obstacle is shown in the notice.
- A continuation Turn started automatically says so in its opening: "Resumed
  automatically after the usage limit reset."
- The Session row shows a Limited state, "Usage limit reached", as a clock
  in a warning tone, armed or not. In Activity a limited Session is in
  Needs you whether read or not, ranked with failures.
- The held queue shows the reason "Usage limit reached".
- Settings → Sessions has the switch "Resume after usage limits": "For new
  limits, allow one automatic retry per reset. Turning this off keeps scheduled
  retries. Cancel them in each session."

## Invariants

1. Only an adapter's classification sets a Turn limit. Context overflow,
   transport failure, overload, a failed sign-in, an error the provider will
   retry, and a full window in [usage limits](usage-limits.md) alone never do.
2. A reset comes only from values the provider reported for that Turn or its
   runtime. Nothing is estimated from window durations or percentages.
3. A timer, a manual Resume, a repeated command and a restart together start
   at most one continuation per recovery identity.
4. A continuation uses the limited Turn's provider instance and conversation,
   never replays a user prompt and never consumes another queued entry.
   Only confirmation clears a retried delivery.
5. A reset at or before the Turn's settlement never arms, and a reset more
   than 24 hours past is never newly armed, so a stale reset cannot loop.
6. An arm survives restart. A due saved arm claims once, after startup cleanup.
7. After Cancel, a newer Turn, archive or delete, an earlier timer cannot
   start a continuation.
8. With the setting off and no Resume at reset chosen, nothing starts by itself.
9. A due arm claims within 60 seconds of its reset by the wall clock, also
   after the computer slept.
10. An automatic continuation leaves a held queue held; a manual Resume
    releases it.

## Failure modes

- **Missing or unusable reset:** the notice says the reset time is unknown and
  Resume stays available.
- **Workspace or provider unavailable:** a manual Resume is refused with the
  reason; an automatic claim records it as the obstacle. The limit stays.
- **Crash before the claim commits:** the arm is still saved and claims after
  startup.
- **Crash after the claim commits:** the continuation Turn exists and is
  recovered as interrupted under [continuation](session-continuation.md). It
  is not started again.
- **Storage failure:** nothing is armed or claimed.
- **Clock change:** an arm claims at the first check at or after the reset by
  the wall clock.

## Acceptance

Scripted cases run the production adapters against the scripted peers.

| Id | Scenario | Required evidence |
| --- | --- | --- |
| LR1 | Limit with a reset (Codex, Claude Code) | The Turn fails limited with the scripted reset; the Session limit and held queue reason appear. |
| LR2 | Limit without a reset (all three) | Limited, reset unknown, no arm with the setting on; Resume continues on the same conversation. |
| LR3 | Not a limit | Overload, context overflow and a retried rate limit settle as ordinary failures or retries. |

Engine integration on a real store adds what the UI cannot force: restart with
a saved arm; a timer and a manual Resume racing for one claim; Cancel, Stop and
a newer Turn invalidating an arm; a reset at settlement and one more than 24
hours past not arming; an automatic claim refused by a missing workspace.

The native case runs one scripted limit with a short reset: the notice, Resume
at reset, the automatic continuation and the Limited row, light and dark.

## Differences from the reference

- Snooze (`snoozeLimitedThreads`, Snooze until reset, Wake now) is not part of
  O16 and is left out.
- T3 Code's ChatGPT-sharing codes, their partner wording and "Copy request for
  admin" belong to its managed ChatGPT connection, which ByteBite Code does not have.
- T3 Code shows the limit in a banner above the composer. Placement follows the
  approved design (D-50 leaves appearance to it).
- T3 Code's adapters also add a Claude notice when a window is first rejected
  mid-Turn, and fill in a Codex reset that arrives after the failure. See open
  question 4.

## Open questions

Each is built as recommended overnight (GEN-72).

1. **Codex reset from the account snapshot.** O16's Keep text says automatic
   resume uses a reset "only when the provider's limit error reports one". The
   Codex error never does; T3 Code takes the latest reset of the windows at
   100% in the snapshot the same runtime received. Recommendation: follow T3
   Code and amend O16. Every value is the provider's own; without it Codex
   never resumes automatically.
2. **Antigravity's native session log.** T3 Code reads the agent's private
   SQLite log for the error step, its quota reset time or delay, and errors
   ending as `end_turn`. The format was not observed with the installed
   `agy` 1.5.20. Recommendation: ship the typed `refusal` limit with Resume
   only here, and read the log in the later Antigravity usage slice
   ([GEN-299](https://linear.app/gencberke/issue/GEN-299)).
3. **Turning the setting off.** T3 Code keeps existing arms; the earlier draft
   cleared them, as restart continuation does. Recommendation: follow T3 Code.
   Each arm is visible with Cancel on its notice and Session row.
4. **Two adapter extras.** T3 Code adds a Claude notice when a window is first
   rejected mid-Turn, and fills in a Codex reset reported after the failure.
   Recommendation: leave both out. The settled notice shows the limit once,
   and a late reset needs notifications after the Turn ends.
5. **A refused automatic claim.** T3 Code's sweep tries again on its next
   tick. Recommendation: clear the arm and show the obstacle, as above, so a
   missing workspace does not retry silently; wait only for a provider update.
