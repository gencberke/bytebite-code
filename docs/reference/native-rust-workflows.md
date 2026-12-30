# Native workflow evidence

Keep the IDs in the [pre-split inventory](native-rust-gaps.csv) stable.
Each section records changes against that baseline, the checks that could
expose a failure, and remaining limits. The [ownership map](native-rust-ownership.md)
assigns findings from the independent review. Runtime evidence below used
isolated profiles, scripted providers and the GPUI acceptance build. Visual
comparison and owner acceptance have separate gates in the [plan](../plans/native-rust-desktop.md).

## Draft, send, Stop and recovery

The first workflow starts at the [client split](native-rust-ownership.md#independent-review-of-the-split-at-b0b5e0e3).
The range `b0b5e0e3..d7317348` includes the split follow-ups. The Mac
evidence root is `artifacts/gen-410/night-20261230/`. Each flow directory
records its build input, driver log and private profile path. Results reuse
earlier runs for unchanged paths.

### Where the time and state go

1. The focused composer owns selection and uncommitted input. A committed
   edit starts a 110 ms debounce. Submit flushes the edit before asking the
   client to append an attempt. The client uses an immediate SQLite
   transaction and FULL synchronization. A failed write leaves the edit
   visible and cannot start work. [Writer contention](native-rust-comparison.md#stronger-recovery-checks)
   fell from 5,147 to 33 ms on the diagnostic build. Slow physical writes
   can still block the window.
2. A new attempt carries a client-issued ID and observed target. The engine
   commits admission and the receipt before provider effects. An accepted
   queue entry can precede its Turn. The 32-slot ordinary and control lanes
   reject additional work when full. Results reserve 32 of 96 slots for
   control. Capacity bounds outstanding work. Worker time has no fixed
   maximum. The pressure probe stalled a second Stop before `e61b4383`.
3. The subscription batches up to 24 events for up to 8 ms after a content
   append. A control change ends the batch. A sequence gap triggers a fresh
   subscription. The accepted result can reach its issuing editor after
   another tab has already opened the Session. Settlement checks the actual
   ID and saved edit and moves just the remaining context. Closing a window
   with marked text waits for composition and the resulting draft decision.
4. On restart, Check delivery uses the ordinary lane and waits up to 10 s.
   A scan starts with visible file conflicts. Each click checks at most 16
   records and advances to earlier IDs. A miss gives no authority to resend
   or release a file. The engine can separately prove an unclaimed batch.
   Durable journal size and the cost of decoding it still grow with distinct
   unresolved corrections. The two stores have separate transactions.

### Failures and evidence

| Inventory or risk | What now holds | Evidence |
| --- | --- | --- |
| `extra-late-receipt` | A lost result reopens the original attempt. An appended edit survives acceptance. A correction, later attachment or archived destination stays recoverable. A duplicate proof cannot consume the next edit. Refusal and pre-admission failure preserve earlier attempts. | `modifier-red` sent an unwanted queue item. `modifier-v1`, `context-v1`, `cap-app/lost-first-receipt.log`, `cap-app/lost-send-context.log` and client delivery tests exercise the fixed paths. |
| `extra-recall` | Up in an empty editor reads the complete saved body and eligible files. Typing or replacing the editor cancels a pending copy. A sent Skill is not reattached by Up. | `long-red` hit the 2 MiB read ceiling. `long-final` recovered 2 MiB + 5 bytes, accepted a suffix and reopened it with one original send. `intake-green/recall-message.log` covers the two-file case. |
| `conversation-retry` | Try again reads the complete eligible failed message while a different draft remains intact. The same prepared retry cannot be submitted twice. | `retry-confirm-red` and `long-candidate` exercise the engine and client beyond 16 MiB with a scripted peer. The window checks in `long-nearby` cover `main-retry` and `main-retry-empty` at normal sizes. |
| `conversation-restore` | Edit stopped message restores two independent attachment copies. It preserves a newly selected Skill and quoted comment. Up leaves that occupied draft alone. | `stopped-red` lacked the action. `restore-context-v2` exposed swallowed Enter. `restore-context-v4` covers Enter, Tab, arrow selection, correct provider input and retained context. |
| Stop, quit and failures | An unreadable saved draft leaves Stop reachable and requires Retry before editing. An active input composition cannot escape the last save check. | `stop-baseline`, `stop-fixed`, `authority-lock`, `quit-ime-lock-red` and `quit-ime-v1`. The locked quit originally kept only `draft`. Reopening now recovers `draftに` with zero sends. |
| File preparation and queue edits | Enter observes the queue as well as the Turn. Removing a queued message during preparation keeps both files and the edit for review. An unchanged destination still sends once. | `intake-red` queued the second message and emptied the draft. `intake-green` also checks the later first receipt, original handles after source removal and final saved words. |
| Many missing results | Distinct corrections no longer permanently block the shared New editor. Previously the seventeenth attempt failed. Existing IDs stay available after restart. | `cap-red` and `cap-v1` with 14 focused checks in 1.08 s after a 5.85 s test build. The window probe below exercises actual pagination. |

### Abrupt exit and independent review

With a real first receipt held, a scripted provider already streaming and
the newer edit confirmed on disk, the harness terminated only its private
app process. A fresh process marked the same Turn interrupted. Check
delivery recovered the same Session, Turn and unsent suffix. The trace had
one thread start and one Turn start. The first check observed the accepted
receipt 55 ms after the Enter step. The saved edit was observed 138 ms
after the next text step. The reopened draft check finished 67 ms after the
click. These are driver event intervals from one run.

A second isolated run inserted 32 distinct missing records after termination.
Three checks reached the original receipt. All 32 sibling commands remained
with their identities and became check-only. The first comparison missed
that expected flag. A separate read verified the flags, content, IDs,
provider trace and final state in `crash-v1/reconciliation.json`.

The split reviewers' work and control findings are [assigned here](native-rust-ownership.md#independent-review-of-the-split-at-b0b5e0e3).
The follow-up reviews in `review/recovery-risk-opus.md` and
`review/journal-cap-opus.md` led to the corrected file gate, fail-closed
receipt hints and paged checks. Retain the documented
[Steer identity](../specs/durable-history.md#transactions-and-recovery)
for a different Turn. The beta test explicitly requires a new command
there. The independent intake probe exposed the changed-queue case.
The archived-receipt test now checks the saved draft in its existing run
instead of repeating the same arrangement. The final intake pair took
8.95 s after an 11.2 s diagnostic build. Windows verified 53 client tests
in 4.40 s at `c19bad0c` after separate 15 min 31 s app and 8 min 55 s test
builds. That session had no interactive desktop.

The Gemini Neon xHigh review of `d7317348` (`review/recovery-complete-neon.md`)
identified a skipped page when a check ended early. The regression lost
the only real hit between plain misses. A scan now advances only after the
window applies a full page of successful misses. A hit resets the cursor,
an abandoned read leaves it alone and a changed prefix starts at the newest
conflict. Seven focused checks passed in 0.49 s. The amended regression
also inserted new attempts between pages. The second app termination
(`crash-v2/yes.log`) recovered the unsent suffix with all 32 distinct
other IDs intact and one provider start.

The other two findings proposed suppressing a different keyboard action
during a pending check. Keep beta.1's existing primary and alternate
bindings. `session-composer.tsx` and `composer-flow.ts` keep the original
action on its shortcut and allow a distinct offered action. This is the
[different action rule](../specs/durable-history.md#transactions-and-recovery).
The modifier proof covers both a real alternate and the case where only
one action was available. A modifier alone cannot invent an alternate.
