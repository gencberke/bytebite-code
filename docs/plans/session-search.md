# Session search

Status: active

The owner started M3 on December 19. The implementer of
[GEN-49](https://linear.app/gencberke/issue/GEN-49) owns the connected
result for [O19](../specs/session-search.md). External import is separate.

1. Read saved titles and completed messages from the engine. Generate the
   Rust contracts for the desktop and expose the blocking read in the host.
   Verify ranking, visibility, edits, removal, error recovery and a cold
   message past the first text chunk in a reopened store. Check the host
   command after relaunch in H1 with no provider replay.
2. Use the [palette](../design/engine-needs.md#session-search) and prepare
   the missing read failure and Find states as composites. Review keyboard
   focus, wrapped navigation and active work with independent design review.
3. Resolve a result through the [paged history contract](../specs/paged-history-contract.md).
   Implement Find counts and the active occurrence over the whole Session.
   Verify snapshot consistency, bounded responses, late replies and removal
   during navigation. Measure the first search and warm searches separately.
4. Connect the real source, selection and shortcuts. Verify keyboard and
   pointer navigation, scrolling and recovery in the assembled app, compare
   the fixture pairs and hand them to the owner for acceptance.

## Implementation review

- **State:** not reviewed
- **Last review:** none
- **Open findings:** not assessed
