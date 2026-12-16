# History paging reference findings

Read-only investigation, 2026-11-13. T3 Code checkout matches the pinned
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`. No reference code was edited, built
or executed, and no implementation or document text was copied.

Read: `docs/internals/performance-regressions.md`, paging/sequence passages in
`docs/orchestration-v2/core-graph-and-data-model.md` and
`docs/orchestration-v2/README.md`,
`apps/server/src/orchestration-v2/threadHistoryPaging.ts`, and
`apps/server/src/orchestration-v2/LiveStreamBudget.ts`.

## Observed behavior

- History reads combine encoded-byte and row/Turn budgets. A long single Turn
  can be split; preserving a whole Turn is not an unlimited-read rule. Cursors
  identify source rows and positions rather than offset pages.
- The documented byte target admits required control records and at least one
  row, so it is not a hard upper bound for one oversized row. Smaller transport
  messages alone do not establish bounded server reads or memory.
- Current control records accompany bounded history separately. Work bodies can
  be deferred, and live command output has its own subscriber path. That service
  layout is not a requirement for ByteBite Code's local connection.
- Startup selects recovery candidates from indexed current state instead of
  loading every completed conversation. Snapshot sequence is authoritative for
  its covered projection; reconnect can replace it with a fresh snapshot.
- Live retention accounts for both entries and encoded bytes. Overflow reports
  a synchronization failure rather than retaining an unlimited catch-up buffer.

## ByteBite Code constraints found in the current implementation

- `HistoryStore::load` decodes all Turns, Items, Requests and receipts;
  `SessionState::loaded` indexes their complete bodies. UI-only paging would
  leave that startup/resident cost unchanged.
- Existing Turn/Item `(session_id, position)` indexes support keyset reads, but
  new positions currently derive from resident vectors. Recovery similarly walks
  all history; both assumptions must change before page eviction is safe.
- `SessionDetailState` has one whole-detail sequence fence and assumes every
  fragment's Item is present. An older-page response must not advance that fence
  over missed fragments belonging to another loaded range.
- `partitionTurnItems` chooses the last loaded assistant Item as final reply;
  the screen derives controls and pending approvals from the full detail.
  Authoritative Turn overviews and separate control state are therefore required.
- Folded output/diffs are still present in full Item payloads, and diff mapping
  parses full bodies before disclosure. Bounded headers and content reads must
  precede deserialization/mapping, not merely reduce rendered rows.
- Command output has an existing retained-tail bound; all active assistant/tool
  and adapter-held state is not globally bounded by that policy. The saved-history
  guarantee must be distinguished from current provider-work memory.

## Application to this package

[paged-history.md](../specs/paged-history.md) and [paged-history-contract.md](../specs/paged-history-contract.md) independently define
the ByteBite Code behavior: bounded Turn overviews with nested work/receipt pages,
versioned text chunks, page-local fences and first-access corruption detection.
No T3 HTTP API, event replay, fork ancestry, version-negotiated full snapshot,
separate output hub or oversized-row exception is adopted. Exact budgets in the
contract are ByteBite Code engineering defaults, not compatibility requirements copied
from T3. Implementation and measured acceptance remain future work.

## A4 loading and exact-copy follow-up — 2026-11-14

The prior investigation already covered bounded history loading. A read-only
follow-up confirms the same clean pin, `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`;
no reference was modified, built or executed and no code was copied.

- `packages/client-runtime/src/state/boundedThreadSnapshotHttp.ts` requests
  compact/deduplicated bodies and deferred work. `state/threads.ts` installs
  snapshot/cursor state together, loads older cursor pages, fences stale replies
  and merges them; it can read more bounded pages to reach a user message.
- `WireProjection.ts` passes ordinary message items through, but caps on-demand
  command input/output at 256 KiB. The paging budget can admit a first oversized
  row, so it does not prove ByteBite Code's hard byte/retention bounds.
- `CommandOutputHub.ts` normalizes retained output through `terminalOutput.ts`'s
  64 Ki-character tail. The panel explicitly indicates omitted earlier output;
  its tests require truncation for large multiline and single-line values.
- `MessagesTimeline.logic.ts::resolveAssistantMessageCopyState` uses the source
  string, then transforms Codex directives into their rendered representation.
  The clipboard hook writes the full supplied string and confirms only on success.
  This is not a byte-exact-source guarantee for every T3 reply.

Consequently no T3 HTTP/output service or clipboard transformation is adopted.
ByteBite Code's existing bounded descriptor/text seam remains authoritative; the
[A4 native record](../journeys.md#a4-large-messages-and-command-output) separately
proves full retained content and exact OS clipboard under its own 8 MiB output
policy. T3's deliberate clipping is not used to weaken that acceptance.
