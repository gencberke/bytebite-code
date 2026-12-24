> Historical assignment retired 2026-12-25 from `docs/plans/diff-comments.md`. Original statuses, links and steps confer no authority or acceptance. See [workspace-changes](../specs/workspace-changes.md).

# Diff line comments

Status: active

The [GEN-50](https://linear.app/gencberke/issue/GEN-50) lead owns integration
and review against [workspace Changes](../specs/workspace-changes.md#diff-line-comments).

1. Map only loaded workspace patch rows to old/new coordinates. Verify
   overlaps, reversed selections, gaps and missing endpoints.
2. Keep one frozen selection above virtualized rows. Bind each draft entry
   to the target Session. Verify reload, removal, refusal and unchanged
   receipt recovery with files and mixed Queue and Steer attempts.
3. In scripted native WebKit compare the proposed editor and draft to the
   assembled Changes and composer. Refresh Git, reload the app and inspect
   the only explicit follow-up. Keep owner review separate from these checks.

## Implementation review

- **State:** no blocking findings
- **Last review:** December 19, 2026. Independent Codex QA (GPT-6.3 Astra, reliability) reviewed trees `0f9d13f7` and `6b6904a5` plus the mixed-action repair in `76ac1650` on `842722d1`. Design (GPT-6.3 Astra, product) compared both themes on `5dd77db1`. See the [December 21 follow-up](m3-review.md#implementation-review).
- **Open findings:** none blocking. The follow-up includes explicit focus return and distinguishes both Git layers in the draft. Physical input and screen-reader speech remain unverified.
