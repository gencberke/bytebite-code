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
   edit starts a 110 ms debounce of at most one second. Submit flushes the
   edit before asking the client to append an attempt. The client uses an immediate SQLite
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

## Local shell, Sessions, sidebar, tabs, search and Archive

`434e9e82..f6f67281` covers the third workflow up to the local desktop
candidate in `candidates/f6f67281`. The owner moved Remote out of GEN-410
on 30 December. Earlier cross-computer work remains in the range.
The inventory row `sidebar-archive-computers` and the cross-computer
portions of shared rows move to the later plan.

### Local ownership

* The engine accepts or rejects a Session selection. The window owns the
  editor, tab layout and focus. Closing the active tab or pane waits for
  its neighbor's acceptance. A newer edit, a different selection or a
  Find action supersedes an outstanding request. The palette keeps the
  query and draft if the selection is rejected.
* Settings belongs to its first pane until that pane closes. Back uncovers
  the editor. Close removes the Settings tab. Extensions has no Session
  tab. Forward from either page waits for a confirmed local selection.
  The window history holds at most 100 places.
* The sidebar tray and Settings use the same
  [local Restore action](../../apps/native/src/preferences/general/archive.rs).
  It checks the original archive event, including after reconnection.
  The tray also revalidates the displayed entry on click. A late result
  can report an error without reopening a dismissed page.
* The sidebar preview reads the last Turn on demand. It does not select a
  Session. Escape dismisses an open preview before stopping work. A pending
  hover alone cannot consume Stop. The status controls remain available
  with the sidebar collapsed.

### Failure evidence and review

Paths below are relative to the Mac evidence root above. The test runs
share the existing journeys and scripted providers. Dispatch counts,
saved drafts, identity and focus determine the result.

| Behavior or inventory row | Failure and verification |
| --- | --- |
| `extra-sidebar-peek`, `extra-status-collapsed`, `sidebar-session-preview` | `rail-red`, `hover-stop-red2` and `hover-exit-red` exposed missing or stuck overlays and lost Escape. `hover-final` exercised edge hover, drag, menu, exit and preview over 81 and 40 steps. `preview-activate2` covered keyboard activation. |
| `shell-shortcuts` | `shortcuts-red` lost focus. `shortcuts-v1` checked grouped shortcuts and focus return. The final window journey also opens and dismisses Help on a short viewport. |
| `extra-identity` | `ca3892fd` aligned the private Quit label and Windows icon resources. `identity/verified-win.log` checked the six embedded sizes. Keep the private name. Installed Dock and taskbar appearance remain platform qualification work. |
| Close, Find and search | `close-tab-red`, `find-close-red3` and `palette-open-red2` lost a tab or displaced an edit before acceptance. `close-pane-v1`, `find-close-green` and `palette-open-final` covered refusal, Retry and changes during dispatch. |
| Restore, undo and pending work | `archive-oneclick-v1` passed tray, Settings refresh, offline recovery and a competing restore. `close-archive` checked Undo in the foreground. |
| Window pages and splits | `settings-red-a` failed at steps 37, 27 and 56 of Extensions, history and window commands. After fixing the tab location, `settings-green-a` still selected the wrong pane on mouse-down. `settings-closed-a` (41 steps), `settings-green-a/history-race.log` (40) and `settings-split-b` (94) preserved the two original conversations in the history race and the 37-byte unsent draft in the split. The split sent one prompt. `settings-shell-a` passed 12 focused tests. |

The independent review in `review/local-window-neon.md` found one more
case. Returning to the already active tab under Settings could let a late
Forward receipt move the editor. `settings-reselect-red-a` reproduced it
at step 43. After `f6f67281` unified page dismissal on tab selection,
`settings-reselect-green-a` passed 49 steps in 4.394 s with two distinct
conversations and exactly two sends. Compilation took 21.814 s.

Independent review records in `review/shell-previews-neon.md` and
`review/panes-find-neon.md` led to stable row focus, cleanup on pointer
exit, selection reconciliation and pruning stale Find highlights. The
local comparison in `local-shell-review/NOTES.md` distinguished Back from
Close. The new checks extend the existing scenarios so one launch covers
the transition and the saved work that must survive it.

