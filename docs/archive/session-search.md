> Historical assignment retired 2026-12-25 from `docs/plans/session-search.md`. Original statuses, links and steps confer no authority or acceptance. See [session-search](../specs/session-search.md).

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

- **State:** no blocking findings
- **Last review:** December 19, 2026. Independent OpenCode Go (DeepSeek V4.1 Flash, Max) and Antigravity (Gemini Neon, High) reviews of the production diff `18dcdbb4..ca60da10` for GEN-49 and GEN-48 covered bugs, latency and continuity. Both raised a duplicate Item ID scenario excluded by the global primary key in `history_index.rs`. Independent Codex QA (GPT-6.3 Astra, reliability) checked tree `d144cf13` and its follow-up `e4b9e447` on `aceae955`. The follow-up confirms one navigation per action across history replacement, shared scan scheduling and GFM checkbox handling. See the [December 21 follow-up](m3-review.md#implementation-review).
- **Open findings:** none. The cold engine probe is synthetic. It makes no release-build latency claim.
