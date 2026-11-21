# History text and recovery

Archived 2026-11-21. This is the original assignment and review context from
the GEN-13 findings on `7196ca5`. It grants no current work or test authority.
The behavior lives in the [paged history contract](../specs/paged-history-contract.md).
The four issues record the completed fixes and their verification limits:
[GEN-94](https://linear.app/gencberke/issue/GEN-94),
[GEN-97](https://linear.app/gencberke/issue/GEN-97),
[GEN-98](https://linear.app/gencberke/issue/GEN-98) and
[GEN-100](https://linear.app/gencberke/issue/GEN-100).

Original plan status: queued.

Preserve the reader's visible history after a gap, and keep text and patches
exact across paging, refresh and Copy. Use the existing
[paged history contract](../specs/paged-history-contract.md) and the GEN-13
review of `7196ca5`.

## Order and ownership

1. [GEN-94](https://linear.app/gencberke/issue/GEN-94) owns UTF-8 history range
   and residency decoding. Preserve a literal U+FEFF at a slice boundary in
   assembly, range reads, appends and trims. Retain fatal validation and
   history budget accounting.
2. [GEN-98](https://linear.app/gencberke/issue/GEN-98) owns timeline recovery
   in the Session controller. If the typed missing file matches the requested
   Session and anchor, load the surviving item's current file page before
   replacing the frozen view. Reset the consecutive recovery allowance after
   a successful publication, and expose history Retry when it is exhausted.
   Own `session-controller.ts` and the controller recovery tests.
3. [GEN-97](https://linear.app/gencberke/issue/GEN-97) owns the live file
   revision from the engine through the retained file list. Fence replacement
   of diff text at unchanged paths and counts. Use current edges for Retry
   and discard superseded page results without moving the visible anchor.
   Own the history projection/read paths, the page state and the nested
   collection edge handling. Name one contract writer if the wire shape
   changes and regenerate the TypeScript contracts before UI integration.
4. [GEN-100](https://linear.app/gencberke/issue/GEN-100) owns unused seed
   reclamation at view replacement. Release an adopted ready body that the
   new view does not claim after mounting. Preserve reuse for an output that
   is still open. Sequence controller and residency writes with GEN-94 and
   GEN-98.

The Codex integration session owns completion. Implementation ownership and
ready steps live in the linked issues. Preserve current controls independently
of the timeline and the prior accepted presentation.

## Acceptance and checks

- Cover a removed file anchor with a surviving parent, transient read failure,
  repeated successful recoveries, and Retry after consecutive failures.
- Replace live diffs across two resident windows. A neighbor must display and
  copy the current patch, or show a truthful loading/error state until ready.
  A fresh edge stays usable after a superseded request.
- Recover an open large body after a gap. When its Turn folds, another body can
  use the space. Keep the matching ready body and reading position when it
  stays open.
- Run the affected controller, page, text and residency tests, requiring a
  regression to fail on the old implementation. For changed engine reads,
  run the matching history integration tests. Select `history-nested-resync`,
  `history-read-retry`, the affected file-diff journey or `large-content` for
  the changed path on the assembled app. Use the
  [native guide](../testing-native.md) for case selection and copy evidence.

## Implementation review

Findings open on `7196ca5`. See the 2026-11-18
[independent history review](../journeys.md#gen-13-independent-foundation-review--2026-11-18)
for scope and evidence. Recheck each fix before release.