Windows at `52495818` passed 20 local command, import and inspector tab
tests. Ten additional matches were outside this scope. Debian at `69ca032c`
passed four private Xvfb journeys in 48.12 seconds, excluding compilation
(`linux-sidebars/local-shell-a-checks.log`). Each dispatched once, preserved
the unsent draft and passed SQLite integrity checks. Windows built `fc6f12cd` in
534.72 s. Its command run took 0.44 s, with 27 local checks passing and
three computer-specific matches excluded. Debian suspended the same
build when it switched to battery. These are intermediate builds. The five-target comparison and owner acceptance remain open.

## Local approvals, questions and delegation

`2719f667..8e5b87a3` covers workflow four. The local evidence root is
`artifacts/gen-410/night-20261230/`. The Mac diagnostic build, launcher
and two scripted providers are in `candidates/8e5b87a3` with checksums.
Earlier checks below exercised their own revisions within this range.

### Decisions and delivery

- The engine owns the pending request and records its outcome in Session
  history. The client keys a form by Session and request, checks the engine
  epoch and current prompt, and shares it across replacement tabs. Only
  the active pane edits it. The command contains the original identity and
  ordered answers. An admission receipt alone cannot confirm provider delivery.
- `requests-approval`, `requests-allow` and `requests-deny` cover the
  locked choice and a second click while waiting. Only the allowed operation
  wrote its file. For `conversation-receipt-details` and `requests-receipt`,
  `approval-receipt` read both pages of the declined command after restart,
  including a Unicode character at the page boundary (22 + 12 steps).
  `child-approve-second` decided two overlapping requests in reverse order
  and checked the provider routing for `requests-child` and `requests-multiple`.
- `question-nav-a` covered required steps, keyboard navigation, free text,
  changing a choice and reading prior answers with a new one pending
  (141 steps in 17.8 s). `multi-focused` checked the exact multi-select
  array in one scripted Claude run. These cover `requests-invalid`,
  `requests-single`, `requests-text` and `requests-multi`. The focused
  form tests include prompt replacement across a stream gap
  (`requests-stale`), 129 prompts and selection and text size boundaries.
- For `extra-request-lifetime` and `requests-unconfirmed`, the real
  `question-pair` journey now changes panes and replaces the tab, then
  interrupts delivery before engine admission. The retry card and a stale
  global warning used to coexist through the next question
  (`answer-lost-red`, step 82). Only the form owns that warning now.
  Explicit retry preserved the full command, including its token. Each
  distinct request received its answer once (`answer-lost-green`, 84 steps
  in 5.96 s). An uncertain provider outcome after submission remains visible
  in history and cannot trigger automatic retry.

### Tasks, delegation and Archive

- `inspector-tasks` now exposes the conversation jump, elapsed time,
  direct Stop and pending or uncertain outcomes. A jump racing initial
  history lost its position in `task-tab-red`. The corrected journey
  preserved typing and reached the intended item in 46 steps (4.46 s).
  `task-ends-visible-a` checked the final output across 17 pages.
- For `inspector-children` and `inspector-child-history`, the engine
  supplies the current task for each child. The panel follows a continuation
  even after being parked. The timeline keeps the earlier result. Private
  reasoning cannot become a public summary. `child-park-red` exposed a
  stale task ID even though the text was correct. `agent-summary-a`
  passed both the parked and live paths (23 + 82 steps). The engine tests
  exercise the 500-row limit. A full multi-page panel was not timed.
- `sidebar-archive-blocked`, `sidebar-archive-wait` and
  `extra-archive-delegation` share the engine's set of running task IDs.
  The owner can cancel the specific wait and see why an archive did not
  occur. An old click could cancel a replacement wait (`rearm-green-a`
  protects the fix). At step 56 of `archive-review-red`, a continuation
  with the same count could be interrupted without review. The engine
  compares the exact reviewed set under the same lock before acting.
  `archive-focus` refused the old decision, dismissed it with Escape and
  stopped only the newly reviewed tasks (82 steps, five scripted dispatches, 6.35 s).

