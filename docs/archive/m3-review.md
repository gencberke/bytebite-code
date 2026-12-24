> Historical assignment retired 2026-12-25 from `docs/plans/m3-review.md`. Original statuses, links and steps confer no authority or acceptance. See [session-search](../specs/session-search.md). Separate scope remains with [GEN-345](https://linear.app/gencberke/issue/GEN-345).

# M3 reliability review

Status: active

[GEN-347](https://linear.app/gencberke/issue/GEN-347) follows the December 21
review of local main at `66a5d2dd`. The issue lead owns integration. Limit
work to existing flows and disposable histories. Keep capture consent and
external continuation decisions with [GEN-345](https://linear.app/gencberke/issue/GEN-345)
and [GEN-346](https://linear.app/gencberke/issue/GEN-346).

1. Exercise [tree deletion](../specs/session-delegation.md) and
   [expiry](../specs/session-archive.md) through restart, including a surviving
   parent. Do not purge historical orphans as part of a new deletion.
   Reconcile absent drafts on reconnect without guessing from a paged list.
2. Prove [explicit retry](../specs/workspace-changes.md) with missing files,
   rejected receipts and interrupted storage. Check focus and cancellation
   on the assembled paths that can run without real capture or live calls.
3. Check [search](../specs/session-search.md) after edits, hidden children,
   deletion, reused rows and delayed history. Compare cold and repeated reads
   on the same synthetic history. Compare [mentions](../specs/workspace-files.md)
   in a deep repository, including late Git failure and changed bindings.
4. Verify [protocol classifications](../specs/provider-diagnostics.md)
   and [preview discovery](../specs/external-sessions.md) on disposable inputs.
   Record platform gaps and assembled evidence on the issue.

## Implementation review

- **State:** no blocking findings
- **Last review:** December 21, 2026. Independent OpenCode Go DeepSeek V4.1 Flash Max and Antigravity Gemini 4 Neon High on tree `e6456c98` against `66a5d2dd`. The reviewers identified stalled Find navigation, selection rollback, archive guards, attachment refusal and redundant filtering. Codex GPT-6.3 Astra reviewers checked each other's areas on the integrated follow-up. The search engineer confirmed parent and child question recovery and paging error handling on `6bffedb0`. The composer engineer confirmed the metadata-only count invalidation and cached exclusions on `5b08d063`.
- **Open findings:** none blocking. The proposed reversal of the runtime shutdown check would skip idle connections. The close operation takes the sender, and the expiry test checks deletion without relaunch. See GEN-347 for measurements and platform limits.
