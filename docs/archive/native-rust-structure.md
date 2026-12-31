# Give native state and engine commands clear owners

> Archived 2026-12-31 from `docs/plans/native-rust-structure.md`. All nine
> slices are done and reviewed. The owner accepted the 2,555 added production
> lines and closed the phase the same day. Current ownership lives in
> [Package ownership](../reference/native-rust-ownership.md#inside-the-window)
> and [Architecture](../architecture.md). What it left open is in the
> [native desktop plan](../plans/native-rust-desktop.md#left-open-by-the-structure-phase).

Status: complete

[GEN-410](https://linear.app/gencberke/issue/GEN-410) ·
[Native desktop plan](../plans/native-rust-desktop.md) ·
[Current ownership](../reference/native-rust-ownership.md) ·
[Invariants](../architecture.md#invariants-to-preserve) ·
[Glossary](../glossary.md)

**Goal.** A change to one conversation, the sidebar or one command family
should touch only its owner. Users see no difference: same screens, words,
order, timing guarantees, persistence and recovery. The code gets smaller
where it says the same thing twice.

**Why another architecture pass.** Earlier passes fixed real findings but
left the structure in place. They also added production code: +3,859 lines
for the package split, +1,250 and +337 for the two audits. The step 6 review
removed 179. None of them had to delete the path it replaced. This phase does.

**Position.** Run it after the current step 6 tuning is committed and before
[step 7](../plans/native-rust-desktop.md#7-prove-upgrades-and-obtain-acceptance),
which must qualify the final structure. It invalidates step 5 and 6 evidence
for the journeys each slice names.

**Completion owner.** The implementing agent owns each slice through its
evidence. A separate reviewer owns the verdict at each
[review stop](#review-stops). The owner decides scope changes.

## Rules for every slice

1. **Replace, don't layer.** The old path is deleted in the slice that adds
   the new one. No adapter, alias, feature flag or "temporary" second route
   survives the slice.
2. **No behavior change.** No feature, copy, visual or timing change rides
   along. A bug found on the way gets its own commit before or after, with a
   regression test. If current behavior looks wrong, preserve it and report it.
3. **Tests are the fixed point.** Journeys in `tests/native-rust/journeys.mjs`
   and engine integration tests stay unchanged. In-crate unit tests may move
   with their code. Changing an expectation means the slice changed behavior.
4. **Production lines do not grow.** Slices 1 to 3 build the seams and may add
   up to 400 lines together. Slice 5 must have recovered them. Every other
   slice ends at or below its starting count. This is a brake on layering,
   not a score. Never compress code, drop a check or shorten a useful comment
   to pass it. It replaces "line counts are never a target" for this phase only.
5. **Mechanical and semantic commits stay apart.** A move or rename is one
   commit that reviews as a move. The decision change is another.
6. **Stop on a false premise.** This plan comes from reading `8490b2ee`, not
   from running it. If the code contradicts it, record the contradiction and
   ask for review instead of working around it.

No macros, code generation or generic traits just to save lines. A seam needs
two real users today.

## Measure the structure

Run this from the repository root before and after every slice. Put both
outputs in the slice's commit message or handoff.

```sh
sed -n '/^```js structure$/,/^```$/p' docs/plans/native-rust-structure.md \
  | sed '1d;$d' | node --input-type=module -
```

```js structure
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
const test = /(^|\/)(tests?|acceptance|driver|bin)(\/|\.rs$)|_tests\.rs$|probe/
const files = execFileSync('git', ['ls-files', 'apps/native/src', 'crates'], { encoding: 'utf8' })
  .split('\n').filter((f) => f.endsWith('.rs') && !test.test(f))
const source = Object.fromEntries(files.map((f) => [f, readFileSync(f, 'utf8')]))
const native = files.filter((f) => f.startsWith('apps/native/src'))
const lines = (s) => s.split('\n').length - 1
const fn = /^( *)(?:pub(?:\([^)]*\))? )?(?:async |const )*fn (\w+)[\s\S]*?^\1\}/gm
const functions = (s) => [...s.matchAll(fn)].map((m) => ({ name: m[2], lines: lines(m[0]) + 1, head: m[0].split('{')[0] }))
const desktop = source['apps/native/src/desktop.rs'].split('pub struct Desktop {')[1].split('\n}')[0]
const impls = native.flatMap((f) =>
  [...source[f].matchAll(/^impl (?:super::)*Desktop \{\n([\s\S]*?)^\}/gm)].map((m) => ({ f, body: m[1] })))
const methods = impls.flatMap((i) => functions(i.body))
const largest = (list) => list.flatMap((f) => functions(source[f]).map((x) => ({ ...x, f })))
  .sort((a, b) => b.lines - a.lines).slice(0, 6).map((x) => `${x.name} ${x.lines}`).join(', ')
const count = (list, re) => list.reduce((n, f) => n + (source[f].match(re) ?? []).length, 0)
console.log({
  desktopFields: (desktop.match(/^ {4}(?:pub(?:\([^)]*\))? )?\w+: /gm) ?? []).length,
  implDesktopFiles: new Set(impls.map((i) => i.f)).size,
  implDesktopLines: impls.reduce((n, i) => n + lines(i.body), 0),
  implDesktopMethods: methods.length,
  methodsTakingTabId: methods.filter((m) => /key: TabId/.test(m.head)).length,
  weakDesktop: count(native, /WeakEntity<Desktop>/g),
  largestNative: largest(native),
  dispatchLocked: functions(source['crates/bytebite-code-engine/src/lib.rs']).find((x) => x.name === 'dispatch_locked')?.lines
})
```

| Measure | At `8490b2ee` | When the phase closes |
| --- | ---: | ---: |
| `Desktop` fields | 92 | 60 or fewer |
| Files with `impl Desktop` | 95 | 55 or fewer |
| Lines in `impl Desktop` | 30,272 | 14,000 or fewer |
| `Desktop` methods | 689 | 360 or fewer |
| `Desktop` methods taking `key: TabId` | 265 | 110 or fewer |
| `WeakEntity<Desktop>` in views | 3, one of them in `main.rs` | only `main.rs` |
| `dispatch_locked` lines | 1,838 | 300 or fewer |

The closing values follow from the areas that move: conversation, sidebar,
composer, delivery, intake, requests and choices hold 16,854 of those lines
and 337 methods, 157 of them keyed by tab. Side chats, forks and navigation
keep most of the rest. Miss a value rather than game it, and explain what
stayed and why. `Conversation` will become the largest type. That is fine
while every field in it concerns one tab.

For net production lines use `git diff --numstat <base>..HEAD -- '*.rs'`,
leaving out test, acceptance and driver files as the script does.

**Expected size.** These are estimates, not commitments:

| Work | Production lines | Why not more |
| --- | ---: | --- |
| Native ownership, slices 1 to 6 | −1,500 to −3,000 | Exact repetition there is only a few hundred lines. The gain is locality |
| Engine commands, slices 7 and 8 | about 0 to −500 | Decisions move. The rules themselves are needed |
| Adapters, slice 9 | −700 to −1,200, plus −1,000 to −2,000 test lines | OpenCode and Antigravity share about 800 lines in real blocks |

The two large reductions are outside this phase. The old shell and its tests
are about 190,000 lines and leave after step 7. Remote's second client is
about 13,300 lines in `apps/native/src/peer/` and belongs to the Remote plan.

## Where the code is now

`Desktop` in `apps/native/src/desktop.rs` owns the engine projection, every
tab, the sidebar, menus, pages and all receipts. Any method can change any
field, so no change is local.

| Area | Methods | Lines | Take `key: TabId` |
| --- | ---: | ---: | ---: |
| Conversation | 132 | 7,704 | 101 |
| Sidebar | 107 | 4,729 | 1 |
| Branches and Side chat | 95 | 3,151 | 58 |
| Navigation | 74 | 2,153 | 23 |
| Choices | 35 | 1,291 | 13 |
| Requests, composer, delivery, intake | 63 | 3,130 | 42 |
| Everything else | 183 | 7,410 | 27 |

Three facts shape the design:

- **Conversation methods want a conversation.** 119 methods that take a tab
  key touch nothing except that tab and read-only context. The code looks the
  tab up by key in 171 places.
- **The sidebar is nearly closed already.** 74 of its 107 methods use
  `sidebar_state`. Only 10 read `tabs`.
- **Views reach back through the window.** `TabContent` and `SessionRows` are
  cached entities but hold `WeakEntity<Desktop>`, observe all of `Desktop` and
  render by calling `desktop.update`. Any `notify` on the window redraws them.

## Target structure

```text
Desktop (window)          layout, navigation, tab lifetime, cross-tab work
  │  calls down with update()          ▲ children emit events upward
  ├── Sidebar
  ├── Conversation (one per tab, Side chats included)
  ├── Inspector, Preferences, Extensions, Search   (exist today)
  │
  └── Submissions         the only way to send an engine command
        │
        └── leaves: Model · WindowState · Notices · Appearance
```

| Owner | Kind | Owns | Never does |
| --- | --- | --- | --- |
| `Model` | `Entity`, existing client type | Engine projection | Notify for text fragments |
| `WindowState` | `Entity`, new | Panes, active tab, the page that covers the work, open popover and its trigger | Call another entity |
| `Notices` | `Entity`, new | The window's notice text | Decide what a failure means |
| `Appearance` | GPUI global, new | Palette and style | Hold view state |
| `Submissions` | `Entity`, new | `Dispatch`, online state, closing gate, archived-tab gate, `Configuration`, `TaskStops` | Render |
| `Sidebar` | `Entity`, new | Rows, filters, peek, session and project edits, archive tray, Activity | Open tabs itself |
| `Conversation` | `Entity`, replaces `Tab` and `TabContent` | One tab's draft, input, history, requests, queue, delivery and transcript view | Know its pane or its neighbors |
| `Desktop` | Window root | Tab map, navigation history, Side chat and fork coordination, window lifetime | Render inside a conversation or the sidebar |

New children receive the shared handles as one `Clone` struct, `Services`,
with exactly `model`, `window_state`, `notices` and `submissions`. Adding a
fifth handle needs a reason in the commit. It must not become a new `Desktop`.

### Rules that keep it safe

GPUI panics when an entity is read or updated while it is already being
updated. These rules make that impossible instead of unlikely:

1. **Updates go down, events go up.** A child never holds `Desktop`. It emits
   a typed event such as `SidebarEvent::OpenSession(id)`. The window handles
   it in a subscription, which runs after the child's update ends.
2. **Leaves stay leaves.** An update to `Model`, `WindowState` or `Notices`
   touches no other entity. Reading a leaf is then always safe.
3. **`Submissions` calls only leaves.**
4. **Engine changes are delivered in a fixed order by the window**, through
   direct `update` calls. Do not have children subscribe to `Model`: GPUI
   delivers subscriptions later and the present order would be lost.
5. **Answers are read, not pushed.** `covered`, `active_conversation` and
   `visible_conversation` become reads of `WindowState`. Do not copy them into
   children. `sync_surface` shows what copies cost.
6. **A cached view is invalidated by name.** Whoever changes what it draws
   notifies it. Start with today's breadth: every non-text change notifies all
   visible conversations, text only its own. Narrowing is separate work.

## Decisions and rejected options

| Question | Decision | Rejected, and why |
| --- | --- | --- |
| How does a result find its owner? | The submission carries a typed `Purpose` and the result returns it | A future per command loses the single FIFO, and a saved delivery must settle after its tab closes. A token map beside the queue adds a registration race and leaks |
| May a result have one owner only? | No. Fan-out is explicit per `Purpose` | "One token, one owner" would change behavior: a background task stop informs four parties today |
| How is the model shared? | `Entity<Model>` read at the point of use | `Rc<RefCell<_>>` moves borrow errors to runtime. Cloning it per event costs memory |
| One entity per tab or per concern? | One `Conversation` per tab | Separate draft, queue and transcript entities would need to talk to each other on every send |
| Do Side chats and forks move into `Conversation`? | Only their rendering. Coordination stays on the window | They always involve two conversations |
| How do engine decisions split? | Functions per command family returning a value | An event bus, actors, per-Session locks and repository traits stay rejected ([D-27, D-56](../decisions.md)) |
| Do all refusals become types? | Only those a caller branches on | About 376 refusals are only shown. Typing them adds code and helps no one |
| Is Remote's client merged? | Not here | The owner moved Remote to its own plan. Its write rules differ on purpose |

## Order and dependencies

```text
1 receipts → 2 changes → 3 shared owners → 4 sidebar → 5 conversation → 6 window
7 engine commands → 8 typed refusals          9 adapters
```

The three lines share no files except in slice 8, which touches one native
comparison. Work one line at a time in this checkout and serialize builds.
Start with slice 1.

### 1. Return each result to what asked for it

**Now.** `Desktop::received` in `desktop/delivery.rs` offers every result to
about 18 owners in turn. Each compares the token. Some stop the chain, some
do not, and the order carries meaning nobody wrote down.

**Change.** Add `Purpose` to `crates/bytebite-code-native-client/src/dispatch.rs`.
It is a plain enum without GPUI types. `submit` takes it, the lane carries it
and `ResultMessage` returns it. `received` becomes one exhaustive `match`
with no wildcard arm. Keep the FIFO, both lanes, their capacities, the
64-slot rule and the reserved delivery ids exactly as they are. Client-owned
submissions set their own purpose. Owners still check their own token, since
a late result can arrive after the owner moved on.

Before the match, an accepted Turn received while offline still expedites the
reconnect. `sync_configuration` runs for every result today, after the sidebar
and configuration owners and before selection. Keep that position in each arm.
"No" below assumes the owner still recognizes the token. If it no longer does,
the result falls through to the shared notice, as it does today. The arms:

| Purpose | Calls, in order | Shared notice on failure |
| --- | --- | --- |
| Message | Tab whose `sending` matches: `retry_receipt`, else `wait_for_fork` or `finish_delivery` | Only if no tab matches |
| Branch (fork, Side chat start) | `branch_receipt` | No |
| Side chat close or reopen | `close_receipt` | Unless the closing job took it |
| Stop | `stops`, then `close_receipt` if a closing Side chat waits on it | Unless the closing job took it |
| Background task stop | `task_stops`, each open inspector | Yes |
| All background tasks stop on Side chat close | `close_receipt` | Unless the closing job took it |
| Selection | `selection_receipt` | Yes |
| Initial provider | `declined_initial` and `cancel_initial`, else configuration | Not when declined |
| Work settings | `configuration` | Yes |
| Sidebar setting | `sidebar_receipt`, then `preferences` if it sent the change | Unless Preferences took it |
| Status | `status_requests`, with the `RetryNotice` branch | No |
| Preferences | `preferences` | No |
| Archive tray restore | `archive`, then the settings page if it is open | If unshown and no settings page |
| Transcript restore | `archive`, then the tab's `archive_restore` | No, it sets the tab's fault |
| Undo archive | `archive` when tracked, then `undo` and `settle_archive_undo` | Yes |
| Session action | For a tracked archive, `undo` and `settle_archive_undo` first, then `session_action_receipt` | Unless the dialog took it |
| Queue (including observed Stop tasks and send) | `queue_receipt` | No, it writes its own |
| Answer | `responses` | Unless an unconfirmed question still offers Retry |
| Restart choice | `restarts` | Yes |
| Other | None | Yes |

This table was derived by reading. **Prove it before deleting the chain.** In
an uncommitted patch, run the old chain and record which owners claimed each
token and whether the notice was set, compare that with the match for the same
result, and fail loudly on a difference. Run the journeys below with it. Fix
the table where it is wrong, then delete the chain and the patch.

**Delete.** The chain, the `bool` results that only meant "stop here" and
`RestoreReceipt::Forward`.

**Prove.** `lost-first-receipt`, `late-first-receipt`, `composing-first-receipt`,
`stop-before-receipt`, `lost-send-steer`, `fork-lost-send`, `initial-provider`,
`offline-selection`, `queue-remove`, `question-receipt`, `archive-undo`,
`archive-restore-race`, `archive-restore-offline`, `settings-retry`,
`inspector-tasks-retry`, `main-stop`, `side-stop`. Add one client test: a
refused, an accepted and a lost result each return with the purpose they were
sent with, in order, across both lanes.

### 2. Classify engine changes once

**Now.** `Desktop::apply` is 344 lines. It compares each event with the
previous model, sets ten flags and then runs about 20 follow-ups whose order
matters.

**Change.** Put the classification in the client next to `Model`:
`model.change(&event) -> Change` reads the model before the event is applied
and returns facts, for example "this Session settled in this workspace" or
"summaries changed". `Changes` collects them for a batch. It names what
happened, never what to refresh. The window loop becomes: classify, let the
owners observe, apply. The follow-ups move to one function that reads
`Changes` in the present order.

**Keep.** Observers see the model from before the event. A repeated final
status does not refresh twice. `ProviderUpdatesChanged` retires its deadline
right after its own event, not after the batch. A text-only batch does not
notify the window.

**Prove.** Client tests on `change`: new, restored, settled, moved, archived
and removed Sessions, plus two updates of one Session in a batch. Journeys
`delta-reply`, `stream-reply`, `tail-reply`, `archive-refresh`,
`activity-worktree`, `activity-archive`, `history-race`, `changes-refresh`.

### 3. Create the shared owners

One commit each, in this order. All are mechanical apart from the last.

1. `Entity<Model>`. `self.model` becomes `self.model.read(cx)`. Only the
   connection loop updates it.
2. `Appearance`. Delete palette copies pushed by `sync_surface` where the
   receiver can read the global. A change refreshes the window, so cached
   views redraw.
3. `Notices`. It replaces 84 writes to `self.notice`.
4. `WindowState`. Move `layout`, `active`, the covering page (`settings`,
   `library`, search, import) and `popover` with its trigger and return focus.
   The search and import entities stay with the window. `WindowState` knows
   only that they cover. Move `covered`, `visible_tabs` and similar questions
   with the data they read. `modal_blocks_input` needs the GPUI window, so it
   becomes a function over `WindowState` and `Window`.
5. `Submissions`. Move `send`, `send_observed`, `try_submit` and what they
   check. The archived-tab check reads `tabs` today. Give `Submissions` the
   set of Sessions open as archives, changed in the one setter that changes a
   tab's `archive`. `Preferences`, `LocalArchive`, `conversation/retry.rs` and
   the direct `dispatch.send` calls in `choices.rs` and `navigation.rs` apply
   fewer checks today. Route them through it with the difference kept as a
   named method. Do not give them the full gate.

Submissions verifies the purpose of configuration and task stop commands.
Exercise StopAllTasks, WorkSettings, Status, TranscriptRestore, Restart, Other,
and SidebarSetting from Preferences, plus a real refusal on the shared notice
path. Explain any line overrun without compressing code.

**Keep.** A refused command leaves no pending stop or configuration behind.
Stop works while the event stream is offline. Nothing is submitted once the
window is closing.

**Prove.** `offline-stop`, `offline-first-stop`, `offline-followup`,
`archive-offline`, `quit-composing`, `escape-stop`, `palette-theme`,
`palette-accents`, `launch-menus`, `session-menu-keys`, `window-commands`,
`screens`.

### 4. Make the sidebar its own view

**Change.** `Sidebar` takes `sidebar_state`, `sidebar_rows`, `sidebar_clock`,
`sidebar_list`, `activity`, `collapsed`, `show_counts`, `archive_heading`,
`session_menu_rename` and the peek focus. `SessionRows` stays the cached list
but renders from `Sidebar`. Its 107 methods move and lose the window.

Calls out become events: open or start a Session, dismiss, toggle a menu,
show settings, search or extensions, choose a folder, fork, open another
computer's tab. A handler that needs an answer first, such as "add a project
if the open surface can close", is one event the window handles completely.

**Keep.** Peek and hover timing, drag to the tab strip, focus return after a
menu, the row refresh deadline and the order "rebuild rows, retire tabs, then
settle Undo". Computers and archived sections of other computers move as they
are. Do not redesign them here.

**Prove.** `sidebar-peek`, `session-preview`, `session-keys`,
`session-menu-keys`, `archive-tray`, `archive-session`, `archive-undo`,
`activity-idle`, `activity-worktree`, `activity-archive`, `idle-composer`.
Rename a Session and a Project by hand in the driver build. Check that text
streaming renders the session list no more often than before.

### 5. Make each tab a conversation

The largest slice. Five commits at least, each complete on its own.

1. **Change the container.** Rename `Tab` to `Conversation` and store
   `HashMap<TabId, Entity<Conversation>>`. Methods stay on `Desktop` and go
   through `read` and `update`. `TabContent` **must stay separate here**:
   it renders by calling the window, which then reads the tab. If the tab were
   the entity being rendered, that read would panic.
2. **Move the transcript.** Rows, tools, reasoning, media, find, navigator and
   selection move to `Conversation`, which now implements `Render`. Delete
   `TabContent`. Keep the entity's identity for the tab's lifetime, because
   keyed Markdown state and its fade timer hang on it. List callbacks hold
   the conversation, not the window.
3. **Move composer, draft and intake.** Editor recovery, draft writes, skills,
   attachments and recall. Settings a draft shares with the engine stay behind
   `Submissions`.
4. **Move requests, queue and restart notices.** `Responses` splits by
   conversation. An answer still belongs to the exact Request it was shown for.
5. **Move delivery.** `finish_delivery`, `wait_for_fork`, deferred delivery and
   Stop state. A result whose tab has closed must still settle its saved
   record, so the window handles a `Message` result without a conversation.

**From the review of commit 2.** Settle these in the commit named:

- Commit 4: `recovery_button` and `recovery_notice` build the same button.
- Commit 5: `paint_controls` runs for every window frame and clones the
  whole message a retry would send. Pass the Turn id and build the target on
  the click.
- Commit 5: `composer` draws in one 500-line function. Split it by part once
  delivery has moved and its inputs stop changing.

After each commit no moved method takes `key: TabId`, and no copy remains on
`Desktop`. Opening, retiring and reusing tabs, Side chat pairing and forks
stay on the window. The conversation reports facts upward, for example
"delivered as Session X" or "quote into the Side chat", and the window decides
where that leads.

**Keep.** Never send twice. A failed draft write blocks nothing it does not
block today. Text composition is never interrupted by a receipt. Scroll
position, tail following and open details survive a reload. Hidden tabs keep
their draft and release what they release today.

**Prove, by commit.**

| Commit | Journeys |
| --- | --- |
| 1 | `pane-layout`, `side-recovery`, `restore-stopped`, `screens` |
| 2 | `reply-formats`, `reply-table`, `long-reply`, `large-output`, `find-occurrence`, `saved-images`, `reply-gallery`, `history-race`, `covered-stream`, `background-stream` |
| 3 | `draft-write-retry`, `idle-composer`, `recall-message`, `recall-text`, `attachments`, `draft-branch`, `quit-composing`, `welcome` |
| 4 | `question-many`, `question-multi`, `question-pair`, `approval-once`, `approval-deny`, `queue-documents`, `covered-queue-save`, `intake-queue-race`, `live-card`, `live-card-retry` |
| 5 | The slice 1 delivery journeys, `main-retry`, `fork-unbound`, `side-undo`, `panic-recovery` |

After commit 2 run one paired stream measurement as in
[the measurement guide](../../tests/native-rust/README.md). A conversation no
longer redraws because the window did, so streaming CPU may fall. The last
candidate used 11.5–12.5% against a 5–7% target. Report the result either way.

### 6. Reduce the window to a window

- Popover contents belong to whoever opens them. `WindowState` keeps which one
  is open. Move the model picker, work settings and details accordingly.
- `render` in `desktop/chrome.rs` changes state while drawing:
  `start_when_visible`, `sync_attachments`, `sync_file_drag`, page covering
  and pruning. Move each to the event that causes it. Leave one in place, with
  a comment, if it truly depends on layout known only while drawing.
- Shrink `sync_selection`. It copies 15 answers into `WindowState`, which
  rule 5 forbids. A stale copy already folded the wrong group. Move what the
  window state can own (the narrow panes, `switching_peer`, the open checkout)
  and pass the opened Session to the sidebar. What must stay derived is
  written in that one function only, before any child reads it.
- Remove what is left of `sync_surface`. Any remaining push needs a reason.
- Split `Desktop::new` by owner construction, since the owners now exist.
- Record the owners and the six safety rules in
  [architecture](../architecture.md#invariants-to-preserve) and
  [ownership](../reference/native-rust-ownership.md), so later work keeps them.

**Prove.** `launch-menus`, `whats-new`, `onboarding`, `extensions`,
`panel-documents`, `panel-editor`, `remote-pairing-focus`, `mac-quit`,
`window-commands`, `screens`.

### 7. Decide a command in one place

**Now.** `Engine::dispatch_locked` in `crates/bytebite-code-engine/src/lib.rs`
handles 64 commands in 1,838 lines, up from 1,141 on 20 November. It inspects
the command again in about 18 places, so a new command must be added to
several distant spots.

**Change.** The function keeps the sequence and gives up the rules:

```text
saved receipt → common refusals → family decision → admission → commit → after commit
```

A family decision takes the locked state and the command and returns
`Result<Decision, Refused>`:

- `Decision`: receipt ids, entity changes, the provider effect, the next
  selection and an `AfterCommit`.
- `AfterCommit`: a struct with one named field per follow-up, such as
  `cancel_title`, `cancel_admissions`, `stop_children` or `remove_worktree`.
  One function runs them in the order they run today. A struct keeps that
  order fixed. A list would let families reorder it by accident.
- `Refused`: either an ordinary refusal or one that returns at once.

Follow `bytebite-code-queue::decide`, `admission.rs` and `turn_start.rs`. They
already have this shape. Families go to the file that owns the concept.

One commit per family, each deleting its arms and its later re-checks:

1. Projects and folders.
2. Settings, providers, profiles and usage.
3. Draft, model and work settings.
4. Archive, restore, rename, pin and delete.
5. Queue and steering.
6. Side chat, fork and compaction.
7. Answers, background tasks and Interrupt.
8. Send, start, limit resume and restart continuation.

**Traps found while reading.**

- Some arms `return receipt` early. That skips `finish_restart`,
  `finish_limit_claim` and `observe_provider_version`. Others set an error and
  run them. Keep the difference through `Refused`.
- Interrupt revokes answer and steer permits **before** Stop is recorded, so
  no write starts after acceptance. This side effect stays in the decision.
- The version preflight drops the lock and enters again. State read before it
  is stale after it. The first pass never commits.
- Some follow-ups compare settings before and after the commit, not the
  command. Keep the comparison.
- Delegated tasks stop in the same hold of the lock as their parent's Stop.

**Keep.** One lock and one ordered writer. Receipt and entities in one
transaction. Publish after commit. A repeated command returns its saved
receipt and does nothing else.

**Prove.** Per family, the engine targets it touches: `queue_questions`,
`queue_start_admission`, `admission_races`, `stop_answer_permits`,
`session_fork`, `side_chat`, `session_worktrees`, `restart_continuation`,
`limit_recovery`, `update_gate`, `settings_storage`, `followup_preflight`,
`latest_turn_start`, `live_work`, and the matching in-crate tests. Use
`pnpm test:engine --suite bytebite-code-engine::<target>`. After family 8 run
`main-stop`, `side-stop`, `stop-before-receipt`, `delegate-approvals` and
`stream-reply` in the app.

`ingest_turn_event` (930 lines) has a similar shape. Leave it. Decide after
this slice whether the same form fits, using what it showed.

### 8. Give compared refusals a type

**Now.** Code decides by comparing English. Rewording a message silently
breaks it:

- `remote_queue.rs` matches 14 sentences from other modules.
- `desktop/conversation/queue.rs` compares "Queued message is no longer queued".
- `draft.rs` checks the start of a workspace error made in `managed_workspace.rs`.
- `peer/stream.rs` compares "Session unavailable".

**Change.** Add an optional `refusal` to `CommandReceipt` beside
`archive_blocker`, with `#[serde(default)]` and `#[ts(optional)]`. Its enum has
only the cases a caller branches on. The refusing code sets both the type and
the sentence, and the sentence stays word for word. The workspace case never
crosses the contract, so it uses an engine-internal error type.

**Keep.** A receipt saved by an older build reads as "no type" and takes the
present fallback. Check whether refused receipts are ever saved, and record
the answer. Remote wire bytes stay the same unless the Remote contract already
allows the field. If `peer/stream.rs` needs a wire change, leave it to the
Remote plan and say so.

**Prove.** `pnpm contracts:check`, the contracts `wire_representation` test,
`queue_questions`, the remote queue in-crate tests, `queue-remove` and
`covered-queue`. Add one test that reads a receipt without the field.

### 9. Share what the adapters really share

**Now.** The adapters differ where providers differ, but also repeat
themselves. Comparing only blocks of six or more equal lines:

| Files, Antigravity and OpenCode | Lines | Equal |
| --- | --- | ---: |
| `src/lib.rs` | 778 and 933 | 405 |
| `src/turn.rs` | 1,208 and 1,019 | 305 |
| `src/command_catalog.rs` | 326 and 221 | 62 |
| `tests/agent_endpoint.rs` | 529 and 448 | 259 |
| `tests/process.rs` | 1,545 and 1,833 | 199 |

**Change.**

1. **Selected executable.** Claude, Antigravity and OpenCode have the same
   `Selection`, `resolve_executable`, missing-path message and probe failure.
   Put one type in `bytebite-code-runtime`, next to `ExecutableSearch`. The
   adapter supplies its names. Codex handles a missing explicit path
   differently. Leave it out unless the type expresses that plainly.
2. **ACP pieces.** Move the equal parts of permission, form, answer
   bookkeeping, open tool settlement and token counting to
   `bytebite-code-acp`. Keep two `Turn` types and two read loops. Draining,
   steering, child Sessions and compaction differ for real reasons. A shared
   loop with switches would be worse than two loops.
3. **One endpoint suite.** The four `agent_endpoint.rs` files share a harness
   and three promises: a cold resume gets a new credential, an echoed
   credential never reaches history, and a refused server entry costs the
   tools, not the Turn. Move these to a development-only crate and call them
   from each adapter with its launcher. It needs the engine, and the engine
   uses `bytebite-code-provider-test-support` in its own tests, so it cannot
   live there: engine unit tests would see two copies of the engine's types.
   Adapters may use it only as a development dependency.
   Provider-specific cases stay where they are.

**Keep.** Provider wording, timeouts, process ownership and every live test's
opt-in. The adapters stay independent of each other and, in production, of
the engine.

**Prove.** `agent_endpoint`, `process`, `usage_limits` and `engine_sessions`
for each changed adapter, the `bytebite-code-acp` tests and
`pnpm check:rust-boundaries`. Compare the list of executed test names before
and after. No promise may disappear. Never use live quota.

## Checks and limits

Follow [check selection](../testing.md#change-to-check-selection) and
[local builds](../testing.md#local-builds). Before each commit stage the
slice's files and run `pnpm check --quick`. Run a journey with
`node tests/native-rust/flow.mjs --bin target/release --case <name>`. Use
`--background` where the journey supports it.

- Announce focused windows first. Full native runs and full `pnpm check` need
  the owner's approval or confirmed absence.
- Run each named journey once per slice. Repeat only for a changed input, a
  failure or a concrete doubt.
- Compile the Windows and Linux branches of changed files where the host
  allows. Otherwise record them for the next
  [platform check](../workflows/platform-maintenance.md).
- Commit on the active candidate branch under the
  [Git rules](../working-agreement.md#git). Nothing here authorizes a push,
  tag, pull request, install or live provider run.

## Review stops

The owner reduced these on 31 December. Slice 1 is reviewed. Continue from one
slice to the next without waiting, and hand over only here:

| Stop | Covers | The reviewer checks first |
| --- | --- | --- |
| Slice 5, commit 2 | Slices 2 to 4 and the first conversation view | Submission gates, leaves that stay leaves, order after a batch, focus return, entity lifetime, the stream measurement |
| Slice 6, end | The rest of the native work | Send, late result, closed tab, draft failure, deleted paths |
| Slice 9, end | Engine commands, refusals and adapters | Permits, early returns, one transaction, follow-up order, wire compatibility, lost test promises |

Between stops, check your own work against the **Keep** list and the rejection
rules below, and commit each slice separately with its evidence so it can be
reviewed or reverted alone. In slice 7, compare the `Decision` shape after
family 1 with the traps listed there before moving the other families.

Stop early only if:

- the code contradicts the plan in a way that changes the design or behavior;
- a named journey or test fails and the cause is not understood;
- work, a draft, a Stop or a receipt could be lost or sent twice;
- the next step needs the owner's authority or a scope decision.

Passing the line limit is not a reason to stop. Record the count and the
cause, and continue. Slice 5 must still recover it.

Bring for each stop: the commit range, the structure output before and after,
net production lines, the journeys and tests run with results, what was
deleted, and every place where the code differed from this plan.

A slice is rejected if an old path still exists beside the new one, a child
reaches back into the window, a journey expectation changed, or a rule was
weakened to make a number fit.

## Outside this phase

- **Remote's own client.** `apps/native/src/peer/` repeats drafts, delivery,
  queue, history and requests. The owner put Remote in a separate plan and
  merging could change remote screens. Slice 5 should not make a shared
  conversation source harder: keep history rendering independent of where the
  history came from.
- **The old shell.** Removal follows step 7. `apps/remote` imports contracts
  from `apps/desktop/src/generated/`, so those move first.
- **Splitting the engine into more crates**, and removing the deliberate
  `LocalWorkspace` boundary.

## Next step

All nine slices are implemented and reviewed. The owner accepted the growth
that rule 4 did not allow, so [step 7](../plans/native-rust-desktop.md#7-prove-upgrades-and-obtain-acceptance)
can start. Before it, compile Windows and Linux and run the full check.

## Implementation review

- **State:** slices 1 to 3 passed. Slice 4 and slice 5, commits 1 and 2, passed
  after the corrections below.
- **Last review:** `805c6c52..0199d8eb`, 31 December. Four read-only reviewers
  compared old and new code. The main reviewer confirmed each finding.
- **Corrected:**
  - Opening a Session revealed the previous one in the sidebar. A folded group
    opened again and the opened Session stayed hidden. The copy in
    `WindowState` was written only while drawing. (`sidebar-fold`)
  - A transcript that a narrow Side chat had replaced drew its first frame as
    if still hidden. The next redraw repaired it, so no journey can catch it.
    Pane width is now settled before the copy.
  - A Session read for a fork was dropped while a Side chat covered its pane.
  - The closing gate had moved into `Dispatch` and refused saved preferences
    while the quit prompt was open. It is back in `Submissions`, on the paths
    that had it.
  - Opening a background task cleared the Find highlight.
  - Closing a tab during a large copy lost its "Copy cancelled" notice.
- **Stream measurement:** 14.5% CPU in one pair is not a regression from this
  phase. Pairs taken before it on the same day gave 14.6 to 16.4%. No gain is
  shown either, and the 5–7% target stays open. The animated new Session rose
  to 7.4% from 5.4–6.6% on battery, which fits the welcome composer above.
- **Lines:** the phase had added 2,761 production lines before these
  corrections. Entities make every access explicit: `read(cx)` went from 434 to
  1,165 lines. The review found about 250 lines that repeat something, listed
  in slice 5. The rest follows from the design, so the estimate of −1,500 to
  −3,000 for slices 1 to 6 was wrong. The limit in rule 4 stays until the owner
  changes it.
- **Not covered:** Windows and Linux were not built.

### Slice 5, commit 3

Done on 31 December in `d4d0cd8d..7f201398`.

- **Moved:** drafts, attachments, recall, comments, references, the composer
  and the new Session page. The window acts on typed events. It still sends,
  places focus, clears notices that span tabs and quotes into other
  conversations.
- **Single owners:** `WindowState` holds the navigation revision, the open
  checkout, a computer switch and the sidebar reveal. `Submissions` holds
  unconfirmed Stops. One `Cards` entity replaces the copy each conversation
  made on every paint.
- **Structure:** window code fell from 21,578 to 19,406 lines, its methods from
  523 to 472 and methods taking a `TabId` from 206 to 159. The Rust total fell
  by 15 lines.
- **New Session page:** with a moving scene, the composer drew 5 times in six
  idle seconds. It drew 48 times before.
- **Journeys:** 45 passed, including all eight for this commit.
  `quit-composing`, `recall-message`, `recall-text`, `attachments` and
  `composing-first-receipt` need a focused window. With `--background` the
  window counts as hidden and they time out.
- **Not covered:** no journey opens a saved comment or quotes a passage into
  another conversation. Those paths were compared by reading. Windows and Linux
  were not built.

### Slice 5, commits 4 to 6

Done on 31 December in `acd4f724..b017ac92`.

- **Review of commit 3:** one regression. "Could not save draft changes" stayed
  on screen after its tab was replaced, because an event is lost when its sender
  is removed in the same update. The notice now settles first.
  (`draft-write-replaced` fails before the fix and passes after it.)
- **Commit 4:** the queue belongs to `Conversation`, restart offers and
  recovery to `Submissions`.
- **False premise:** this plan split `Responses` by conversation. Typed answers
  must survive their tab, and one delegated request can show in two panes with
  one form. `Responses` is therefore one shared entity, keyed by Session.
- **Commit 5:** a conversation sends its draft, checks an unconfirmed delivery,
  waits for a fork and retries a failed Turn. `Submissions` owns Stop and its
  deadline, so the hold ends even when the tab has closed. The window still
  decides which tab keeps a first message.
- **Commit 6:** the 500-line `composer` function is six named parts.
- **Settled from the review list:** the repeated recovery button and notice,
  and the failed Turn that `paint_controls` cloned on every paint.
- **Journeys:** commit 4 passed 16 and commit 5 passed 33. `queue-remove`,
  `question-*` and `live-card*` also need a focused window, on the old build too.

### Slice 6

Done on 31 December in `ac67ecd3..029f3501`. Two implementers wrote the
popovers. The main agent wrote the rest and compared every moved condition.

- **Popovers:** the model picker, Session details and the start of the next
  Session (`Launch`: project, folder, defaults and automatic provider) are
  entities. The first two live while their popover is open.
- **Moved to `Conversation`:** history reads, paging, catch-up, fallback
  control, task jumps, permissions and the attachment viewer.
- **Kept in `render`, as one step:** `settle_frame` closes what the coming
  frame may not show. Window width, visibility, a drag and a dialog change
  without an event, so spreading these checks over events would recreate the
  stale copies that rule 5 forbids. The picker syncs while drawn for the same
  reason: a receipt and its summary can arrive separately before one frame.
- **`sync_surface`:** still one function, now five named parts. It starts and
  stops work that runs only while its view is shown.
- **`sync_selection`:** still derives 12 answers. It is the only writer, it
  runs on every window notify, and the fields are grouped under that rule.
- **`Desktop::new`:** each watcher is its own function.
- **Closing targets:** 64 fields, five of them driver-only (target 60);
  61 files (55); 14,073 lines (14,000); 386 methods (360); 106 methods taking
  a `TabId` (110). What remains places panels, Side chats and tabs beside each
  other. The next owner to extract would be the side panel, which still uses
  eight window fields.
- **Test gap found:** `cargo test --lib` skips the tests under `desktop/`,
  because they belong to the binary. Commit 4 had stopped them from compiling.
  Use `--lib --bin bytebite-code-native`.
- **New journey:** `launch-choices` checks that a chosen model and effort reach
  the provider. It passes before and after the move.
- **Not covered:** the project default row, the folder prompt, the provider
  rail and the branch button in details have no journey.

### Reviews of slices 5 to 9

Three independent reviewers compared old and new code on 31 December.

- **Slice 5, commits 4 to 6:** no lost or repeated message, draft or Stop. A
  Stop sent by neither a key nor the mouse no longer cleared "Esc again to
  stop". Corrected in `b77f8551`.
- **Slice 6:** a model picker kept a closed tab's conversation alive until the
  next popover. Corrected in `b77f8551`.
- **Slices 7 and 8:** no difference found.
- **Slice 9:** the main agent compared each shared part with its copies.

### Slices 7 and 8

Done on 31 December in `3e3a4509..0c434e6e`.

- **Structure:** `dispatch_locked` fell from 1,838 to 297 lines. It holds the
  sequence. `Engine::decide` routes 64 commands to the file that owns them and
  `after_commit` runs the follow-ups in one fixed order.
- **Differs from the plan:** the next selection is part of `AfterCommit`, which
  keeps its place in the order. Idle compaction moved with the last family,
  because it ends in the same start.
- **Refusals:** `CommandReceipt.refusal` has 11 cases. Ordinary refusals are
  saved, so an older build's receipt has no type. Repeating a Remote queue
  action refused before the update now shows the general refusal. Remote wire
  bytes are unchanged.
- **Still compared as text:** "Session unavailable" in `peer/stream.rs` needs a
  Remote contract change. `agent_messages.rs` looks for "worktree" and
  `limit_recovery.rs` compares two sentences.
- **`ingest_turn_event`:** the same form fits. It is still 930 lines, returns
  early in 54 places and matches the event again before, during and after its
  decision. It runs for every streamed event, so do it apart from tuning and
  measure streaming before and after.

### Slice 9

Done on 31 December in `c8df67b9..ef90fed0`.

- **Shared:** `SelectedExecutable` for Claude, Antigravity and OpenCode. Open
  requests, token counts, the Stop wait and task lists in `bytebite-code-acp`.
  One development-only endpoint suite for all four adapters.
- **Kept apart:** Codex executable selection, both ACP `Turn` types and read
  loops, steering, and what each provider calls a finished step.
- **Tests:** the list of 700 test names is the same before and after.

### The whole phase

Measured from `d706b08e` to `0c434e6e`.

| | Start | End |
| --- | ---: | ---: |
| Lines in `impl Desktop` | about 30,400 | 14,084 |
| Methods on `Desktop` | 690 | 387 |
| Lines in `dispatch_locked` | 1,838 | 297 |

- **Rule 4 was not met.** Production Rust grew by about 2,555 lines: the native
  app by 2,541 and its client by 229, while the engine fell by 243 and the
  adapters by 13. Test code fell by 13. Slices 1 to 5 caused the growth, as the
  first review explains. The owner accepted it on 31 December.
- **App evidence:** on `0c434e6e`, 442 native unit tests and 59 journeys
  passed. `stream-reply`, `long-reply` and `tail-reply` copy text, and like the
  focused journeys above they time out with `--background` on old and new builds.
- **Suites on the merged tree:** client, contracts, queue, the in-crate engine
  tests (502), nine engine targets, `engine_sessions` for Claude, OpenCode and
  Antigravity, and `agent_endpoint` for Codex and Claude. The other targets
  passed on the identical engine and adapter sources before the merge. No
  native, client, engine or adapter test name was removed in the phase.
- **Full check:** not run. Its Clippy step failed on findings older than this
  phase. They were cleared right after it, and that step now passes on macOS.
- **Not covered:** Windows and Linux were not built.