The independent reviews are under `review/`. The task jump, wait identity,
parked selection, summary pagination and redundant progress reads from
`local-task-neon.md`, `local-waits-neon.md` and `local-child-flow-neon.md`
are addressed. The legacy wait flag and suppression of duplicate successful
delegation rows follow beta.1. The original work remains in history.
`local-requests-opus.md` and `local-archive-review-opus.md` found no
additional reproducible failure in the supplied code. The existing journeys
now exercise the new transitions without separate launches for each
control. Windows passed 31 local checks at `14cb8d6e`. Platform UI and
visual qualification remain separate.

## Local files, Changes, terminal, media and previews

`a1fbc5e6..1bb51509` covers the 50 entries in workflow five. The runnable
build and checksums are in `candidates/1bb51509`. Mac evidence is
under `artifacts/gen-410/night-20261230/`. The driver used the real native
window, disposable stores, local workspaces and scripted providers.
Where a launch or copy was intercepted, the evidence stops at that boundary.

### Workspace state and user actions

- **Changes.** The inspector requests a Git snapshot for the selected
  path and layer. Reloading just the diff left Back showing an older list
  (`changes-refresh-red`, step 18). The list and selection now move
  together. The inspector and open Session details refresh when another
  Session in that workspace finishes. `linked-panel-a`, `linked-sessions-a`,
  `details-change-linked` and `changes-disappear` include an empty list and a
  disappearing patch. The focused-window refresh floor is ten seconds.
  There is no poll per key.
- **Review.** An edited or staged file cannot silently replace the original
  quoted lines. `diff-review-b` checked the warning. Removing a comment then
  left focus on its unmounted button. `comment-edit-b` passed 79 steps,
  including eight checks of both drafts and their saved state after adding,
  editing, cancelling and removing the original range. Only the two initial
  Turns reached the peer.
- **Files.** Preserve names and paths across refresh. The old tree opened
  the next row after a rename. `files-rename-red`, `files-lost-red` and
  `files-up-red` cover three ways to lose the selection. `files-up-green`
  and `deleted-search` also check recovery after recreation. Output links
  use the full path. `generated-green` opened the fifth CSV despite a duplicate
  basename. `generated-mixed` separated five outputs from one change.
- **Tabs.** `panel-menu-c` passed 111 steps and 44 after restart. Drag a tab,
  move it from either menu action without replacing the selected file, reach
  both overflow edges using the keyboard and hide and reopen the panel.
  Compare the restored window before deliberately resizing it.
- **Editor.** The client checks the workspace and resolves the saved editor
  at launch. A late error used to show up in a different Session. In
  `editor-position-b`, a real link opened line 1, column 3. The private
  launcher probe held the request through a switch, failed once, and saw
  the same target on Retry. Duplicate input while opening caused no launch.
  The general editor spec allows external absolute targets. The narrower
  GEN-410 `extra-editor-route` rule retains workspace confinement.
  `doc-image-red` and `doc-image-green` cover explicit file actions on a
  verified local file with an invalid image. This does not grant access to
  absent files, links or denied entries.
- **Terminal.** `export-refresh-a` checked the resume command digest and
  explicit refresh twice. The first refresh imported one Turn and the second
  imported none. Neither launched a provider. The route is Session details
  and the user's own terminal. `handoff-unicode-green-b` checks macOS folder
  spelling. No user terminal, real editor or system clipboard was used.

### Saved files and reply content

- **Attachments.** The engine owns the sent bytes. `attachment-focus-green`
  verified wrapping between dialog controls on an image and a text attachment.
  `saved-images-b` removed the test sources before Send and opened two distinct
  charts named Chart.png through Session details. Temporarily withholding
  just the first private copy produced a visible failure. Retry returned
  its original ID and decoded color. Escape restored visible focus and the
  draft. The first run lost focus on the closed Details row.
