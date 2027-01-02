# Paged history: engine–UI contract

Status: agreed

## Purpose

Define the engine and desktop read boundary for [paged history](paged-history.md), including the consistency of events received during a read.

The generated Rust wire, host and shared consumer belong to the history foundation accepted on 2026-11-15
([GEN-11](https://linear.app/gencberke/issue/GEN-11)). The
[completion record](../journeys.md#a4-foundation-completion) pins the PH1–PH9
native/read-path evidence and measured limits. The
[paged history spec](paged-history.md#remaining-verification) records the
acceptance scope and fixture and physical verification limits.

## Ownership and compatibility

The engine owns Rust contracts, their generated TypeScript and the Tauri read
bridge. The UI responsibility owns their mapping into view types, the client history store,
rendering and interaction. No handwritten production TypeScript contract types,
UI-owned database reads, fake IPC implementation or provider-specific paging.
These responsibilities may share one session or be split across models (D-36);
the technical boundary and common contract revision remain the same.

App and engine ship together. Replace the production full-detail `read_session`
path when the new screen is connected; do not keep a hidden full-history fallback
or call it from paging code. Engine/fixture work can land before UI wiring in an
isolated branch, but the schema/read-path cutover is delivered with both tracks
integrated. Test-only full-store inspection remains diagnostics, never the UI's
data source. Existing state-changing commands and their receipt shapes stay intact.

## Common vocabulary

All payload fields use camelCase. The shapes below are language-neutral contract
definitions; implementation generates their TypeScript from Rust.

| Name | Shape and meaning |
| --- | --- |
| `epoch` | Opaque engine-run identity, also returned by `connect`. Different epochs never share read results, cursors or sequence fences. |
| `sequence` | Existing exactly representable unsigned 32-bit global event sequence. A read fence, not a history position or a new durable event log. |
| `HistoryCursor` | Opaque string, at most 4 KiB. Encodes a version, epoch, Session, collection/parent and exclusive stable ordering boundary. Validated by the engine; not parsed or manufactured by the UI. |
| `HistoryWindow` | One of `first`, `latest`, `before {cursor}`, `after {cursor}`, `around {anchorId}`, or `atTurn {position}` for Session history only. No numeric page number, OFFSET or client-selected unbounded limit. |
| `HistoryPage<T>` | `{epoch, sequence, sessionId, parentId, collectionRevision, entries, beforeCursor, afterCursor, hasOlder, hasNewer}`. `parentId` is null for Turn pages and identifies the Turn/Item for nested pages. `collectionRevision` is null for append-ordered Turn/Item/Request collections and identifies a file-list revision. Entries are ascending in canonical order. |
| Page edges | Both boundary cursors are present for a nonempty page, including a current end page. `hasOlder`/`hasNewer` describe existence at `sequence`; a later live insertion can change it. An empty valid collection has null cursors and both flags false. |
| `HistoryTextValue` | `{preview, complete, byteLength, textRef}`. `preview` is a raw UTF-8 prefix, not formatted UI copy. If complete, it is the entire value and no fetch is needed. `textRef` is always present, including empty/inline values, so later fragments have an identity and base revision. Empty is distinct from incomplete. |
| `HistoryTextRef` | `{id, revision}`: an opaque source/field identity and opaque content revision bound to the epoch and Session. Never an arbitrary filesystem path, SQL selector or provider conversation reference. |
| Byte sizes/offsets | Exact nonnegative decimal strings; UI must not coerce them to imprecise JavaScript numbers. Row positions/counts and sequence retain their existing checked integer representation. |

History cursors navigate immutable entity ordering; they do not pin an old
database snapshot or imply historical MVCC. Each page is current at its own
sequence. Body revisions prevent mixing versions of a mutable value. Refuse a
wrong Session, parent, collection, malformed or expired cursor; do not restart
from the beginning on the caller's behalf.

## Read operations

These are read-only Tauri operations run on blocking host workers. Their engine
methods contain no Tauri/UI types. Success is wrapped with epoch/sequence as
specified; failure uses the typed errors below. They accept no command id and
write no command receipt or selection/read marker.

| Operation | Input | Success |
| --- | --- | --- |
| `read_session_control` | `sessionId` | `SessionControl` |
| `read_session_history` | `sessionId`, `window` | `HistoryPage<TurnOverview>` |
| `read_turn_items` | `sessionId`, `turnId`, `collection` (`all`, `notices`, `plans` or `launches`), `window` | `HistoryPage<HistoryItem>` |
| `read_turn_requests` | `sessionId`, `turnId`, `window` | `HistoryPage<HistoryRequest>` |
| `read_request_questions` | `sessionId`, `requestId`, `window` | `HistoryPage<HistoryQuestionAnswer>` |
| `read_question_selections` | `sessionId`, `requestId`, `questionId`, `window` | `HistoryPage<HistoryQuestionSelection>` |
| `read_item_changes` | `sessionId`, `itemId`, `window` | `HistoryPage<HistoryFileChange>` |
| `read_history_text` | `sessionId`, `textRef`, `window` | `HistoryTextChunk` |

The navigator's `atTurn` reads at most one Turn overview at an exact immutable
position in the selected Session. An absent position returns an empty page.
This lookup neither advances the reader's cursors nor loads message bodies.

The selected Session initially uses `latest`. Expanding settled work starts at
`first`; live work can follow `latest`. Requests, notices and changed-file lists
start at `first` and load forward. The `notices` collection supplies the existing
outside-the-fold notice surface without fetching every work Item; it shares Item
identities with `all`, and cursors bind the collection. Item, Request and file
pages use `around` with an entity/part ID. Text windows
are `head`, `tail`, `before {cursor}`, `after {cursor}`, or
`around {byteOffset}`; text cursors bind the exact text revision. No "read all"
variant is exposed. Empty valid content returns an explicit empty complete chunk.

### Session control state

`SessionControl` contains `epoch`, `sequence`, `sessionId`, the current
`SessionSummary`, `latestTurn` as a `TurnOverview` or null, `runtimePresent`, and
the current pending `ApprovalRequest` records. `runtimePresent` signals a runtime
with active work or cleanup in progress. A ready, idle attachment leaves it false. Existing global
setup, storage and runtime-recovery state remains in `Snapshot`. The wire
shape permits a null latest Turn. The desktop's real store requires and
validates a latest Turn, and reports missing or inconsistent history as an
error.

`SessionSummary.pendingQuestions` is the authoritative pending-question subset
of `pendingRequests`. The global sidebar uses that count without background
control or full-history reads. Counts change with the Request transition and
clear on expiry/recovery; historical question receipts are not pending actions.

Use this state with existing readiness rules for model, Send, Stop and approvals.
The last Turn in a scrolled page is never the source of those controls. Pending
Requests carry their real complete action/subject/options and submission state;
the user must not approve a clipped or guessed operation. Response permits stay
engine-owned. A Request that settles leaves the actionable set and remains a
historical receipt. Loading its history cannot restore its permit.

This control set is proportional to current actionable work, not old history.
Its size is measured separately from page budgets; there is no blanket constant
memory claim for arbitrary active-work/control payloads.
Live fragments leave the existing Session summary in place when its values stay
the same. An append beyond the sidebar's 512-byte preview prefix cannot change
that preview. Request previews still take priority while a Request is pending.
A preview that does move is published alone, without the summary around it.
Progress in only the text, output or diffs of an unfinished Item is live state:
the saved row leaves those out until the Item ends, so nothing is committed.
It moves the Session's last activity in memory, at most once every five seconds.

### Turn overviews

`TurnOverview` contains:

- Existing Turn identity, Session, immutable position, status and timestamps.
- Model provider/id/effort and runtime-mode values, plus error when present, as
  `HistoryTextValue` fields. They are raw stored values; UI label formatting stays
  in the mapping. The actual continuation uses engine metadata, never previews.
- `resolvedModel`: the provider-reported resolved model id, or null.
- `workModes`: the runtime and interaction modes the Turn started with, when
  stored. A Turn in Plan never opens steering, so the queue offers it no Steer.
- `userMessage`: its `HistoryItem` header; `finalAssistantMessage`: its header or
  null. The final reply is the last completed assistant Item of a terminal Turn under the
  current rule; while working it is null. These are bounded headers, not bodies.
- `itemCount`, `requestCount`, `noticeCount`, `planCount`, `hasUnfinishedContent`, and
  `hasUnfinishedMessageContent` (unfinished assistant, reasoning or Plan Items). These are
  authoritative across the entire Turn and updated transactionally when needed.
- `launchCount`: how many subagents the Turn itself launched, absent for none. A client
  reads `launches` only when it is present, so an older host is never asked for it.

Counts and message references must be available without reading all Item bodies.
They prevent a partial work page from choosing the wrong final reply, hiding an
unsaved-content warning or claiming there are no old receipts/notices. A page of
Turn overviews is not evidence that any of its work collections is fully loaded.

### Historical Items, Requests and file changes

`HistoryItem` contains the existing app ids, Session/Turn ids, immutable position,
kind, completion, timestamp and `text: HistoryTextValue`; optional work contains
`title: HistoryTextValue`, status, `output: HistoryTextValue`, the existing
`outputDroppedBytes`/saturation meaning, and `changeCount`. After [opt-in output cleanup](history-disk-space.md#delete-old-output),
the optional `outputDeletedAtMs` marks a deliberately empty output with the same
text id and a new revision. An `itemChanged` event replaces the old projection.
Hide the dropped-byte notice and output actions in this state. A successful
ByteBite delegation may add `delegatedTaskId` to that work header. This
optional id is derived before paging the result and links the call to a
resident child in the same work. A work header contains no inline file-change
array. Provider references remain engine metadata, not UI ordering
keys. Large command titles/text must also use the text-value representation.
When the action supplies the folded line, opening the run need not fetch
the literal command. Opening the individual call reads its retained input.

`HistoryRequest` contains id, Turn id, optional Item id, immutable Request
position, status, `hasSelectedOption`, response-submitted/uncertain flags, and
title/subject/selected-option label as `HistoryTextValue`. It does not embed the
original option array or create a new historical inspection surface. Historical
options are never actionable. The engine preserves the complete original Request;
the bounded historical projection is not a rewritten durable record.

For question receipts, `HistoryRequest` also carries `isQuestion`,
`questionCount` and `hasAnswers`.
The latter means the original answer array contains at least one entry; an
expired or cancelled question without answers must not acquire invented skipped
answers. `HistoryQuestionAnswer` has an opaque part id/position, optional header,
prompt and optional free text as `HistoryTextValue`, plus `skipped` and
`selectionCount`. Selected labels are separately paged `HistoryQuestionSelection`
entries with an opaque part id/position and `label: HistoryTextValue`. Both nested
collections obey descriptor page limits and bind cursors to their exact parent.
This preserves the existing receipt's answer lines without putting an arbitrary
question/options/answer array inside one history row. Full pending questions stay
in control state; original durable Requests and their exact answers are retained.

`HistoryFileChange` contains an Item-owned part id/position stable within its
file-list revision, path and change
kind as `HistoryTextValue`, and a diff text reference/value. Path identity is not
guessed from a truncated preview. Counts or detailed diff parsing are derived
only from content that is actually loaded; unloaded content is never "no changes".
File descriptors use their original array order, preserved by migration. A
replacement/reorder of the provider's file list changes its collection revision;
old file-page cursors/part references return `staleContent` and the UI reloads
that list. Never join a new file list onto old index-based entries. An unfinished
Item's diffs are not saved, so its revision also follows its live changes: a
diff-only replacement at unchanged paths, kinds and count changes it, and a live
update that leaves the changes as they were keeps it (GEN-97).

Current receipt placement stays within its Turn, after work/notices as the
existing composites prescribe. Missing `itemId` is valid. Request order preserves
the current stored order and does not pretend to be an Item's timeline position.

### Text chunks and bounds

`HistoryTextChunk` contains `{epoch, sequence, sessionId, textRef, startByte,
endByte, totalBytes, text, beforeCursor, afterCursor, hasEarlier, hasLater}`.
Offsets are relative to the retained text at that revision. Every boundary is
a Unicode scalar boundary; concatenating contiguous chunks of the same revision
reconstructs the exact retained text. A requested offset inside a multi-byte
scalar is aligned by the engine and the actual returned bounds are explicit.
An out-of-range offset is an error, not an empty value. Empty text permits zero.
An inline preview is already the prefix range of that same revision; a head
chunk replaces/merges overlapping bytes and is never concatenated after the
preview as duplicate text.

An unfinished assistant message or open live command output can opt into
`livePrefix {byteOffset}`. The engine authenticates the requested byte length against that field's append
lineage and reads that exact revision's bounded prefix even if newer fragments
have arrived. A replacement, trim or retired live body invalidates the old
revision. While pages are pending, disjoint new tail ranges count against
the shared history budget. If the tail cannot fit, retire the incomplete
read and reload that body at its new revision, with a local Retry if needed.
Copy waits for a complete current body. Other
text reads retain exact revision and cursor matching.

Initial engineering budgets, enforced by the engine and verified by encoding
tests (not user settings):

| Read/projection | Maximum |
| --- | --- |
| Turn page | Latest/around: at most 3 overviews; before/after: at most 1 overview; 256 KiB UTF-8 encoded response |
| Item, Request, file, question-answer or selected-label descriptor page | 100 entries, 256 KiB UTF-8 encoded response |
| Text preview | 512 UTF-8 bytes per value |
| Text chunk | 64 KiB source UTF-8 bytes; encoded response at most 512 KiB including JSON escaping |
| Single content fragment on the UI wire | 64 KiB source UTF-8 bytes; larger incoming provider fragments are split in order |

Count all envelope/context/preview bytes in a page, not just the main entries.
Saved descriptor reads count compact JSON for each entry and the envelope
without allocating a serialized page for admission.
Stop before either page budget is exceeded; a nonempty valid collection must
make progress. Required headers are themselves bounded: unbounded source text
is represented by a preview/reference, never admitted as one oversized entry.
The engine must select headers/content ranges before decoding complete bodies.
Do not read a giant JSON Item and clip it only when returning the response.
Saved reads borrow SQLite text rows while assembling a bounded chunk. A range
that covers the whole assembled buffer returns that buffer directly. Writing
the parts of one saved body reuses its INSERT statement.

The UI starts with a 16 MiB encoded-content cache budget and 1,000 historical
entry limit, whichever is reached first. Evict complete offscreen ranges and
content chunks, not the anchor or visible rows; render a bounded viewport with
overscan. In the native app, the tabs out of view share one such budget and give
up Turns above the reader's place, or above the last screen of a tab that follows
its end. They also keep at most 256 KiB of message text parsed together, the tabs
left last first. The global list, live control state and active-work storage are measured
separately. Record retained encoded bytes, entry/node counts and actual RSS;
serialized-byte budgets are not exact heap-size guarantees. Tuning these constants
requires updated contract tests/evidence, not a new user-facing setting.

The history foundation's ordinary-content path hands complete messages and command output from
read chunks to one materialized lease owner, including while work is active.
Redundant chunks retire without removing the descriptor/revision fence; complete
previews already charged to a descriptor page skip the lease for settled content
and metadata. A mounted live message or expanded running output keeps a
charged lease for its complete inline body so it can cross the preview
boundary by applying validated appends
without waiting for a paged read.
When a message is first opened after it has outgrown its preview, construction
reads share the usual read pool and budget. A matching append keeps those reads
valid and retains its new tail in disjoint charged ranges. The mounted display
publishes only after the preview and ranges cover an exact revision, then applies
subsequent appends to the complete body. Replacement, sequence gaps and closing
the view retire unfinished construction.
Chunk validation reuses a bounded UTF-8 buffer. Cache admission uses validated byte
lengths and exact JSON escape charges without allocating a second serialized body.
Single-body changes charge the difference for that body before publishing it.
Refused admission preserves the previous body and the shared budget.
Materializing already validated ranges can reuse their text charges. Overlaps
and normalized text use the exact charge for the resulting body.
An exact ready-body handoff reuses validated length and charge for decoded text.
The destination still admits it against its own budget.
Reopening a completed body reads and validates its ranges. Its prior snapshot
is held weakly after the last lease closes and can supply the materialized
string when the newly decoded parts match exactly.
Matching appends and UTF-8 trims update the ready body from the bounded fragment
without retaining a fragment backlog or rereading an unchanged body. They
validate length, preview and trim boundaries against the admitted body. For a
decoded body, charge only the added and removed JSON bytes and leave the
surviving text unencoded. Cached construction chunks carry their measured UTF-8 lengths
and escaped text costs across appends. An intact validated chunk can reuse its decoded text.
When the retained command output trims its start, its large-text display blocks
stay mounted and show the updated literal text and dropped-byte notice.
Adjacent identical blocks share the same displayed text value.
For an open log, unchanged complete blocks at the start can reuse their line
breaks and wrapping checks. Compare the literal block before reuse and
recompute from the first difference or the previous final block, whichever
comes first. This keeps split line endings and replaced output exact.
Offscreen layout deferral uses the logical line height where the entire
monospace ASCII line fits. On first opening settled output, ASCII blocks that match literally or differ only in the values of same-position tabular decimal digits
can share one measured height at the matching width and font size, if
the block has no horizontal overflow. Wrapped output keeps its actual scroll
range. Completing an already open output does not remeasure its blocks.
For a settled, wrapped command log the view may retain the measured block heights of its most recently opened output. A run that shares one height needs only its bounds and that measurement on reopen. Reuse requires the same text identity, revision, dropped-byte count, column width, typeface and type size. The cache holds no output text or DOM. Resizing or changing typography restores natural layout when the measured dimensions no longer apply. When the log reopens at a different width, its first size report can replace the old measurements with those of the new natural layout, without changing the currently visible blocks.
A ready append and its matching dropped-byte count reach the visible row
together, on the row's next frame; until then the row shows the previous body
and count, never one without the other.
The Engine updates the affected live text descriptor in place and publishes its
prior revision with the fragment. Other fields retain their current descriptors.
A streamed fragment re-renders only its own row: the collection around it renders
again only when its rows, windows or refresh state change, or a row's other values
(such as its status) change, and the page's charged cost moves by that row's size
change, so per-fragment work does not grow with the resident page (GEN-170).
Another row's change does not break this scheduling. Streamed fragments
render their row at most once per animation frame, or after 100 ms
when no frame comes; in a hidden window, which draws no frames and slows its timers,
each fragment renders at once and its text shows without the paced reveal. The row's Markdown parses only its blocks that can still
change, so per-fragment work does not grow with the message either; any other change to
the row renders at once (GEN-176). While Settings covers the transcript its current reply stays at the last visible text. The renderer can prepare unseen, closed Markdown blocks at bounded source checkpoints
without mounting them, drawing frames or animating the covered reply. Closing Settings
presents the latest ready answer, including any settlement or replacement.
If the provider replaces an inline live reply with a larger final answer
that is still loading, keep the last displayed inline reply for that same
message through loading and Retry, including its exact reveal position.
While covered, keep an already displayed paged reply mounted too. Do not
retain a retired large body after dismissal or substitute a partial preview.
Offer Copy only once the current body is ready. A subsequent append
keeps the revealed blocks mounted and paces only newly arriving text. Definitions whose
meaning crosses blocks still require the whole document. While an unclosed
code fence grows, its displayed value matches a full Markdown parse, including
CRLF split across fragments and the replacement character for NUL.

When the engine identifies the final assistant Item, its mounted reply can move
from Work to the answer slot with the same Markdown and surviving focus. A reply
that is not the final answer stays mounted, with its focus, in expanded Work
when its Turn settles. The
settled controls use the authoritative Turn descriptor. Cold answers load directly
from that descriptor. On long replies, unchanged plain paragraphs keep their
measured heights during the move so WebKit can skip offscreen line layout at the
same width. A width change restores ordinary layout. The boundary parse renders a
new terminal suffix in the same pass while existing blocks keep their positions.
Cross-block references still use a whole-document parse (GEN-179).
Each layout settle uses the same scroll geometry to classify movement and
follow the end. Following a viewport already at the end needs no scroll call.
After a reader scrolls up, moving down to the edge of an intermediate page keeps
the same reading anchor while more Turns or nearby calls in expanded live Work
load. Reaching the latest loaded history with no visible continuation resumes
following. Jump to latest and sending a message return to the live end directly.
Measured offscreen paragraph heights are cleared when the reply width or text
typography changes.
Turn duration ticks update the bar that displays elapsed time. A recorded
duration stays fixed, and a clock tick alone leaves transcript layout untouched.

If replacement admission fails, retain the last validated body and its matching
dropped-byte notice, show local Retry and withhold Copy until the current body is
ready. Retry may construct one replacement of at most 16 MiB across all views
sharing the budget, using the same pooled, identity/revision-fenced 64 KiB reads.
Its bounded cancellable queue holds no body data. An in-flight cancelled read
keeps admission until it settles, while evicted ranges and cancelled construction
buffers can already be released. Final admission atomically replaces the old
charge. The retained 16 MiB/1,000-entry limits do not increase. Temporary byte,
decoder/JSON and DOM/parser allocations are measured separately from this cache;
the accounting does not promise an exact heap or peak process size.

A same-Session/epoch resync keeps the frozen display until the bounded anchor
Turn and nested Item/file window are ready, or the Request, question and
selection window when the reader was inside a receipt. The replacement is
admitted against its own allowance of the same limits while the frozen display
still holds its rows; the two share the transport and construction slots, and
retirement leaves one retained cache within the limits. Exact ready bodies in that window
can transfer after the old owner releases its charge; mismatched revisions use
normal reads. A transferred body that no mounted reader claims once the
replacement's mounting effects have run (its Turn folded during the gap)
releases its charge; a still-open output keeps it without a reread.
Retirement must not publish an empty intermediate collection or unmount its
open details. Changed-file refresh retains the accepted rows while
reading around the visible file; a superseded response cannot replace a newer
revision or the reader's newer position. A read superseded by a refresh,
eviction or reset is discarded whether it succeeds or fails. Edge reads
continue only a resident edge: once a refresh replaces the revision, a failed
edge read whose cursor it expired shows no error or Retry, and the current
edges load as they come into view, keeping the visible anchor (GEN-97).

### Confirmed top-edge interaction

`latest` opens the most recent three Turn overviews (or fewer if unavailable).
At the loaded top edge, `before` reads the single preceding Turn. An edge
already in view counts as reached: when the loaded Turns do not fill the view,
the preceding Turn is read without reader input, one at a time until the view
overflows; a read that adds nothing or fails is not repeated without reader
input (GEN-159). Use a small
short loading message with a still clock at that edge while pending. Do not replace the
conversation or introduce a full-pane loading screen. Install the older Turn
in canonical order while restoring the previously visible entity and its pixel
offset. One in-flight request per edge/generation prevents duplicate prepends.
An error leaves the window intact with local Retry; `hasOlder=false` ends loading.

Nested Item/file collections follow the same edge rule (GEN-160). Their top
and bottom edges, and any gap between resident pages that were not read from
each other's cursors, load once per cursor when in view, without reader input;
reader scrolling allows a repeat. Retention counts rows within the same read
distance as reached, so a page read as it came within reach stays resident
while it remains there (GEN-165). A gap is read from the side the reader sees,
keeping the visible rows in place, and needs no loading row of its own. An
automatic read never switches live following off. Calls folded under a run's
header are not in view: a folded run stands for its first and latest resident
calls, so retention keeps the pages at both ends and may release the pages in
between. Opening the run displays its calls, and the gap they leave then loads
as it comes into view. A group of subagent lines is not folded: it displays
every child it holds, so while it is within reach retention keeps every row
from its first child to its last, including the `delegate` calls its lines
stand for. T3 Code, which has no history pages, renders a group's
deferred work when it is expanded; loading the gap only once it is in view
keeps the same result while retention stays bounded.

The owner rejected the former eight-state preview. D-38 withdrew manual body
Previous/Next controls, copy progress/cancel/16 MiB limits and a new semantic
render/clipboard API. History paging preserves existing copy and approval
behavior. Bounded nested and text reads serve the normal content presentation.
A raw byte slice cannot be treated as an independent Markdown document or diff
hunk. Choices of semantic index, parser replacement and dependencies are
outside this contract.

## Live updates and consistent reads

Keep one ordered connection and its gap/resync mechanism. `connect` remains
summary-only and gains `epoch`. Page reads never replace its global sequence.
No persisted event log is added.

The wire projection changes together with generated contracts:

- `TurnChanged` carries a `TurnOverview`; updates to overview counts/message
  references are emitted when those facts change, not on every text fragment.
- `ItemChanged` carries a `HistoryItem` header. Completion/replacement publishes
  new text descriptors/revisions, never the full completed message/output/diff.
- `RequestChanged` carries a bounded `HistoryRequest` projection for loaded
  receipts, plus the complete current `request` while it remains pending. That
  field becomes null when the Request settles; the bounded projection's id
  removes it from actionable control state. This active-control payload is
  measured outside historical budgets; original durable Requests remain intact.
- Existing Session/Project/setup/storage/recovery events retain their role. Add
  `SessionControlChanged {sessionId, runtimePresent}` for runtime admission
  changes that cannot be inferred from terminal Turn status alone.
- `ContentAppended` identifies the text source, previous/new revisions, fragment,
  retained byte length and existing UTF-8 trim count; it remains sequenced. The
  same event states enough resulting descriptor information to invalidate a
  partial loaded range without fetching a complete Item. A non-append replacement
  or file-list change invalidates affected descriptors/chunks through ItemChanged.
- At Item completion, each nonempty body that matches its live revision gets an
  empty `ContentAppended` before `ItemChanged`. Work output must also match the
  live dropped-byte count. The client can keep a matching body under the saved
  revision. Changed values use the replacement path. The batch reserves every
  sequence, with text before output when both match.

The desktop channel groups consecutive small appends for up to 12 ms within an event and byte budget. The first append after a non-append event is immediate. Controls and settlement flush preceding appends in sequence. Reconnection uses the same snapshot and gap rules for batched and individual events.

The content update fields are `sessionId`, `itemId`, `field` (`text` or `output`),
`previousRevision`, `value` (the resulting `HistoryTextValue`, including its new
revision), `fragment`, `trimStartBytes`, and `outputDroppedBytes` (null for text).
The retained value is the appended text with the stated UTF-8 prefix removed.
The engine and Codex adapter trim that prefix before growing their live
buffers. At a fixed output cap the engine advances the head in place. Retained
bytes stay where they are across equal-size trims and appends, even when the
tail wraps. When an unfinished Item is replaced, both the Session and the
pending projection move their own output copy into the ring, leaving only
metadata in the Work record. The dropped-byte count saturates.
Splitting a large provider update must
produce exactly the same retained text/drop count as that operation, with valid
scalar boundaries at every step. Do not apply the original trim independently to
each emitted piece.

Controls consume latest Turn, Request and runtime changes even when the visible
history is old. Use immutable Turn position to identify the latest Turn; never
let an older page response demote it. Removing/settling Requests updates the live
action set independently of any historical receipt cache.

Each read merges durable data and transient live state under one authoritative
sequence fence. An initial implementation may use the existing engine lock for
bounded reads; measure stream/lock delay. A later parallel-reader design must
prove the same fence. A database-only result stamped with a newer global sequence
is invalid if it omits live-only fragments at that sequence.
The same scope rule applies to a control read: its fence replaces only control
records, not page or text fences. Newer Session-summary/control events win over a
delayed control response.

The client merge algorithm is part of the contract:

1. Give each selection/resync a local generation. Every pending page/body request
   records that generation, epoch, Session, parent and requested range.
2. Keep consuming global events in sequence while a page read is pending. Apply
   them to existing control/resident state and retain a bounded replay buffer for
   the pending read. Do not pause live controls behind historical I/O.
3. On response at S, discard it if its generation/identity is stale. Install only
   its covered records/ranges, retaining any resident entity state newer than S.
   Replay buffered events after S into that covered range. Do not advance the
   fence of any other page/body or skip its events at or before S.
4. Track resident records by identity and immutable order, not array append order.
   Track text ranges separately from metadata. Apply a fragment only if its base
   revision and loaded range make the append/trim valid; otherwise update the
   descriptor, invalidate the affected range and read the needed window again.
5. For unloaded Items/collections, preserve global event continuity but do not
   invent an empty body or buffer history indefinitely. Subsequent reads are
   authoritative. A new Turn may mark a retained end as having newer data without
   forcing all intervening Turns into an old viewport.
6. Bound pending replay to 512 events or 2 MiB encoded bytes for the selected
   view, whichever comes first. Overflow invalidates the pending reads and
   requests a fresh bounded resync; it is not silent event loss. Limit concurrent
   page requests and surface repeated inability to resync instead of growing
   memory or retrying indefinitely.

For example, an older-page response at sequence 103 must not overwrite a resident
Item already updated by event 105, nor discard events 101–103 that another loaded
range still needs. A text response at revision R followed by a fragment based on
R is merged once; a fragment based on a different revision invalidates that
range instead of being appended to an invented prefix.

On a global gap, acquire a fresh connection snapshot and control state, invalidate
stale page/body generations, and reread around the retained anchor. Keep the old
display visibly refreshing until replacement is coherent; never apply buffered
events onto stale arrays. If the anchor is in a Turn's work or text, reload that
Turn overview and its bounded nested range. Deletion clears all related views.

## Typed errors

| Code | Meaning / client action |
| --- | --- |
| `sessionNotFound` | Deleted/missing Session; invalidate its view. |
| `entityNotFound` | Parent/anchor/text entity no longer exists; refresh that parent. No fabricated empty receipt/body. |
| `invalidCursor` | Malformed, wrong Session/collection/parent or invalid range. Keep valid data; refresh the appropriate window. |
| `expiredCursor` | Wrong engine epoch or unsupported cursor version; discard cursors and reopen around a known entity or latest. |
| `staleContent` | Expected text revision changed; refresh its descriptor and needed chunk. |
| `readUnavailable` | Transient SQLite busy/locked read. Keep validated data/anchor and offer Retry for the same scope; no global storage failure or automatic retry loop. |
| `storageUnavailable` | Storage failure under the existing global policy; no repair or fallback. |

Errors carry a readable diagnostic and relevant app identities, but no SQL or
provider-private configuration. Tauri transport failure remains a client read
error; it must not be converted into a successful empty page.

## Cutover checklist

Engine first supplies generated shapes, real-store read evidence, wire fixtures
for empty/partial/error/live races, and the ownership/migration notes in the
brief. UI work can build fixtures/mappings against that agreed seam while engine
implementation proceeds. Neither track declares the package complete separately:
the completion owner verifies PH acceptance, affected retained regressions selected
by [change impact](../testing.md#select-checks-by-change-impact), and applicable UI
parity on the assembled native app. The same gate applies when one session owns
both sides; it does not require a full suite by default.
No new production bridge is exposed with a handwritten UI approximation, and no
old full-detail caller remains at final cutover.

## Acceptance

Race a page read with live updates. Check the ordering and stale-read rules against [history acceptance](paged-history.md#acceptance), including Retry after a failed read.
