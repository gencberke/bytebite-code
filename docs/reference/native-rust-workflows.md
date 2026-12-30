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

## Conversation, history, queue, Side chats and forks

The second workflow starts at `c3eee991`. The [inventory](native-rust-gaps.csv)
is the original comparison. These are its three changed checks.

| Inventory ID | User outcome | Mac evidence |
| --- | --- | --- |
| `conversation-workspace` | A managed Session without a Project shows its workspace. At 800 px, hover reveals the full truncated path. | `eee07667`, `workspace-probe`. Captured path and scripted provider working directory matched. |
| `side-chat-edit-stopped` | Edit restores the exact stopped question with a separately removable quote. A leading Markdown quote in the question stays literal. | `84bb7bed`. Before, `side-origin-visible` showed 40 bytes of flattened text. After, `side-sent-visible2` frame 024 shows 14 bytes and the chip. |
| `side-chat-retry` | Try again uses the last failed Side request and keeps the newer note. A lost retry result leads to Check delivery. Stop interrupts just that pane. | `side-final`, including the 50-step `side-recovery`. Four starts and three interrupts across both conversations. The four Side cases took 16.99 s after a 10.51 s diagnostic build. |

The window retains the submitted structured question by parent, child and
Turn only after a matching result. After restart a settled Side message has
no inferred quote structure. This follows the [Side draft lifetime](../specs/side-chat.md).
The driver used a known passage through the quote action. It did not drag
a selection. Initial and follow-up editors block edits during a pending
send. The independent note next to Try again is a different draft.

### What a receipt proves

- `f02394f0` ties a Side chat or fork opening to the exact saved command,
  source, destination, lineage and host epoch. The source owns the receipt.
  A deleted child cannot be reopened by a lost result. A synthetic refusal
  after a failed history write is insufficient. The original question
  stays available until the editor can take it back. See `launch-red`,
  `launch-v2`, `launch-focus` and `opening-v3`.
- A crash after reservation but before admission left one opening locked
  indefinitely. With `8b0f88e4`, only an explicit Check delivery can close
  that reservation. The engine checks for a live source, healthy storage
  and a globally absent ID under its admission lock. It commits and reads
  back a refusal. A delayed original gets that same answer. A different
  owner or storage failure leaves the question pending. The typical
  message lookup stays read-only. `opening-red` failed before the change.
  In `opening-app2`, the driver seeded the reserved record between two app
  launches. The recovered text could be edited and sent once. The trace
  contained just the parent and the edited question.
- In `fork-lost-red` a later Send bound a fork. Checking the older failure
  then erased retyped text in the window and SQLite. `retype-red` exposed
  the same prefix loss in ordinary messages. `ab5e3c5d` distinguishes a
  correction made in this editor from unrelated records, even with both
  results late. A declined dispatch does not supersede the earlier edit.
  `be16792f` checks the exact admitted Turn when multiple fork openings fail.
  `correction-app` covered both outcomes and a normal follow-up in 13.08 s
  after a 27.32 s diagnostic build. `crash-v5` killed the private app before
  receipt, then checked the unsent suffix alone and with 32 additional
  unresolved IDs. Each case had one provider start.
- The independent client, engine and UI checks reuse the saved command.
  `conversation-nearby` covered two simultaneous histories, offline history
  and queued file intake. The background queue removal timed out recalling
  a message. The focused run in `conversation-visible` passed and kept the
  unsent note, with a single start and interrupt. The four passing journeys
  took 18.72 s.

### Cross-computer delivery and independent review

Astra QA traced a real second writer through the existing remote Send.
Gemini Neon xHigh identified a fork opening incorrectly settled by another
Turn's binding. `bind-files-red` reproduced this sequence with a saved
attachment. After the phone bound the fork, a check consumed a failed
local opening. `c8fd482e` records the binding Turn alongside the first
provider confirmation in a private, Session-owned table. The same
transaction publishes both. One indexed lookup classifies the admitted
Turn. Older stores may have no marker. In that case a bound fork's latest
Turn is safe to settle. A check for an earlier ambiguous Turn retains the
draft. Removing the Session cascades to its marker.

The four `session_fork` cases in `bind-files-v2` took 1.12 s after a 10.87 s
incremental build. The cold test build took 150.83 s. Both an in-flight
read and a fresh lookup after restart identified the original Item. Its
file could be copied back under a new draft ID. The phone's Send replayed
only its receipt. A separate case opened a pre-marker store. The four
assembled Mac cases in `bind-app` took 16.83 s after an 83.58 s diagnostic
build. Both fork outcomes retained A on disk. Side Stop and Undo passed.
The phone and saved file were exercised across real engine restarts using
the remote protocol. This was not a two-window device test.

The second Gemini finding proposed a quit warning for an edit made while
an ordinary Side request was locked. The editor and quote commands block
those edits. The focused input in `side-readonly` kept all 12 bytes through
Backspace during dispatch and again during uncertainty. It required no
quit prompt for the journaled message and did require one for the next
unsent note. No change to the quit policy. Opus 5.6 Medium reviewed
correction ordering and the gap between the stores. After a definitive
refusal the restored question follows the window-only draft lifetime.
These reviews are in `review/conversation-neon.md`, `review/fork-corrections-opus.md`
and `review/opening-opus.md` under the evidence root.

The checks extended the existing refusal and remote recovery journeys.
One terminal wait now serves both completed and failed Turns. No previous
behavior check was removed. The Mac driver bundle and checksums are in
`candidates/c8fd482e`. Platform qualification and full visual comparison
remain separate.