- **Replies.** `fence-complete` shows readable source during an incomplete
  fence, then a diagram and highlighted Rust. `illustration-green` separates
  a pending preview from an invalid diagram or rejected formula.
  `rich-links-app` and `links-missing-green` protect references across cards.
  `local-tables-a` checked five CSV or Markdown digests, numeric order in
  both directions, stable ties, reset and the inline source order.
- **Gallery and live pages.** Only visible picture cards compete for reads
  (`image-visible-green`). `gallery-trap-fix` checked keyboard containment,
  activation of the correct file and focus on return. Failed live pages wait
  for explicit Retry. `live-retry-route`, `live-focus-green` and
  `expanded-return` check temporary covers, expansion and narrow return.
  Windows video codecs, host counts on all targets and graphical comparison
  remain platform checks.

### Playback and document controls

- The verified recording owns duration and the last playable offset. The
  previous decoder lost four seconds from two PCM fixtures. `sound-duration-b`
  checked the last 250 ms against 2,000 samples. `sound-clocks-green` and
  `sound-replaced` keep each Chat's paused position and discard stale state
  after replacement at the same path. These check playback state and sample
  counts. They do not qualify speakers or system codecs.
- `sound-seek-b` turned six rapid key presses into an initial request and
  one final request. Dragging sends one seek on release. An independent
  review found that Stop during opening could resume at 10 s. The same
  operation in `sound-opening-green` resumes at zero. A superseded Pause
  cannot restart playback. `opening-handoff` includes 24 switches, one
  worker and one replaceable pending request. Repeated links share the
  time but only the initiating card owns the controls.
- Escape restores the current number before closing an expanded file.
  Page Up once stayed on page 2 (`doc-paging-red`). `doc-copy-a` checked
  the actual scaled PDF selection against the digest of “Weekly activity”
  at 75%. `doc-bounds` checked scrolling and the 50–300% limits. `docs-more`
  covered a 40-page PDF, Word, sheet selection, a broken PDF and Retry.
  Encrypted input is refused in the isolated reader tests.
- The supplied deck only has text. The first custom image-only slide
  failed at step 18 in `local-slide-test/slide-red`. `slide-final-a` checked
  48 steps through the original deck and PDF. The title and subtitle use
  the layout and master boxes. `local-slide-mixed/slide-mixed-a` checked
  56 steps including a PNG at 10%, a JPEG at 40%, expansion, 150%, 75%
  and a return to the parked second slide. The external target has a
  matching package member. It still showed only the caption and warning.
  `slide-photo-red` failed on the internal JPEG. `slide-photo-b` passed
  22 document checks in 0.02 s after a 9.73 s build. The diagnostic app
  took 23.46 s to build and the original deck journey took 4.61 s.
- The passive reader uses revision-bound ranges and one slide task per
  inspector. Only local slide, layout, master and raster parts participate.
  Decoded frames share an 8 MiB allowance per slide. Each slide releases
  its GPU images when evicted or parked. Nonrepresentable pages explicitly
  fall back to text. Complex DrawingML, theme details, master artwork,
  Word pagination and images, and spreadsheet styling and charts remain
  visual comparison gaps. The navigation evidence does not establish
  fidelity for these states.

### Seven open and close cycles

`local-slide-life/slide-life-b` opened a two-slide presentation seven
times in the same hidden Mac driver, navigated to the image-only page
and returned to Changes. Each page used a 1,536 × 1,152 PNG. The 114
steps produced one scripted Turn. Host physical footprint sampled at
400 ms peaked at 111.11 MiB. The last three open-page medians were
103.39 MiB each. The final 30 s and 60 s samples both read 88.52 MiB.
After five seconds of the last idle interval, process physical disk
read and write counters stayed flat. This isolated lifetime check
excludes helper and provider costs. Keep the paired foreground workload
and GPU measurements separate.

### Review and remaining checks

The files below are in `review/` at the evidence root. The candidate
is a diagnostic build with a private launcher and scripted peer. Use the
per-run source manifests to identify the earlier builds.

- `local-files-neon.md` led to selection guards, Retry and queued refresh
  fixes. The parent Changes list has no wrapped source rows to remount.
  `local-media-neon.md` led to mounted keyboard targets, focus return and
  gallery control fixes. The expanded reply has its own mount path. The
  shell cover and page lifetime decisions precede the individual card
  mounts. The supplied snippets alone did not include these gates.
