# Paged history

Status: agreed

The owner accepted the history foundation on
2026-11-15 ([GEN-11](https://linear.app/gencberke/issue/GEN-11)). The
[completion record](../journeys.md#a4-foundation-completion) pins all 15
native PH1–PH9 cases, engine/controller checks and resource measurements.
That acceptance covers the delivered behavior and scoped appearance.
See [remaining verification](#remaining-verification) for its limits.

The owner clarified the intended UI after rejecting the first visual drafts
(D-38). Open with the latest 2–3 Turns, then load an older Turn when scrolling
to the top, with a small top-edge loading indicator and a stable reading position. The
implementation default is three initial Turns and one older Turn per request.

Sources include inventory O18 and S1–S4, D-24–D-27, D-30, D-32–D-34, and the
[Session lifecycle](session-lifecycle.md), [Session continuation](session-continuation.md)
and [Projects and Sessions](projects-and-sessions.md) specs. The paths and
differences for upstream T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
are recorded in the [paging research](../reference/t3code-history-paging-findings.md).

## Purpose

Open and browse saved history without loading every Session, every Turn of the
selected Session or every command receipt. Bound historical reads and resident
history even when one Session, one Turn or one Item is very large. Preserve live
work, approvals, durable continuation and the user's reading position.

This is one paging package, with engine and UI responsibilities delivered together
by one session or several (D-36). Summary-only
startup and indexed receipt lookup are included prerequisites, not a separate
full-detail lazy-loading release. Disk retention, automatic deletion, history
search, provider context compaction, new providers and conversation controls are
excluded. Paging ByteBite Code history never changes what the provider receives on resume.

The [paged-history contract](paged-history-contract.md) defines the wire and
ownership boundaries. The [historical paging brief](../archive/paged-history-brief.md)
records the original implementation plan.

## Turn navigation

The [Turn navigator](../design/surfaces.md#conversation-and-requests) shows up
to nine consecutive Turns around the reading position. Every Turn has a mark,
including provider-started work. Use the latest Turn's zero-based position to
size the range. Preview only the requested Turn when it is outside the loaded
window. A preview must leave the timeline and reading position untouched.
While scrolling, keep the reading anchor and history window current. Update the
highlight after a short pause, using the Turn at the upper quarter of the
viewport or the latest Turn when following. An explicit selection takes effect
as soon as its destination opens.

Selecting a mark reads around its Turn ID if necessary, stops following and
brings the opening message into view. A newer selection supersedes a pending
jump. The reader's own scroll (wheel, keys or scrollbar) ends a pending jump
at once; a page arriving after it installs nothing. A failed lookup leaves the
current page in place and can be retried.
Jump to latest resumes following. No navigation action sends provider input.

## Entities

| Entity | Responsibility |
| --- | --- |
| Session summary | Existing sidebar and organization state. Kept without historical bodies. |
| Session control state | Authoritative latest Turn, continuation/cleanup state and actionable Requests, independent of the visible history. |
| History page | An ordered, bounded read of Turn overviews, Items within a Turn, or historical Requests within a Turn. States explicitly whether more exists in each direction. |
| Turn overview | Turn identity, position and outcome, authoritative user-message/final-reply references, counts and unfinished-content status. It does not contain all of the Turn's work. |
| History cursor | Engine-issued opaque position bound to the store run, Session and collection. Never a loaded-array index or provider reference. |
| History text | A versioned text field read in bounded UTF-8 chunks. It includes message text, command output, a diff and other potentially large historical text. |
| Reading anchor | The visible entity/content position and its visual offset, held by the UI to preserve the user's place. It is not a stored read receipt. |

## States and transitions

| State | Trigger | Result and side effects |
| --- | --- | --- |
| Store opens | Launch | Load Projects, Session summaries, latest/control metadata and indexed recovery candidates. Recover interrupted work and reap owned runtimes under existing rules. Do not deserialize unrelated completed history or preload receipts. Launch still shows the new-session draft. |
| No Session selected | Select a Session | Existing selection/unread command runs once. Read its control state and latest Turn-overview page; load only the visible messages/content. No provider/version probe. |
| Recent history visible | Reach its older edge | Read the preceding page and prepend it in stable order. Preserve the reading anchor; do not scroll to the bottom. |
| Earlier history visible | Move toward newer history | Read any evicted newer pages. Newly arrived work does not drag the viewport away from the anchor. Returning to the live end shows current state. |
| Turn shown | Expand its work or inspect its receipts | Page that Turn's Items/Requests independently. A Turn may contain more than one page. Its final reply, outcome and counts never depend on how many work Items are loaded. |
| Large stored content | Read visible content | Internal bounded reads must preserve the normal message/work/diff presentation. No user-facing body-part navigator or changed copy behavior is agreed by this package. |
| History pages resident | Move outside their retained window | Release offscreen pages and body chunks, retaining only bounded UI anchor/height information. Returning reads them again; no data is deleted. |
| Turn active, any history window | New output, Request or settlement | Controls remain current and approvals remain reachable. Follow the live end only while the user is already following it; otherwise preserve their place. |
| Reader left the end | The whole conversation comes to fit the view without their moving (the dock's Request card closes, the window grows) | Their view is at the latest edge again and follows it, so new work, including a Turn the engine starts (a Request notice or a delegated task's result), is shown, as in T3 Code. A reader whose older-Turn read is pending stays where they are (GEN-69). |
| Any history window | The user sends or steers a message | Return to the live end, reading the latest page when it is not loaded, and follow it, so the user's own message and its Turn are visible wherever the reader was (T3 Code, D-50; GEN-181). Only the user's own send or steer moves the view: a queued message starts no Turn yet and, as in T3 Code, keeps the reader's place, like other new work. |
| Read pending | Switch Session, select draft or delete Session | Invalidate the old view generation and discard late results. Release its historical cache. Within the same window, return to the saved reading position of the [Session tab](projects-and-sessions.md#multi-session-navigation) when available. Otherwise open its latest page. Reading positions do not survive relaunch. |
| Stream gap or renderer reconnect | Resync | Stop merging into the stale projection. Refresh control state and a bounded window around the current anchor; invalidate old body reads and replay only valid later events. If the anchor was removed, show the latest available window with an explanation. |
| Application restarts | Launch | Read no completed bodies merely to discover recovery candidates. Old cursors expire. Preserve saved content, references and receipt idempotency; unfinished content stays unsaved. |

## Confirmed conversation interaction

1. Opening a long Session shows its latest 2–3 Turns; start with three.
   Keep another Session's controls and history out of the new selection.
   Give the first saved bodies up to 100 ms to appear together. Show a slow
   read, surface errors immediately and leave live work and controls accessible.
2. Scrolling to the top of the loaded conversation requests the preceding Turn.
   A moving reader can start one adjacent read within 40% of a viewport
   (at most 240 CSS px) of either edge. Passive layout keeps the top-edge rule.
   A short loading message with a still clock appears at that top edge only.
   For more than three Turns the scrollbar represents the ordered conversation.
   Its size stays independent of page residency. Dragging previews a position
   and releasing seeks through the Turn navigator, with one destination per drag.
   The position is approximate because unmounted Turns have no measured height.
3. The older Turn is prepended in ordinary conversation order. Preserve the
   current visible message and its viewport offset; do not reset the conversation
   or jump to the bottom. If a page arrives during a scroll, preserve the
   reader's movement as well as the offset. Moving back down resumes live
   following at the actual end. Continuing upward repeats the same interaction.
   When scrolling up brings a nested page boundary or gap into view within a
   Turn, keep the first visible entry immediately below that insertion at its
   viewport offset, including while the loading row appears or disappears.
   Track further upward movement while the read is pending. Moving away,
   jumping to latest or navigating to a task releases that position. Other
   layout changes continue to use the top visible row. If a message grows
   during the read, use the entry's new position when the page arrives,
   provided the entry remains in view (GEN-107).
4. Coalesce repeated edge triggers while a request is pending. On failure, keep
   the visible conversation and show a small retry at the same edge. At the real
   beginning, stop requesting and remove the loading indicator.
5. Jump to latest and the user's own send read the latest page when it is not
   loaded, then follow the end. The view does not move while that read is
   pending; only a read that installed the latest Turns moves it to the end.
   The reader keeps control meanwhile: a scroll or wheel of theirs ends the
   jump, and the finished read then leaves their position and the Turns they
   returned to in place. A failed read moves nothing and shows Retry at the
   newer edge (GEN-285).

The [replacement draft](../design/paging-states.md) shows this single flow.
The rejected eight-state preview does not authorize manual Previous/Next controls
inside messages/diffs, a copy workflow/limit, or new approval/resync UI. Existing
controls retain their behavior. The [wire contract](paged-history-contract.md)
describes bounded reads and resident history.

The main history page contains Turn overviews rather than whole Turns. This
preserves the existing user-message / folded work / outcome / answer structure,
while nested Item and Request pages prevent one enormous Turn from bypassing
the bound. Historical Requests without an Item reference remain associated with
their Turn; they are not dropped or attached to a guessed Item. Notice counts
and incomplete work/receipt ranges must be visible when their contents are not
loaded. Exact visuals and wording belong to the UI responsibility's fixtures and D-32 review.

## Commands and events

- Existing commands and durable command receipts keep their meanings. Selecting
  still controls unread state; fetching a page, a body or a control snapshot is
  a read and creates no receipt, unread transition or provider activity.
- Read current Session control state independently of historical pages.
- Read latest, older, newer or anchor-centered Turn-overview pages.
- Read bounded Item, Request and changed-file descriptor pages within their
  explicit parent. Read large text in bounded ranges within the ordinary
  content presentation.
- Live list/control updates continue regardless of history coverage. Historical
  entity updates carry bounded metadata and content revisions; a large completed
  body is not embedded in an event. Loaded current text may still receive
  fragments under the contract's revision/offset rules.
- A missing Session, invalid/expired cursor, stale content revision and storage
  failure are explicit outcomes. None means an empty page or end of history.

## Invariants

1. Normal startup cost is independent of unopened completed bodies and the full
   receipt table. All Session summaries still reside in memory; this package
   does not claim constant cost as the number of summaries grows.
2. Historical page and text reads obey both row and encoded-byte limits before
   materializing large payloads. A single large Turn, message, output, file list
   or diff cannot force a full-detail read. No unbounded compatibility fallback.
3. The UI's historical cache has a measured byte/entry bound. Scrolling through
   all history and visiting many Sessions does not accumulate every visited page.
   Visible content and its anchor do not disappear during eviction.
4. App IDs and existing Turn/Item positions are preserved. New positions do not
   depend on resident vector lengths. Paging uses indexed exclusive bounds;
   inserts at the live end neither move nor duplicate earlier entries.
5. A read's sequence describes exactly its covered records and live overlay.
   Installing one page never advances the sequence fence of another page or
   discards its intervening updates. A delayed read cannot overwrite newer data.
6. Fragments are applied only to a matching loaded body revision/range. Events
   outside coverage advance stream continuity without creating fabricated Items,
   incomplete strings or unbounded buffers. A later read returns current data.
7. Latest Turn, model, Send/Stop availability and actionable Requests derive from
   control state, not the last visible historical Turn. Paging never creates an
   actionable Request from an old receipt or changes response-permit ownership.
8. Follow-up, Stop, answer, rename, pin, mark and deletion do not hydrate an entire
   Session. Receipt lookup remains exact across eviction/restart, including the
   second lookup after version preflight; read failure is never a receipt miss.
9. Existing atomic writes, storage ownership, provider version checks, recovery,
   provider isolation and completed-content-only durability remain unchanged.
   No unfinished body is written indirectly into chunks, caches or a durable log.
   Shutdown recovery builds unfinished Item metadata without copying its live body.
10. Historical deletion invalidates pages, cursors and pending reads; a late
    response cannot resurrect a Session. Its deletion receipt remains usable.
11. Provider-owned active-work memory is measured separately. This package bounds
    loaded saved history; it does not promise constant memory for arbitrarily
    long unfinished output or change the adapter's live-content policy.
## Store and migration requirements

Keep a single engine-owned SQLite writer and the current failure/ownership
policy. Add indexed status/completion, latest-Turn and next-position metadata
where needed. Separate bounded headers from large content; splitting only after
deserializing the old complete Item does not satisfy the read bound. Preserve
the existing indexes suitable for keyset reads and add parent/order indexes for
Requests, content parts and receipt ownership. Request order is assigned once;
the migration preserves the current per-Session `rowid` order within each Turn.

Migration is atomic and preserves all identities, positions, completed content,
Request status/uncertainty, command results, provider references, sequence and
owned-runtime tokens. A forced failure leaves the previous store intact; a newer
schema is refused untouched. A one-time scan of old schema payloads to split and
index them is permitted and reported separately from normal startup. Stream rows
through migration rather than building another full-store in-memory projection;
the original v1 monolithic projection is an explicit legacy exception.

Recovery queries only active Turns, pending Requests and unfinished Items that
need normalization, plus owned runtimes. Filtering every payload in application
code or scanning every JSON body in SQL is not an indexed recovery strategy.
Completed Items earlier in an interrupted Turn remain readable in later pages.

## Failure modes

- **Cold corruption:** per the owner's explicit answer, an unopened historical
  record may be found corrupt only on first access. Report the storage error;
  keep the file intact, withhold the failed read and block new work/answers under
  the current storage-failure policy. Do not silently skip, repair, truncate or
  replace the record. Previously validated data may remain visible; current
  runtime cleanup follows the existing best-effort policy.
- **Invalid cursor or expired run:** no store mutation. Refresh the appropriate
  window using its anchor or latest position. Never silently interpret an invalid
  cursor as the first page.
- **Transient read/transport failure:** keep the valid visible window and anchor,
  expose a retryable read state, and retry the same scope. SQLite busy/locked
  reads return `readUnavailable` without latching global storage failure. Initial-window and
  nested-anchor resync failures expose Retry without leaving the Session. Keep
  the validated display until the replacement Turn and nested anchor pages are
  ready; a failed replacement must not retire them.
  A database corruption
  or persistent store error follows the storage policy, not endless retries.
- **Body changed during a read:** discard the stale result, refresh its descriptor
  and request the needed range. Never concatenate chunks from different revisions.
- **Buffer overflow while reading/resyncing:** invalidate that read generation and
  resync from a bounded snapshot. Never silently drop an event inside a claimed
  contiguous projection or retain an unbounded catch-up queue.

## Acceptance

New PH cases extend the current native runner. Ordinary flows use actual UI,
Tauri, engine, SQLite and external scripted peers; prepared large stores are
fixture setup only. The original check matrix is in the [historical paging brief](../archive/paged-history-brief.md).

| Id | Required evidence |
| --- | --- |
| PH1 | Native launch with many completed Sessions: summaries and recovery are correct, unopened body and receipt rows are not decoded. Automatic provider checks at startup retain their own traffic; selecting or reading history causes no additional provider/version traffic. Selecting a long Session reads only the latest bounded window. |
| PH2 | Native older/newer paging: all IDs/order/content reachable exactly once; overlap deduplicates by ID; prepending and eviction preserve the visible anchor during live output. Repeated traversals do not accumulate history. |
| PH3 | Native huge Turn and huge Item: internal reads remain bounded and retained content remains reachable within the ordinary presentation. Include multi-byte UTF-8 and the existing output-drop marker. Manual body navigation is outside the scope of this check. |
| PH4 | Native live update plus forced delayed page/body reads: newer data wins, unknown unloaded fragments do not throw, no gap/duplicate after reads. Headless scheduling forces exact snapshot/delta/trim/settlement races. |
| PH5 | Native selection, resync and removal races: stale responses cannot replace another Session or resurrect a deleted one; resync restores the anchor and pending approval accurately. Exercise actual `resyncRequired`, not fabricated entity state. |
| PH6 | Native controls while viewing old pages: Send resumes the original conversation once, Stop targets the current Turn, and a pending approval answers once with its full subject; historical receipts never become answerable. |
| PH7 | Native restart with cold history and several active/recent Sessions: recovery/uncertainty and owned-runtime cleanup match H/N/T, no full history hydration. Headless duplicate commands and deletion receipts still work after eviction/restart. |
| PH8 | Genuine current-schema migration and forced rollback: exact identities/content/receipts/references preserved, legacy unsupported Sessions stay read-only. A corrupt cold body is not treated as empty; first access follows the agreed storage-error policy. |
| PH9 | Real-store/read-path measurement: fixed-size pages against small and large stores, bounded rows/decoded bytes, indexed seeks, cache release, and zero SQL writes for reads. Record startup, RSS, cold/warm page latency, lock wait and live-stream delay separately; no guessed latency claim. |

The history foundation's first [ordinary-message anchor check](../journeys.md#a4-older-message-reading-position)
verifies prepend and delayed body hydration, including reader movement while
loading, on the assembled native app. This historical slice was partial PH2
evidence; the [history foundation completion record](../journeys.md#a4-foundation-completion)
adds nested resync, repeated eviction/traversal, live revisions and resource
measurement on one assembled build. No acceptance requirement above is weakened.

The next owner-assigned [large-content slice](../journeys.md#a4-large-messages-and-command-output)
verifies multi-chunk ordinary user/assistant messages, Markdown/code and command
output, exact full source copy and restart. Command output gains a quiet Copy
output control for its complete retained value, including the existing dropped-
byte notice. The Codex adapter's retained-tail policy remains 8 MiB; this does not
promise recovery of bytes already dropped under that policy or arbitrary-size
Markdown rendering. The history foundation completion record adds multi-body pressure, Retry,
full retained clipboard content and PH3/PH4/resource evidence. The resource
measurements report serialized cache accounting and process RSS separately.
Large command output keeps one scrollable text well and its full literal source.
At widths that fit a segment's words, WebKit can defer laying out that segment's
offscreen lines. Other segments use ordinary wrapping and horizontal scrolling.
Folded Work file cards keep their patch source and line counts. The open body
owns the line rows, and Copy can reconstruct the complete patch text from the
accepted source. The plain-text renderer prepares only its virtualized window.

## Differences from the reference

T3 Code supplies useful paging/control-state separation, but its byte target can
admit an oversized row. This package defers/chunks large content instead. It does
not add T3's HTTP transport, event log/replay, client-version negotiation, fork
ancestry, separate command-output service or full-snapshot fallback. Use the
existing local connection and engine ownership boundaries.

## Remaining verification

The [GEN-11 acceptance](https://linear.app/gencberke/issue/GEN-11) covers the
Retry row above the composer and preservation of the open output through
failure and recovery. It leaves fixture identity for the initial and resync
states, including narrow, focus and hover captures, physical input, actual
screen-reader speech and motion timing outside its verification. The
[shared fixture baseline](../design/ui-implementation-checkpoint.md) has its
own approval record. D-38 withdrew the prior draft's body-navigation,
clipboard and semantic-render-index expansion.
The current history foundation source keeps ordinary presentation, materialized
content leases and bounded replacement construction. The
[independent implementation review](https://linear.app/gencberke/issue/GEN-13)
records the reviewed revision and its separate findings. The 5 MiB release
open/close workload tracks WebKit process memory separately under
[GEN-35](https://linear.app/gencberke/issue/GEN-35).