- `local-audio-neon.md` and `local-ownership-opus.md` led to the bounded
  handoff, stale source, duplicate controls and Stop fixes above. The
  proposed editor identity race required reassigning a Session after its
  first receipt. No such reassignment was found on this route.
- The app journeys share the same scripted Turn where possible. The
  additional checks protect stale selections, missing files, playback
  handoff, quote ownership and access to original content. The earlier
  Windows runs passed 33 checks at `f1599d4f` and 13 at `2602c7f1`.
  The latter run took 0.74 s after a 520.95 s build. These were compiled
  controls without interactive desktop access. Debian remained on battery.
- Follow-up on `local-slides-neon.md`. A malformed relationship hid a
  readable caption at step 39 of `local-slide-contrast/slide-contrast-red`.
  The same 45 steps passed in `slide-contrast-c`. Light text now uses dark
  ink on plain white paper, while text on an image retains its own color.
  A jump drops obsolete work before admitting the next visible read.
  `local-slide-jump/slide-jump-a` reached the correct twelfth and first
  pages after rapid jumps across expensive slides (49 steps). The
  screenshots verify the displayed pages, not worker cancellation latency.
  Windows passed 25 document and table checks at `1bb51509` before this
  follow-up, with 520.96 s for compilation and 0.76 s for execution.

## Local setup, Settings, Usage and Extensions

The range `c9a2f42b..3717b8c3` covers the 77 local onboarding, settings
and extension entries in workflow 6. It includes the slide follow-up
recorded above. Evidence uses the Mac root and private profiles described
at the start of this file. Each run's `source` lists its inputs, including
uncommitted changes. The workflow records behavior and limits by family.
It does not change the original gap inventory or certify visual parity.

### Setup, profiles and commands

- **First run.** A later click can replace an unconfirmed editor or
  appearance choice. The pending form survives Back. The engine owns
  each setting and the completion marker. `setup-last-red` failed at
  step 31. The corrected onboarding and reopen checks covered the final
  value. `settings-controls/onboarding` passed 37 steps with no provider
  work dispatched. The optional account step was skipped. For incompatible
  agents, `setup-manual-b` checked the copied recovery command by digest
  (10 steps). `setup-older-b` kept an older usable agent available (7).
  Neither ran an installation.
- **Account access.** `profile-locked-red` let Cancel hide a submitted
  removal at step 16. The corrected run held submission and completed
  42 steps. A changed affected count or profile invalidates confirmation.
  A refusal before submission leaves the dialog dismissible. A read-only
  storage transition during the dialog still needs direct verification.
  A job belongs to one provider instance. The sign-in controls, including
  Claude email, check the profile again and hold the submitted request
  until the receipt and its event sequence or a running job. Cancel remains
  available once the engine takes over. A failed subsequent check no longer
  hides a failed sign-in's retry in Settings.
- **Add provider.** `resume-settings-restoration-red` lost a pending
  restore when navigating away at step 64. `resume-setup-flow-c` passed
  86 steps with zero Turns. `resume-restore-ready/030.png` shows both
  setup lines after the scripted provider became ready. The restored
  instance never requests automatic sign-in. A new named account follows
  its own first signed-out result, including after a missing tool.
  A browser attempt consumes that automatic action even on refusal.
  Read-only review in `review/resume-provider-opus.md` found a revision
  race before the first displayed check. The initial revision now uses
  the new UUID returned on add. Edits get fresh revisions, and engine
  admission checks the observed revision, check and epoch again. The
  stale executable in `resume-queued-login-red-tests` was accepted.
  Four focused engine cases passed in `resume-queued-login-green-tests`.
  Two failures in `resume-setup-red-tests` passed with ten related
  checks in `resume-setup-b-tests`. Browser work used a fake account.
- **Recheck.** The row and Check all share admission. With the ordinary
  lane held, two rapid clicks in `control-double` recorded six accepted
  commands across the journey. The corrected `control-single` recorded
  five, the same as one click in `control-after-open`. The 26 steps
  rechecked a scripted signed-out account and sent a single Turn on the
  previously selected second account. The fixture disables external
  browser sign-in. Neither live credentials nor live updates were used.
- **Diagnostics.** The local error reader and provider folder have
  separate lifetimes. `settings-controls/local-log` checked focus and
  both dismissal paths (20 steps). In `control-double/local-log` a
  directory in place of a reserved log file caused the folder request
  to fail. Frame 010 showed Retry on the correct row. This tests a
  failed directory check. File manager launch is still OS-specific.

### Saved choices and display

- **Retention and Sessions.** Confirming a shorter period is conditional
  on the engine still holding the period that was reviewed.
  `retention-stale-red` failed before the admission check. `period-guard-a`
  passed it. The 61-step app journey in `retention-guard-a` also disabled
  retention during an event gap and verified the stored value.
  `local-choices/settings-retry` included ordinary lane saturation,
  independent continuation and resume choices, recovery, refusal and a
  pending profile removal. It does not simulate a live usage reset.
- **Titles.** A receipt can precede the stream. With reconnect held,
  clearing the model still left an effort menu. In `titles-stale-red`
  that menu wrote the removed model back with high effort. The two
  controls now share a revision-checked settings read. Refresh never
  submits a write. In `titles-clear-green` the effort menu disappeared
  and SQLite still had no title model after reconnect (29 steps, zero
  dispatches). Selecting a model from the new menu remains possible.
- **Transcript and Sidebar.** `reads-layout-c` lost the first 16 KiB
  page after changing the command default. `local-choices-read/large-output`
  kept manually opened details through two default changes, checked
  the content digests, paged the growing output and stopped one Turn
  (47 steps). Compact cards now put the harness after the status when
  requested. Compare frame 017 of `card-trailing-red` and
  `card-trailing-green` with the Settings preview.
- **Appearance and Scene.** Two increments behind a held dispatch
  produced 15 instead of 16 in `guards-native/settings-retry`. The fixed
  76 steps in `local-choices` verified 16 in the applied palette and
  SQLite. Streamed replies now use the saved motion preference. The
  preference test covers system and explicit choices. After close-to-hide
  `scene-return-red` found a paused preview. `scene-return-a/mac-quit`
  verified new painted frames, two staged attachments and the 37-byte
  draft in 41 steps. Native translucency and frame pacing still need
  paired target checks.

### Usage, local resources and power

- **History and limits.** `usage-read-red` exposed two lost results.
  Four checks passed in `usage-read-green`. One scan owns a period at
  a time. An incomplete scan reports omitted data and a failed reread
  retains the period's last known result and timestamp. The three totals
  in `usage-totals-c` were 121, 37 and 121. A writer lock alone did
  not block the WAL reader. With one table temporarily unavailable in
  a disposable database, `usage-unavailable-b` kept 121 until Retry
  returned 126 (26 steps). The restored database passed quick_check.
  `usage-clock-red` showed an unchanged balance across reset.
  `usage-clock-green` redrew at the boundary with one scripted read.
- **Costs.** `resume-usage-a` switched between two periods without
  sending a Turn. The example charge changed from $0.42 to $0.21,
  leaving 37 unpriced tokens distinct. Estimates, reported charges and
  free usage remain separate. A reported charge has no invented split
  by token type. See frames 011, 014, 016 and 020.
- **Resources.** A Session row used to dispatch a selection without
  registering a navigation request. In `resource-open-red` the menu
  stayed open and the active Session remained hidden. `resource-return-a`
  used the normal tab path, preserved the other tab's 22-byte draft
  and stopped the existing Turn (45 steps, one provider dispatch).
  `tooltip-open-b` exposed CPU on the second sample, retained generation
  1 into the popover, stopped demand on dismissal and began generation
  2 without a CPU figure (23 steps). The driver had initially compared
  an incomplete object with the entire sample. The log already showed
  a CPU reading. The corrected probe compared full samples.
- **Keep awake.** The Linux logind call now runs off the UI thread.
  The controller has one acquisition in flight and retains only the
  latest request. `hold-and-sign-in` covered a late success after a mode
  change, refusal, retry and quit with a private fake. The revision
  assertion moved into the On to Off transition. Real logind cancellation
  is unverified. A nonresponsive service can still occupy one worker.

### Extensions

- **Server changes.** `server-replaced-red` used a changed declaration
  after review. `server-replaced-green` checked rejection before login.
  Mixed setup now preserves each destination outcome. The 38 steps in
  `extensions-retry-done` wrote a Figma declaration, made the other
  destination stale and reviewed only its retry. The successful file
  kept its bytes and inode. The Project kept an unrelated comment.
  Compare frames 021, 027 and 035. `guards-native/extensions` covered
  navigation and return to the original Session (41 steps).
- **Shared Skills.** The engine serializes permissions and link edits.
  It checks conflicting Project permissions and keeps the link private
  until the other reader is protected. The local store retains an opaque
  configuration revision, name, destination and origin in the additive
  `extension_skill_guards` table. Only an unchanged, app-owned guard
  can be released after unlink. A failed prerequisite may leave a deny
  in place. Removing it blindly could erase a manual decision.
  `skill-guard-red`, `skill-already-off-red` and `skill-removed-red`
  exposed missing protection, unnecessary refusal and writing to a
  removed owner. `skill-removed-green` checked reopening the temporary
  store, a preexisting deny, user edits, conflicting Project permissions,
  a different origin and removed readers and owners. `guard-adapter-a`
  covered JSON and JSONC. A linked CLI pair was not exercised.
- **Retry and stale readers.** A second changed destination used to
  mask a successful retry of the first one. `resume-two-stale-fixed`
  confirmed success and retained the other refusal at step 30. A later
  route removal now blocks creating a shared link even if an old
  permission still exists. See `skill-stale-route-red-tests`,
  `skill-stale-route-green-tests` and `skill-stale-nearby-tests`.

### Related fixes and limits

- The document review reopened two cases from workflow 5.
  `resume-office-a` checked a complete multi-byte cell copy by digest
  and Word pictures in reading order. External images were not fetched.
  The preview keeps a 50,000-row, 128-column, 200,000-slot and 16 MiB
  text limit. Word reflows content and limits picture decoding to
  32 attempts and 8 MiB. Spreadsheet selection, formatting and exact
  Word pagination still need comparison.
- `review/resume-desktop-neon.md` found no new actionable defect in
  `0768795b..2e22c905`. Mac passed 18 focused checks in
  `resume-combined-a-tests`. Windows passed 33 checks at `0768795b`
  and 19 at `2e22c905` (524.75 s compile, 0.90 s execution for the
  latter). The final Mac diagnostic build took 23.52 s and the Settings
  journey 5.36 s. `candidates/3717b8c3/PROVENANCE.txt` accounts for
  the plan-only commit during the build. No live provider, update,
  installed app, desktop notification service or user profile was used.
  Platform qualification and visual comparison remain open.

## Local notifications and updates

The local part of workflow 7 spans `14896e5b..6209f2b6`. Of the 60 original
inventory rows, 44 explicitly name Remote and `extra-startup` describes a
signed-in Remote switch. The following 15 rows concern the local desktop.
Evidence is under the Mac root above, including the private driver in
`candidates/6209f2b6`. Each earlier result belongs to its recorded inputs.

### Notifications

- `settings-notifications`, `settings-events`, `settings-prompt`,
  `settings-permission` and `settings-unavailable` share the process
  notification worker. The OS supplies permission. One request can be in
  flight, and its result cannot enable notifications after leaving the
  page or changing engine. A pending opt-out takes effect immediately.
  The client retains the last accepted choice until its event arrives.
  A rejected later save cannot discard it. An uncertain outcome suppresses
  affected alerts until a fresh snapshot or a confirmed replacement.
  `resume-notify-receipt-red-tests` and `resume-notify-offline-red` exposed
  a missing sequence and a lost category edit. `resume-notification-selections`
  persisted both categories off with the master switch on across a gap
  (27 steps). `resume-uncertain-alert-red-tests` delivered one unwanted
  alert. All nine checks passed in `resume-uncertain-alert-green-tests`.
- `shell-notification` and `shell-missing` use the ordinary Session selection
  route. `resume-notification-open-c` opens the original from Settings, then
  a missing target. The New draft survives with its exact text, one scripted
  Turn in total (20 steps, 3.22 s). The driver enters after OS activation.
  Permission and delivery use a recording center. Native service availability,
  OS permission prompts, actual activation and badges remain target checks.
  The first probe had no scripted completion and never reached activation.

### Provider releases

- `status-updates`, `status-checking`, `status-available` and `status-failed`
  share pending actions across Providers and the status menu. The engine
  validates the selected offer or result again under its lock. A queued
  dismissal cannot erase a newer failure. A second account cannot launch
  another installer for the same kind. Manual instructions remain copyable.
  See `resume-update-dismiss-{red,green}-tests`, `resume-update-twice-red-tests`,
  `resume-update-once-tests` and `resume-update-status-final` (27 steps).
  Frame 016 shows the second control locked and 024 the unavailable result.
  No actual provider installation ran.
- The success indicator counts three seconds only while visible, focused
  and the updates menu is closed. A failed automatic dismissal cannot erase
  the user's own error. A single deadline retries with bounded backoff.
  See `resume-auto-red-b-tests`, `resume-auto-green-tests` and
  `resume-auto-notice-tests`.

### Application releases

- `settings-changelog`, `settings-channel` and `status-app-update` use the
  installed history, saved channel and an independent app check. The host
  supplies no key or transport in a private build. Manual refresh reports
  the need for a release build without contacting a catalog.
  `resume-release-beta` records the private failure and persisted Beta
  choice in 23 steps. `resume-release-c-check` verifies the two offline
  paths to the installed notes in 23 steps.
- `extra-signed-update` has a shared confirmation and restart path. The
  selected offer, channel and package are checked again. A fresh user
  choice invalidates the old download. The engine compares the saved
  channel when reserving idle shutdown. Restart cannot authorize Stop or
  discard. Failed saves and new work block it. Only clean shutdown and
  release of both locks allow the single handoff. A disposed test package
  and a declining installer exercised this path, including reopening the
  same store with the old host still alive. See `resume-restart-{red,green}-tests`,
  `resume-app-updates-tests` (14 checks) and `resume-update-locks-tests` (3).
  `resume-release-b-quit` covered marked text and cancelling Quit during
  work in 17 and 41 steps. The earlier hidden run could not commit marked
  text on blur. Both checks used focused windows.
- Distribution identity, a pinned key, bounded live transport, scheduled
  checks, platform installation, installer preparation and relaunch remain
  open for signed upgrade rehearsal in step 7. No private candidate offers
  a simulated upgrade. No release, platform or visual acceptance is claimed.

### Independent review and boundary

Opus findings in `review/resume-updates-opus.md` and
`review/resume-restart-qa-opus.md` led to bounded dismissal retries,
channel validation, preservation of the shutdown result, layout flush
before reservation and a test of both locks. An absent Settings value
is null, so imported Beta remains the fallback. Frame capture changes
memory only. A finishing window cannot schedule a new layout write.

Gemini Neon reviewed through `a5ca1597` in `review/resume-alerts-neon.md`.
The unconfirmed opt-out failed before the fix. Closing to background
retains the same receiver, and a new Desktop creates its own notification
state. Resetting submitted edits on every same-epoch gap would lose pending
choices. Settings alone does not pause a visible indicator. The beta allows
a guarded single-kind action during a release check and blocks Update all.
See the beta's `provider-update-requests.ts` and the provider checks spec.

The cross-workflow exit evidence includes `cap-app/lost-first-receipt.log`
and `lost-send-context.log` for late delivery, the restart evidence under
workflow 1, and `archive-oneclick-v1` for both Restore surfaces including
offline recovery and a competing restore. Linux completed 24 focused
checks at `3717b8c3` after cooling (18 min 12 s compile, 1.12 s test
process). That run covers awake, provider setup and retention only.
